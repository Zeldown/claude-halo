use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use halo_core::decision::{hook_output, Decision};
use halo_core::hook::{HookEvent, HookInput};
use halo_core::model::Model;
use halo_core::presence::Presence;
use halo_core::registry;
use halo_core::transcript::{apply, Synthesizer, TranscriptCursor};
use halo_core::plugin::{Item, PluginItem};
use halo_core::view::{snapshot, Notice, Snapshot};
use halo_core::wire::{Envelope, EnvelopeKind, Reply, Responder};
use serde_json::{json, Map, Value};

use crate::locale;
use crate::platform;

const BACKFILL_WINDOW: u64 = 2 * 1024 * 1024;
const HOLD_MS: i64 = 90_000;
const NOTICE_MS: i64 = 4_000;
const ACTIVE_AGENT_MS: i64 = 15 * 60_000;

pub enum Input {
	Envelope(Envelope, Option<Responder>),
	ProcessExit { config_dir: String, session_id: String },
	Answer { blocking_id: u64, decision: Decision, answers: Option<Map<String, Value>> },
	ReleaseAll,
	SetAnswers(bool),
	SetHold(i64),
	RegistryChanged(PathBuf),
	AgentsChanged,
	PluginItems { plugin: String, name: String, priority: i32, items: Vec<Item> },
	PluginNotice { plugin: String, name: String, notice: Value },
	Refresh,
}

struct Waiting {
	session_id: String,
	responder: Responder,
	until: i64,
}

pub struct Engine {
	model: Model,
	presence: Presence,
	token: String,
	config_dirs: Vec<PathBuf>,
	waiting: HashMap<u64, Waiting>,
	watched: HashSet<(u32, String)>,
	sender: Sender<Input>,
	answers: bool,
	hold_ms: i64,
	plugins: BTreeMap<String, Vec<PluginItem>>,
	notices: Vec<Notice>,
	reload_plugins: Cell<bool>,
	toggle_pin: Cell<bool>,
	toggle_bar: Cell<bool>,
	open_bar: Cell<bool>,
	promotions: std::cell::RefCell<Vec<Value>>,
	tool_calls: std::cell::RefCell<Vec<(Value, Responder)>>,
}

impl Engine {
	pub fn new(token: String, config_dirs: Vec<PathBuf>, sender: Sender<Input>, answers: bool) -> Engine {
		Engine { model: Model::new(), presence: Presence::new(), token, config_dirs, waiting: HashMap::new(), watched: HashSet::new(), sender, answers, hold_ms: HOLD_MS, plugins: BTreeMap::new(), notices: Vec::new(), reload_plugins: Cell::new(false), toggle_pin: Cell::new(false), toggle_bar: Cell::new(false), open_bar: Cell::new(false), promotions: std::cell::RefCell::new(Vec::new()), tool_calls: std::cell::RefCell::new(Vec::new()) }
	}

	pub fn take_promotions(&self) -> Vec<Value> {
		self.promotions.take()
	}

	pub fn take_tool_calls(&self) -> Vec<(Value, Responder)> {
		self.tool_calls.take()
	}

	pub fn token(&self) -> String {
		self.token.clone()
	}

	pub fn take_pin_toggle(&self) -> bool {
		self.toggle_pin.replace(false)
	}

	pub fn take_bar_toggle(&self) -> bool {
		self.toggle_bar.replace(false)
	}

	pub fn take_bar_open(&self) -> bool {
		self.open_bar.replace(false)
	}

	pub fn take_plugin_reload(&self) -> bool {
		self.reload_plugins.replace(false)
	}

	pub fn presence(&self) -> &Presence {
		&self.presence
	}

	pub fn start(&mut self, now: i64) {
		for directory in self.config_dirs.clone() {
			self.refresh_account(&directory);
			self.backfill(&directory, now);
			self.rescan(&directory, now);
		}
		self.reconcile_agents(now);
		self.presence.update(self.model.live_sessions(), now);
	}

	pub fn ingest(&mut self, input: Input, now: i64) -> bool {
		let changed = match input {
			Input::Envelope(envelope, responder) => self.ingest_envelope(envelope, responder, now),
			Input::ProcessExit { config_dir, session_id } => {
				self.rescan(Path::new(&config_dir), now);
				self.model.mark_process_dead(&session_id, now);
				true
			}
			Input::Answer { blocking_id, decision, answers } => self.answer(blocking_id, decision, answers.as_ref()),
			Input::ReleaseAll => {
				let ids: Vec<u64> = self.waiting.keys().copied().collect();
				ids.into_iter().fold(false, |changed, id| self.release(id, "game") | changed)
			}
			Input::PluginItems { plugin, name, priority, items } => {
				let entries: Vec<PluginItem> = items.into_iter().map(|item| PluginItem { plugin: plugin.clone(), plugin_name: name.clone(), priority, item }).collect();
				let changed = self.plugins.get(&plugin) != Some(&entries);
				self.plugins.insert(plugin, entries);
				changed
			}
			Input::PluginNotice { plugin, name, notice } => {
				self.notices.push(Notice { plugin, plugin_name: name, at: now, notice });
				true
			}
			Input::SetHold(hold_ms) => {
				self.hold_ms = hold_ms;
				false
			}
			Input::SetAnswers(answers) => {
				self.answers = answers;
				true
			}
			Input::RegistryChanged(config_dir) => {
				self.rescan(&config_dir, now);
				true
			}
			Input::AgentsChanged => self.reconcile_agents(now),
			Input::Refresh => true,
		};
		self.release_resolved();
		changed | self.presence.update(self.model.live_sessions(), now)
	}

	pub fn tick(&mut self, now: i64) -> bool {
		if !self.model.silent_working(now).is_empty() || self.model.orphan_deadline().is_some_and(|deadline| deadline <= now) {
			for directory in self.config_dirs.clone() {
				self.rescan(&directory, now);
			}
		}
		let mut changed = self.model.silent_agents(now) && self.reconcile_agents(now);
		let expired: Vec<u64> = self.waiting.iter().filter(|(_, waiting)| waiting.until <= now).map(|(id, _)| *id).collect();
		changed |= expired.into_iter().fold(false, |changed, id| self.release(id, "timeout") | changed);
		changed |= self.model.tick(now);
		let before = self.notices.len();
		self.notices.retain(|notice| now - notice.at < NOTICE_MS);
		changed |= before != self.notices.len();
		self.release_resolved();
		changed | self.presence.update(self.model.live_sessions(), now)
	}

	pub fn deadline(&self) -> Option<i64> {
		let hold = self.waiting.values().map(|waiting| waiting.until).min();
		let notice = self.notices.iter().map(|notice| notice.at + NOTICE_MS).min();
		[self.model.next_deadline(), self.model.orphan_deadline(), self.presence.deadline(), hold, notice].into_iter().flatten().min()
	}

	pub fn snapshot(&self, now: i64) -> Snapshot {
		let mut view = snapshot(&self.model, now);
		view.plugins = self.plugins.values().flatten().cloned().collect();
		view.plugins.sort_by(|left, right| left.item.urgency.cmp(&right.item.urgency).then(right.priority.cmp(&left.priority)).then(left.plugin.cmp(&right.plugin)));
		view.notices = self.notices.clone();
		view
	}

	fn answer(&mut self, blocking_id: u64, decision: Decision, answers: Option<&Map<String, Value>>) -> bool {
		let Some((_, blocking)) = self.model.blocking(blocking_id) else {
			return false;
		};
		let output = hook_output(blocking, decision, answers, &locale::t("hook.denied", &[]));
		if output.is_none() {
			return self.release(blocking_id, "terminal");
		}
		let Some(waiting) = self.waiting.remove(&blocking_id) else {
			return false;
		};
		let _ = waiting.responder.reply(&Reply { token: self.token.clone(), output });
		self.model.resolve_blocking(&waiting.session_id, blocking_id)
	}

	fn release(&mut self, blocking_id: u64, reason: &str) -> bool {
		let Some(waiting) = self.waiting.remove(&blocking_id) else {
			return false;
		};
		let _ = waiting.responder.reply(&Reply { token: self.token.clone(), output: None });
		self.model.mark_handback(&waiting.session_id, blocking_id, reason)
	}

	fn ingest_envelope(&mut self, envelope: Envelope, responder: Option<Responder>, now: i64) -> bool {
		let config_dir = envelope.config_dir.clone();
		match envelope.kind {
			EnvelopeKind::Statusline => self.model.apply_statusline(envelope.at, &config_dir, &envelope.payload),
			EnvelopeKind::Control => {
				if envelope.payload.get("ping").is_some() {
					if let Some(responder) = responder {
						let _ = responder.reply(&Reply { token: self.token.clone(), output: None });
					}
					return false;
				}
				if let Some(call) = envelope.payload.get("tool") {
					if let Some(responder) = responder {
						self.tool_calls.borrow_mut().push((call.clone(), responder));
					}
					return false;
				}
				if envelope.payload.get("reload").and_then(Value::as_str) == Some("plugins") {
					self.reload_plugins.set(true);
				}
				if envelope.payload.get("pin").is_some() {
					self.toggle_pin.set(true);
				}
				match envelope.payload.get("bar").and_then(Value::as_str) {
					Some("open") => self.open_bar.set(true),
					Some(_) => self.toggle_bar.set(true),
					None => {}
				}
				if let Some(promote) = envelope.payload.get("promote") {
					self.promotions.borrow_mut().push(promote.clone());
				}
				if let Some(approve) = envelope.payload.get("approve") {
					let task = approve.get("task").and_then(Value::as_u64).and_then(crate::ask::task_session);
					let Some((session_id, folder)) = task else {
						if let Some(responder) = responder {
							let _ = responder.reply(&Reply { token: self.token.clone(), output: None });
						}
						return false;
					};
					let payload = json!({ "hook_event_name": "PermissionRequest", "session_id": session_id, "cwd": folder, "tool_name": approve.get("toolName"), "tool_input": approve.get("input"), "halo_task": true });
					return self.ingest_envelope(Envelope { kind: EnvelopeKind::Hook, wait: true, payload, ..envelope }, responder, now);
				}
				true
			}
			EnvelopeKind::Hook => {
				let Some(input) = HookInput::from_value(&envelope.payload) else {
					return false;
				};
				let task = envelope.payload.get("halo_task").and_then(Value::as_bool).unwrap_or(false);
				if input.event() == HookEvent::PermissionRequest && !task && crate::ask::is_task_session(&input.session_id) {
					if let Some(responder) = responder {
						let _ = responder.reply(&Reply { token: self.token.clone(), output: None });
					}
					return false;
				}
				let before = self.model.last_blocking_id();
				let changed = self.model.apply_hook(envelope.at, &config_dir, &input);
				let event = input.event();
				if matches!(event, HookEvent::SessionStart | HookEvent::SessionEnd) {
					self.rescan(Path::new(&config_dir), now);
				}
				if event == HookEvent::SessionStart {
					self.refresh_account(Path::new(&config_dir));
				}
				let skipped = envelope.payload.get("halo_skip").and_then(Value::as_str).map(str::to_owned);
				if responder.is_none() && event.waits_for_decision(input.tool_name.as_deref()) {
					let reason = skipped.unwrap_or_else(|| "noWaitHook".to_owned());
					if let Some(id) = self.model.session(&input.session_id).and_then(|session| session.blocking.iter().filter(|blocking| blocking.agent_id == input.agent_id).map(|blocking| blocking.id).max()) {
						self.model.mark_handback(&input.session_id, id, &reason);
					}
				}
				if let Some(responder) = responder {
					let blocking = self.model.session(&input.session_id).and_then(|session| {
						let candidates = session.blocking.iter().filter(|blocking| blocking.agent_id == input.agent_id);
						match &input.tool_use_id {
							Some(id) => candidates.filter(|blocking| blocking.tool_use_id.as_ref() == Some(id)).map(|blocking| blocking.id).max(),
							None => candidates.filter(|blocking| blocking.id > before || blocking.tool_name == input.tool_name).map(|blocking| blocking.id).max(),
						}
					});
					match blocking.filter(|_| self.answers || task) {
						Some(id) => {
							self.model.mark_answerable(&input.session_id, id, true);
							self.waiting.insert(id, Waiting { session_id: input.session_id.clone(), responder, until: if task { i64::MAX } else { now + self.hold_ms } });
						}
						None => {
							let _ = responder.reply(&Reply { token: self.token.clone(), output: None });
							if let Some(id) = blocking {
								self.model.mark_handback(&input.session_id, id, "answersOff");
							}
						}
					}
				}
				changed
			}
		}
	}

	fn release_resolved(&mut self) {
		let open: HashSet<u64> = self.model.sessions().flat_map(|session| session.blocking.iter().map(|blocking| blocking.id)).collect();
		let resolved: Vec<u64> = self.waiting.keys().filter(|id| !open.contains(id)).copied().collect();
		for id in resolved {
			if let Some(waiting) = self.waiting.remove(&id) {
				let _ = waiting.responder.reply(&Reply { token: self.token.clone(), output: None });
			}
		}
	}

	fn refresh_account(&mut self, config_dir: &Path) -> bool {
		let key = config_dir.display().to_string();
		let default_dir = config_dir.file_name().is_some_and(|name| name == ".claude");
		let profile_file = match config_dir.parent() {
			Some(parent) if default_dir => parent.join(".claude.json"),
			_ => config_dir.join(".claude.json"),
		};
		let mut changed = false;
		if let Some(profile) = fs::read_to_string(profile_file).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()).and_then(|value| value.get("oauthAccount").cloned()) {
			changed |= self.model.set_profile(&key, &profile);
		}
		let settings = fs::read_to_string(config_dir.join("settings.json")).unwrap_or_default();
		changed |= self.model.set_hooks_missing(&key, !halo_core::install::is_installed(&settings) || halo_core::install::hooks_disabled(&settings));
		changed
	}

	pub fn reconcile_agents(&mut self, now: i64) -> bool {
		let targets: Vec<(String, PathBuf, Vec<String>)> = self
			.model
			.sessions()
			.filter(|session| session.is_live() && halo_core::install::wsl_distro(&session.config_dir).is_none())
			.filter_map(|session| {
				let known = session.agents.iter().map(|agent| agent.id.clone()).collect();
				session.transcript_path.as_ref().map(|path| (session.id.clone(), Path::new(path).with_extension("").join("subagents"), known))
			})
			.collect();
		let mut changed = false;
		for (session_id, directory, known) in targets {
			let known: Vec<&str> = known.iter().map(String::as_str).collect();
			let agents = halo_core::transcript::found_agents(&directory, now, ACTIVE_AGENT_MS, &known);
			changed |= self.model.reconcile_agents(&session_id, &agents, now);
		}
		changed
	}

	fn settle_idle(&mut self, session_id: &str, idle_since: i64, now: i64) {
		let Some(session) = self.model.session(session_id) else {
			return;
		};
		if !matches!(session.activity, halo_core::model::Activity::Working { .. }) || !session.blocking.is_empty() || idle_since <= session.last_event_at {
			return;
		}
		let interrupted = session.transcript_path.as_deref().and_then(|path| halo_core::transcript::last_turn_interrupted(Path::new(path)));
		if interrupted == Some(true) {
			self.model.interrupt(session_id, now);
		} else {
			self.model.finish_turn(session_id, now);
		}
	}

	fn rescan(&mut self, config_dir: &Path, now: i64) {
		let key = config_dir.display().to_string();
		let scan = registry::scan(config_dir);
		if !scan.available {
			return;
		}
		self.model.apply_registry(now, &key, &scan.entries);
		for entry in scan.entries.iter().filter(|entry| entry.status.as_deref() == Some("idle")) {
			self.settle_idle(&entry.session_id, entry.status_updated_at.unwrap_or(0), now);
		}
		if halo_core::install::wsl_distro(&key).is_some() {
			return;
		}
		for entry in scan.entries {
			if self.watched.contains(&(entry.pid, entry.session_id.clone())) {
				continue;
			}
			let sender = self.sender.clone();
			let session_id = entry.session_id.clone();
			let directory = key.clone();
			if platform::watch_exit(entry.pid, entry.process_start_filetime(), move || {
				let _ = sender.send(Input::ProcessExit { config_dir: directory, session_id });
			}) {
				self.watched.insert((entry.pid, entry.session_id.clone()));
			} else if !platform::is_alive(entry.pid, entry.process_start_filetime()) {
				self.model.mark_process_dead(&entry.session_id, now);
			}
		}
	}

	fn backfill(&mut self, config_dir: &Path, now: i64) {
		let key = config_dir.display().to_string();
		for entry in registry::scan(config_dir).entries {
			let Some(path) = find_transcript(config_dir, &entry.session_id) else {
				continue;
			};
			let mut cursor = TranscriptCursor::from_tail(&path, BACKFILL_WINDOW);
			let mut synthesizer = Synthesizer::new(&entry.session_id);
			let Ok(records) = cursor.read_new() else {
				continue;
			};
			for record in &records {
				for signal in synthesizer.feed(record) {
					apply(&mut self.model, &key, &signal);
				}
			}
			self.model.set_transcript_path(&entry.session_id, &path.display().to_string());
			if let Some(first) = halo_core::transcript::first_timestamp(&path) {
				self.model.note_started(&entry.session_id, first);
			}
		}
		self.model.tick(now);
	}
}

pub fn find_transcript(config_dir: &Path, session_id: &str) -> Option<PathBuf> {
	let file = format!("{session_id}.jsonl");
	fs::read_dir(config_dir.join("projects")).ok()?.flatten().map(|project| project.path().join(&file)).find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
	use std::sync::mpsc;
	use std::sync::{Arc, Mutex};
	use std::thread;
	use std::time::Duration;

	use halo_core::decision::Decision;
	use halo_core::model::SILENT_AGENT_MS;
	use halo_core::wire::{self, Envelope, EnvelopeKind, Reply, PROTOCOL_VERSION};
	use serde_json::{json, Map, Value};

	use super::{Engine, Input, HOLD_MS};

	fn envelope(payload: Value, wait: bool) -> Envelope {
		Envelope { v: PROTOCOL_VERSION, kind: EnvelopeKind::Hook, at: 0, config_dir: "C:/cfg".to_owned(), claude_pid: None, wait, payload }
	}

	fn harness(name: &str) -> (Engine, mpsc::Receiver<Input>) {
		let (sender, receiver) = mpsc::channel();
		let shared = Arc::new(Mutex::new(sender.clone()));
		wire::listen(name, move |envelope, responder| {
			let _ = shared.lock().unwrap().send(Input::Envelope(envelope, responder));
		})
		.unwrap();
		(Engine::new("secret".to_owned(), Vec::new(), sender, true), receiver)
	}

	fn ask(name: &str, payload: Value) -> mpsc::Receiver<Option<Reply>> {
		let (sender, receiver) = mpsc::channel();
		let name = name.to_owned();
		thread::spawn(move || {
			let _ = sender.send(wire::deliver(&name, &envelope(payload, true)).ok().flatten());
		});
		receiver
	}

	fn blocking_id(engine: &Engine) -> u64 {
		engine.snapshot(0).sessions[0].blocking.as_ref().unwrap().id
	}

	#[test]
	fn a_permission_is_answered_from_the_island() {
		let name = format!("claude-halo-engine-{}-a", std::process::id());
		let (mut engine, inputs) = harness(&name);
		let reply = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "npm publish" } }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 0);
		let id = blocking_id(&engine);
		assert!(engine.snapshot(0).sessions[0].blocking.as_ref().unwrap().answerable);
		engine.ingest(Input::Answer { blocking_id: id, decision: Decision::Allow, answers: None }, 1);
		let reply = reply.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
		assert_eq!(reply.token, "secret");
		assert_eq!(reply.output.unwrap()["hookSpecificOutput"]["decision"]["behavior"], "allow");
		assert!(engine.snapshot(1).sessions[0].blocking.is_none());
	}

	#[test]
	fn a_question_is_answered_with_the_chosen_label() {
		let name = format!("claude-halo-engine-{}-b", std::process::id());
		let (mut engine, inputs) = harness(&name);
		let questions = json!({ "questions": [{ "question": "Quel port ?", "header": "Port", "multiSelect": false, "options": [{ "label": "8080", "description": "" }] }] });
		let reply = ask(&name, json!({ "hook_event_name": "PreToolUse", "session_id": "s", "tool_name": "AskUserQuestion", "tool_use_id": "q", "tool_input": questions }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 0);
		let mut answers = Map::new();
		answers.insert("Quel port ?".to_owned(), Value::String("8080".to_owned()));
		engine.ingest(Input::Answer { blocking_id: blocking_id(&engine), decision: Decision::Answer, answers: Some(answers) }, 1);
		let output = reply.recv_timeout(Duration::from_secs(5)).unwrap().unwrap().output.unwrap();
		assert_eq!(output["hookSpecificOutput"]["updatedInput"]["answers"]["Quel port ?"], "8080");
	}

	#[test]
	fn the_terminal_and_the_hold_limit_hand_the_decision_back() {
		let name = format!("claude-halo-engine-{}-c", std::process::id());
		let (mut engine, inputs) = harness(&name);
		let first = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "s", "tool_name": "Write" }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 0);
		engine.ingest(Input::Answer { blocking_id: blocking_id(&engine), decision: Decision::Terminal, answers: None }, 1);
		assert_eq!(first.recv_timeout(Duration::from_secs(5)).unwrap().unwrap().output, None);
		let session = &engine.snapshot(1).sessions[0];
		assert!(session.blocking.is_some());
		assert!(!session.blocking.as_ref().unwrap().answerable);
		let second = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "t", "tool_name": "Write" }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 10);
		assert!(engine.deadline().is_some_and(|deadline| deadline <= 10 + HOLD_MS));
		engine.tick(10 + HOLD_MS);
		assert_eq!(second.recv_timeout(Duration::from_secs(5)).unwrap().unwrap().output, None);
	}

	#[test]
	fn follow_only_and_every_release_hand_back_no_decision() {
		let name = format!("claude-halo-engine-{}-f", std::process::id());
		let (mut engine, inputs) = harness(&name);
		engine.ingest(Input::SetAnswers(false), 0);
		let followed = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "rm -rf build" } }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 0);
		assert_eq!(followed.recv_timeout(Duration::from_secs(5)).unwrap().unwrap().output, None);
		assert!(!engine.snapshot(0).sessions[0].blocking.as_ref().unwrap().answerable);
		engine.ingest(Input::Answer { blocking_id: blocking_id(&engine), decision: Decision::Allow, answers: None }, 1);
		assert!(engine.waiting.is_empty());
		engine.ingest(Input::SetAnswers(true), 2);
		let released = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "t", "tool_name": "Bash" }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 3);
		engine.ingest(Input::ReleaseAll, 4);
		assert_eq!(released.recv_timeout(Duration::from_secs(5)).unwrap().unwrap().output, None);
	}

	#[test]
	fn an_idle_registry_never_releases_a_pending_ask() {
		let name = format!("claude-halo-engine-{}-g", std::process::id());
		let (mut engine, inputs) = harness(&name);
		let directory = tempfile::tempdir().unwrap();
		std::fs::create_dir_all(directory.path().join("sessions")).unwrap();
		let pid = std::process::id();
		std::fs::write(directory.path().join("sessions").join(format!("{pid}.json")), format!(r#"{{"pid":{pid},"sessionId":"s","cwd":"C:/x","startedAt":1,"kind":"interactive","entrypoint":"cli","status":"idle","statusUpdatedAt":9999999999999}}"#)).unwrap();
		let reply = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "echo manual" } }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 10);
		engine.ingest(Input::RegistryChanged(directory.path().to_path_buf()), 20);
		assert!(engine.snapshot(20).sessions[0].blocking.as_ref().unwrap().answerable);
		assert!(reply.recv_timeout(Duration::from_millis(300)).is_err());
		engine.ingest(Input::Answer { blocking_id: blocking_id(&engine), decision: Decision::Deny, answers: None }, 30);
		assert_eq!(reply.recv_timeout(Duration::from_secs(5)).unwrap().unwrap().output.unwrap()["hookSpecificOutput"]["decision"]["behavior"], "deny");
	}

	#[test]
	fn a_second_permission_after_a_finished_turn_is_held() {
		let name = format!("claude-halo-engine-{}-h", std::process::id());
		let (mut engine, inputs) = harness(&name);
		let first = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "echo allow-test > allow.txt" } }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 10);
		engine.ingest(Input::Answer { blocking_id: blocking_id(&engine), decision: Decision::Allow, answers: None }, 20);
		assert!(first.recv_timeout(Duration::from_secs(5)).unwrap().unwrap().output.is_some());
		for (at, event) in [(30, json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash", "tool_use_id": "t1" })), (40, json!({ "hook_event_name": "Stop", "session_id": "s" }))] {
			engine.ingest(Input::Envelope(envelope(event, false), None), at);
		}
		let second = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "s", "tool_name": "Bash", "tool_input": { "command": "echo manual > m.txt" }, "cwd": "x" }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 200_000);
		engine.tick(200_001);
		assert!(second.recv_timeout(Duration::from_millis(300)).is_err());
		assert!(engine.snapshot(200_001).sessions[0].blocking.as_ref().unwrap().answerable);
	}

	#[test]
	fn every_handed_back_request_says_why() {
		let name = format!("claude-halo-engine-{}-r", std::process::id());
		let (mut engine, inputs) = harness(&name);
		let reason = |engine: &Engine, session: &str| engine.snapshot(0).sessions.iter().find(|view| view.id == session).and_then(|view| view.blocking.as_ref()).and_then(|blocking| blocking.handback.clone());
		engine.ingest(Input::Envelope(envelope(json!({ "hook_event_name": "PermissionRequest", "session_id": "old", "tool_name": "Bash" }), false), None), 1);
		assert_eq!(reason(&engine, "old").as_deref(), Some("noWaitHook"));
		engine.ingest(Input::Envelope(envelope(json!({ "hook_event_name": "PermissionRequest", "session_id": "bot", "tool_name": "Bash", "halo_skip": "agent" }), false), None), 2);
		assert_eq!(reason(&engine, "bot").as_deref(), Some("agent"));
		engine.ingest(Input::SetAnswers(false), 3);
		let off = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "off", "tool_name": "Bash" }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 4);
		assert!(off.recv_timeout(Duration::from_secs(5)).is_ok());
		assert_eq!(reason(&engine, "off").as_deref(), Some("answersOff"));
		engine.ingest(Input::SetAnswers(true), 5);
		let game = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "game", "tool_name": "Bash" }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 6);
		engine.ingest(Input::ReleaseAll, 7);
		assert!(game.recv_timeout(Duration::from_secs(5)).is_ok());
		assert_eq!(reason(&engine, "game").as_deref(), Some("game"));
		let late = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "late", "tool_name": "Bash" }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 8);
		engine.tick(8 + HOLD_MS);
		assert!(late.recv_timeout(Duration::from_secs(5)).is_ok());
		assert_eq!(reason(&engine, "late").as_deref(), Some("timeout"));
	}

	fn agent_files(directory: &std::path::Path, id: &str, meta: &str, at: i64) {
		std::fs::create_dir_all(directory).unwrap();
		for (path, text) in [(directory.join(format!("agent-{id}.jsonl")), "{}\n"), (directory.join(format!("agent-{id}.meta.json")), meta)] {
			std::fs::write(&path, text).unwrap();
			std::fs::File::options().write(true).open(&path).unwrap().set_modified(std::time::UNIX_EPOCH + Duration::from_millis(at as u64)).unwrap();
		}
	}

	#[test]
	fn halo_started_while_agents_run_shows_only_the_running_ones() {
		let directory = tempfile::tempdir().unwrap();
		let now = halo_core::time::now_ms();
		let pid = std::process::id();
		std::fs::create_dir_all(directory.path().join("sessions")).unwrap();
		std::fs::write(directory.path().join("sessions").join(format!("{pid}.json")), format!(r#"{{"pid":{pid},"sessionId":"s","cwd":"C:/x","startedAt":1,"kind":"interactive","entrypoint":"cli","status":"busy","statusUpdatedAt":{now}}}"#)).unwrap();
		let project = directory.path().join("projects").join("x");
		std::fs::create_dir_all(&project).unwrap();
		std::fs::write(project.join("s.jsonl"), "{\"type\":\"user\",\"timestamp\":\"2026-12-09T10:00:00Z\",\"message\":{\"content\":\"Ship it\"}}\n").unwrap();
		let subagents = project.join("s").join("subagents");
		agent_files(&subagents, "running", r#"{"agentType":"general-purpose","description":"Release"}"#, now - 60_000);
		agent_files(&subagents, "done", r#"{"agentType":"general-purpose","description":"Old fix","finished":true}"#, now - 60_000);
		let (sender, _inputs) = mpsc::channel();
		let mut engine = Engine::new("secret".to_owned(), vec![directory.path().to_path_buf()], sender, true);
		engine.start(now);
		let view = engine.snapshot(now);
		let agents: Vec<(&str, bool)> = view.sessions[0].agents.iter().map(|agent| (agent.id.as_str(), agent.ended_at.is_none())).collect();
		assert_eq!(agents, [("running", true)]);
	}

	#[test]
	fn an_agent_without_news_is_checked_against_its_files() {
		let directory = tempfile::tempdir().unwrap();
		let (sender, _inputs) = mpsc::channel();
		let mut engine = Engine::new("secret".to_owned(), Vec::new(), sender, true);
		let start = halo_core::time::now_ms() - SILENT_AGENT_MS;
		let transcript = directory.path().join("s.jsonl").display().to_string();
		for (at, payload) in [
			(start, json!({ "hook_event_name": "UserPromptSubmit", "session_id": "s", "prompt": "go", "transcript_path": transcript })),
			(start + 1, json!({ "hook_event_name": "SubagentStart", "session_id": "s", "agent_id": "voice", "agent_type": "general-purpose" })),
		] {
			engine.ingest(Input::Envelope(Envelope { at, ..envelope(payload, false) }, None), start + 1);
		}
		agent_files(&directory.path().join("s").join("subagents"), "voice", r#"{"agentType":"general-purpose","finished":true}"#, start + 2);
		assert_eq!(engine.snapshot(start + 1).sessions[0].active_agents, 1);
		assert!(engine.deadline().is_some_and(|deadline| deadline <= start + 1 + SILENT_AGENT_MS));
		engine.tick(start + 1 + SILENT_AGENT_MS);
		assert!(engine.snapshot(start + 1 + SILENT_AGENT_MS).sessions[0].agents.is_empty());
	}

	#[test]
	fn the_tool_running_releases_a_waiting_hook() {
		let name = format!("claude-halo-engine-{}-d", std::process::id());
		let (mut engine, inputs) = harness(&name);
		let reply = ask(&name, json!({ "hook_event_name": "PermissionRequest", "session_id": "s", "tool_name": "Bash" }));
		engine.ingest(inputs.recv_timeout(Duration::from_secs(5)).unwrap(), 0);
		engine.ingest(Input::Envelope(envelope(json!({ "hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Bash" }), false), None), 1);
		assert_eq!(reply.recv_timeout(Duration::from_secs(5)).unwrap().unwrap().output, None);
	}
}