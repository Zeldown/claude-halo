use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::hook::HookInput;
use crate::model::Model;
use crate::time::parse_rfc3339_ms;

const DENIAL_MARKERS: [&str; 3] = ["doesn't want to proceed", "user rejected", "permission denied"];

#[derive(Debug, Clone, PartialEq)]
pub enum Signal {
	Hook(Box<HookInput>),
	Title(String),
	CustomTitle(String),
	Interrupted,
	Prompt(String),
	Owner(String),
	Branch(String),
	AgentDetails { agent_id: String, description: Option<String>, parent_id: Option<String> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimedSignal {
	pub at: i64,
	pub session_id: String,
	pub signal: Signal,
}

#[derive(Debug)]
pub struct TranscriptCursor {
	path: PathBuf,
	offset: u64,
	partial: Vec<u8>,
	skip_first_line: bool,
}

impl TranscriptCursor {
	pub fn from_start(path: impl Into<PathBuf>) -> TranscriptCursor {
		TranscriptCursor { path: path.into(), offset: 0, partial: Vec::new(), skip_first_line: false }
	}

	pub fn from_tail(path: impl Into<PathBuf>, window: u64) -> TranscriptCursor {
		let path = path.into();
		let length = fs::metadata(&path).map(|metadata| metadata.len()).unwrap_or(0);
		let offset = length.saturating_sub(window);
		TranscriptCursor { path, offset, partial: Vec::new(), skip_first_line: offset > 0 }
	}

	pub fn path(&self) -> &Path {
		&self.path
	}

	pub fn offset(&self) -> u64 {
		self.offset
	}

	pub fn read_new(&mut self) -> io::Result<Vec<Value>> {
		let mut file = match File::open(&self.path) {
			Ok(file) => file,
			Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
			Err(error) => return Err(error),
		};
		let length = file.metadata()?.len();
		if length < self.offset {
			self.offset = 0;
			self.partial.clear();
			self.skip_first_line = false;
		}
		if length == self.offset {
			return Ok(Vec::new());
		}
		file.seek(SeekFrom::Start(self.offset))?;
		let mut buffer = Vec::with_capacity((length - self.offset) as usize);
		file.by_ref().take(length - self.offset).read_to_end(&mut buffer)?;
		self.offset += buffer.len() as u64;
		let mut data = std::mem::take(&mut self.partial);
		data.extend_from_slice(&buffer);
		let mut records = Vec::new();
		let mut start = 0;
		for (index, byte) in data.iter().enumerate() {
			if *byte != b'\n' {
				continue;
			}
			let line = &data[start..index];
			start = index + 1;
			if std::mem::take(&mut self.skip_first_line) {
				continue;
			}
			if let Ok(value) = serde_json::from_slice::<Value>(trim_carriage(line)) {
				records.push(value);
			}
		}
		self.partial = data[start..].to_vec();
		Ok(records)
	}
}

fn trim_carriage(line: &[u8]) -> &[u8] {
	line.strip_suffix(b"\r").unwrap_or(line)
}

#[derive(Debug, Default)]
pub struct Synthesizer {
	session_id: String,
	last_at: i64,
	last_text: Option<String>,
	branch: Option<String>,
	tools: Vec<(String, String)>,
}

impl Synthesizer {
	pub fn new(session_id: &str) -> Synthesizer {
		Synthesizer { session_id: session_id.to_owned(), ..Synthesizer::default() }
	}

	fn emit(&self, signal: Signal) -> TimedSignal {
		TimedSignal { at: self.last_at, session_id: self.session_id.clone(), signal }
	}

	fn hook(&self, name: &str, extra: Value) -> TimedSignal {
		let mut payload = json!({ "hook_event_name": name, "session_id": self.session_id });
		if let (Some(target), Value::Object(fields)) = (payload.as_object_mut(), extra) {
			target.extend(fields);
		}
		self.emit(Signal::Hook(Box::new(HookInput::from_value(&payload).unwrap_or_default())))
	}

	pub fn feed(&mut self, record: &Value) -> Vec<TimedSignal> {
		let mut out = Vec::new();
		if let Some(at) = record.get("timestamp").and_then(Value::as_str).and_then(parse_rfc3339_ms) {
			self.last_at = self.last_at.max(at);
		}
		if record.get("isSidechain").and_then(Value::as_bool) == Some(true) {
			return out;
		}
		match record.get("type").and_then(Value::as_str).unwrap_or("") {
			"custom-title" => {
				if let Some(title) = record.get("customTitle").and_then(Value::as_str) {
					out.push(self.emit(Signal::CustomTitle(title.to_owned())));
				}
			}
			"last-prompt" => {
				if let Some(prompt) = record.get("lastPrompt").and_then(Value::as_str) {
					out.push(self.emit(Signal::Prompt(prompt.to_owned())));
				}
			}
			"ai-title" => {
				if let Some(title) = record.get("aiTitle").and_then(Value::as_str) {
					out.push(self.emit(Signal::Title(title.to_owned())));
				}
			}
			"session-owner" => {
				if let Some(owner) = record.get("accountUuid").and_then(Value::as_str) {
					out.push(self.emit(Signal::Owner(owner.to_owned())));
				}
			}
			"user" => self.feed_user(record, &mut out),
			"assistant" => self.feed_assistant(record, &mut out),
			"system" if record.get("subtype").and_then(Value::as_str) == Some("turn_duration") => {
				let message = self.last_text.take();
				out.push(self.hook("Stop", json!({ "last_assistant_message": message })));
			}
			_ => {}
		}
		if let Some(branch) = record.get("gitBranch").and_then(Value::as_str).filter(|branch| !branch.is_empty()) {
			if self.branch.as_deref() != Some(branch) {
				self.branch = Some(branch.to_owned());
				out.push(self.emit(Signal::Branch(branch.to_owned())));
			}
		}
		out
	}

	fn feed_user(&mut self, record: &Value, out: &mut Vec<TimedSignal>) {
		if record.get("isMeta").and_then(Value::as_bool) == Some(true) || record.get("isCompactSummary").and_then(Value::as_bool) == Some(true) {
			return;
		}
		let cwd = record.get("cwd").cloned().unwrap_or(Value::Null);
		match record.pointer("/message/content") {
			Some(Value::String(text)) if is_interruption(text) => {
				self.last_text = None;
				out.push(self.emit(Signal::Interrupted));
			}
			Some(Value::String(text)) => {
				if is_prompt(text) {
					self.last_text = None;
					out.push(self.hook("UserPromptSubmit", json!({ "prompt": text, "cwd": cwd })));
				}
			}
			Some(Value::Array(blocks)) => {
				let mut prompted = false;
				for block in blocks {
					match block.get("type").and_then(Value::as_str) {
						Some("tool_result") => {
							let id = block.get("tool_use_id").and_then(Value::as_str).unwrap_or("").to_owned();
							let name = self.tools.iter().position(|(tool, _)| *tool == id).map(|index| self.tools.remove(index).1).unwrap_or_default();
							let error = block.get("is_error").and_then(Value::as_bool) == Some(true);
							let text = block_text(block.get("content"));
							let denied = error && DENIAL_MARKERS.iter().any(|marker| text.to_lowercase().contains(marker));
							let event = if error { "PostToolUseFailure" } else { "PostToolUse" };
							out.push(self.hook(
								event,
								json!({ "tool_name": name, "tool_use_id": id, "error": if error { Value::String(text) } else { Value::Null }, "is_interrupt": denied, "cwd": cwd }),
							));
						}
						Some("text") if block.get("text").and_then(Value::as_str).is_some_and(is_interruption) => {
							self.last_text = None;
							out.push(self.emit(Signal::Interrupted));
						}
						Some("text") if !prompted => {
							let text = block.get("text").and_then(Value::as_str).unwrap_or("");
							if is_prompt(text) {
								prompted = true;
								self.last_text = None;
								out.push(self.hook("UserPromptSubmit", json!({ "prompt": text, "cwd": cwd })));
							}
						}
						_ => {}
					}
				}
			}
			_ => {}
		}
	}

	fn feed_assistant(&mut self, record: &Value, out: &mut Vec<TimedSignal>) {
		let blocks = record.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
		if record.get("isApiErrorMessage").and_then(Value::as_bool) == Some(true) {
			let error = record.get("error").and_then(Value::as_str).unwrap_or("unknown");
			let message = blocks.iter().find_map(|block| block.get("text").and_then(Value::as_str)).unwrap_or("").to_owned();
			out.push(self.hook("StopFailure", json!({ "error": error, "last_assistant_message": message })));
			return;
		}
		for block in &blocks {
			match block.get("type").and_then(Value::as_str) {
				Some("text") => {
					if let Some(text) = block.get("text").and_then(Value::as_str).filter(|text| !text.trim().is_empty()) {
						self.last_text = Some(text.to_owned());
					}
				}
				Some("tool_use") => {
					let id = block.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
					let name = block.get("name").and_then(Value::as_str).unwrap_or("").to_owned();
					self.tools.push((id.clone(), name.clone()));
					if self.tools.len() > 256 {
						self.tools.remove(0);
					}
					let input = block.get("input").cloned().unwrap_or(Value::Null);
					out.push(self.hook("PreToolUse", json!({ "tool_name": name, "tool_use_id": id, "tool_input": input })));
				}
				_ => {}
			}
		}
	}
}

pub fn is_interruption(text: &str) -> bool {
	text.trim_start().starts_with("[Request interrupted by user")
}

fn is_prompt(text: &str) -> bool {
	crate::model::is_user_prompt(text)
}

fn block_text(content: Option<&Value>) -> String {
	match content {
		Some(Value::String(text)) => text.clone(),
		Some(Value::Array(items)) => items.iter().filter_map(|item| item.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"),
		_ => String::new(),
	}
}

pub fn subagent_signals(session_id: &str, subagents_dir: &Path, since: i64) -> Vec<TimedSignal> {
	let mut signals = Vec::new();
	let Ok(directory) = fs::read_dir(subagents_dir) else {
		return signals;
	};
	for item in directory.flatten() {
		let path = item.path();
		let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
			continue;
		};
		let Some(agent_id) = name.strip_prefix("agent-").and_then(|rest| rest.strip_suffix(".meta.json")) else {
			continue;
		};
		let transcript = subagents_dir.join(format!("agent-{agent_id}.jsonl"));
		if modified_ms(&transcript).is_some_and(|modified| modified < since) {
			continue;
		}
		let Some(meta) = fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()) else {
			continue;
		};
		let (first, last) = edge_timestamps(&transcript);
		let Some(started) = first else {
			continue;
		};
		let kind = meta.get("agentType").and_then(Value::as_str).unwrap_or("agent");
		let hook = |name: &str, at: i64| TimedSignal {
			at,
			session_id: session_id.to_owned(),
			signal: Signal::Hook(Box::new(
				HookInput::from_value(&json!({ "hook_event_name": name, "session_id": session_id, "agent_id": agent_id, "agent_type": kind }))
					.unwrap_or_default(),
			)),
		};
		signals.push(hook("SubagentStart", started));
		signals.push(TimedSignal {
			at: started,
			session_id: session_id.to_owned(),
			signal: Signal::AgentDetails {
				agent_id: agent_id.to_owned(),
				description: meta.get("description").and_then(Value::as_str).map(str::to_owned),
				parent_id: meta.get("parentAgentId").and_then(Value::as_str).map(str::to_owned),
			},
		});
		if meta.get("finished").and_then(Value::as_bool) == Some(true) {
			signals.push(hook("SubagentStop", last.unwrap_or(started)));
		}
	}
	signals
}

fn modified_ms(path: &Path) -> Option<i64> {
	let modified = fs::metadata(path).ok()?.modified().ok()?;
	modified.duration_since(std::time::UNIX_EPOCH).ok().map(|duration| duration.as_millis() as i64)
}

pub fn first_timestamp(path: &Path) -> Option<i64> {
	edge_timestamps(path).0
}

fn edge_timestamps(path: &Path) -> (Option<i64>, Option<i64>) {
	let Ok(mut file) = File::open(path) else {
		return (None, None);
	};
	let length = file.metadata().map(|metadata| metadata.len()).unwrap_or(0);
	let mut head = vec![0; 65_536.min(length as usize)];
	if file.read_exact(&mut head).is_err() {
		return (None, None);
	}
	let first = String::from_utf8_lossy(&head).lines().find_map(line_timestamp);
	let window = 65_536.min(length);
	let mut tail = vec![0; window as usize];
	let last = file.seek(SeekFrom::Start(length - window)).ok().and_then(|_| file.read_exact(&mut tail).ok()).and_then(|_| {
		let text = String::from_utf8_lossy(&tail).into_owned();
		text.lines().rev().find_map(line_timestamp)
	});
	(first, last)
}

fn line_timestamp(line: &str) -> Option<i64> {
	let value: Value = serde_json::from_str(line).ok()?;
	value.get("timestamp").and_then(Value::as_str).and_then(parse_rfc3339_ms)
}

pub fn apply(model: &mut Model, config_dir: &str, timed: &TimedSignal) -> bool {
	match &timed.signal {
		Signal::Hook(input) => model.apply_hook(timed.at, config_dir, input),
		Signal::Title(title) => model.set_ai_title(&timed.session_id, title),
		Signal::CustomTitle(title) => model.set_custom_title(&timed.session_id, title),
		Signal::Interrupted => model.interrupt(&timed.session_id, timed.at),
		Signal::Prompt(prompt) => model.set_last_prompt(&timed.session_id, prompt, timed.at),
		Signal::Owner(owner) => model.set_owner(&timed.session_id, owner),
		Signal::Branch(branch) => model.set_branch(&timed.session_id, branch),
		Signal::AgentDetails { agent_id, description, parent_id } => {
			model.set_agent_details(&timed.session_id, agent_id, description.as_deref(), parent_id.as_deref())
		}
	}
}

#[derive(Debug, Clone, PartialEq)]
pub struct FoundAgent {
	pub id: String,
	pub kind: String,
	pub description: Option<String>,
	pub parent_id: Option<String>,
	pub started_at: i64,
	pub last_at: i64,
	pub tool: Option<(String, Option<String>)>,
	pub waiting: bool,
	pub finished: bool,
}

fn modified_or_created(path: &Path, created: bool) -> Option<i64> {
	let metadata = fs::metadata(path).ok()?;
	let time = if created { metadata.created().ok()? } else { metadata.modified().ok()? };
	time.duration_since(std::time::UNIX_EPOCH).ok().map(|duration| duration.as_millis() as i64)
}

pub fn found_agents(subagents_dir: &Path, now: i64, active_within: i64, known: &[&str]) -> Vec<FoundAgent> {
	let mut agents = Vec::new();
	let Ok(directory) = fs::read_dir(subagents_dir) else {
		return agents;
	};
	for item in directory.flatten() {
		let path = item.path();
		let Some(id) = path.file_name().and_then(|name| name.to_str()).and_then(|name| name.strip_prefix("agent-")).and_then(|rest| rest.strip_suffix(".meta.json")).map(str::to_owned) else {
			continue;
		};
		let Some(last_at) = last_change(subagents_dir, &id) else {
			continue;
		};
		if now - last_at > active_within && !known.contains(&id.as_str()) {
			continue;
		}
		if let Some(agent) = read_found_agent(subagents_dir, &id, last_at, false) {
			agents.push(agent);
		}
	}
	let mut index = 0;
	while index < agents.len() {
		if !agents[index].finished {
			if let Some(parent) = agents[index].parent_id.clone() {
				if !agents.iter().any(|agent| agent.id == parent) {
					let last_at = last_change(subagents_dir, &parent).unwrap_or(agents[index].started_at);
					if let Some(agent) = read_found_agent(subagents_dir, &parent, last_at, true) {
						agents.push(agent);
					}
				}
			}
		}
		index += 1;
	}
	agents
}

fn last_change(subagents_dir: &Path, id: &str) -> Option<i64> {
	let transcript = modified_or_created(&subagents_dir.join(format!("agent-{id}.jsonl")), false)?;
	let meta = modified_or_created(&subagents_dir.join(format!("agent-{id}.meta.json")), false);
	Some(meta.map_or(transcript, |meta| meta.max(transcript)))
}

fn read_found_agent(subagents_dir: &Path, id: &str, last_at: i64, ancestor: bool) -> Option<FoundAgent> {
	let path = subagents_dir.join(format!("agent-{id}.meta.json"));
	let meta = fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok())?;
	let (tool, waiting) = last_activity(&subagents_dir.join(format!("agent-{id}.jsonl")));
	Some(FoundAgent {
		id: id.to_owned(),
		kind: meta.get("agentType").and_then(Value::as_str).unwrap_or("agent").to_owned(),
		description: meta.get("description").and_then(Value::as_str).map(str::to_owned),
		parent_id: meta.get("parentAgentId").and_then(Value::as_str).map(str::to_owned),
		started_at: modified_or_created(&path, true).unwrap_or(last_at),
		last_at,
		tool,
		waiting: waiting || ancestor,
		finished: meta.get("finished").and_then(Value::as_bool) == Some(true),
	})
}

fn last_activity(path: &Path) -> (Option<(String, Option<String>)>, bool) {
	let mut cursor = TranscriptCursor::from_tail(path, 16_384);
	let Ok(records) = cursor.read_new() else {
		return (None, false);
	};
	let mut tool = None;
	let mut waiting = false;
	for record in records.iter().rev() {
		let blocks = record.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
		match record.get("type").and_then(Value::as_str) {
			Some("assistant") => {
				if let Some(block) = blocks.iter().rev().find(|block| block.get("type").and_then(Value::as_str) == Some("tool_use")) {
					let name = block.get("name").and_then(Value::as_str).unwrap_or("").to_owned();
					let input = block.get("input");
					let detail = input.and_then(|input| input.get("description")).and_then(Value::as_str).map(str::to_owned).or_else(|| crate::model::tool_detail(&name, input));
					waiting = waiting || matches!(name.as_str(), "Agent" | "Task" | "SendMessage") || input.and_then(|input| input.get("run_in_background")).and_then(Value::as_bool) == Some(true);
					tool = Some((name, detail));
				}
				break;
			}
			Some("user") => {
				let launched = blocks.iter().any(|block| {
					block.get("type").and_then(Value::as_str) == Some("tool_result") && {
						let text = block_text(block.get("content")).to_lowercase();
						text.contains("launched") || text.contains("running in background") || text.contains("in the background")
					}
				});
				if launched {
					waiting = true;
				}
			}
			_ => {}
		}
	}
	(tool, waiting)
}

pub fn last_turn_interrupted(path: &Path) -> Option<bool> {
	let mut cursor = TranscriptCursor::from_tail(path, 65_536);
	let records = cursor.read_new().ok()?;
	for record in records.iter().rev() {
		match record.get("type").and_then(Value::as_str) {
			Some("system") if record.get("subtype").and_then(Value::as_str) == Some("turn_duration") => return Some(false),
			Some("assistant") => return Some(false),
			Some("user") => {
				let content = record.pointer("/message/content");
				let interrupted = match content {
					Some(Value::String(text)) => is_interruption(text),
					Some(Value::Array(blocks)) => blocks.iter().any(|block| block.get("text").and_then(Value::as_str).is_some_and(is_interruption)),
					_ => false,
				};
				if interrupted {
					return Some(true);
				}
			}
			_ => {}
		}
	}
	None
}

pub fn replay_file(model: &mut Model, config_dir: &str, path: &Path, window: Option<u64>) -> io::Result<usize> {
	let session_id = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("").to_owned();
	let mut cursor = match window {
		Some(window) => TranscriptCursor::from_tail(path, window),
		None => TranscriptCursor::from_start(path),
	};
	let mut synthesizer = Synthesizer::new(&session_id);
	let mut signals: Vec<TimedSignal> = cursor.read_new()?.iter().flat_map(|record| synthesizer.feed(record)).collect();
	let earliest = signals.first().map(|signal| signal.at).unwrap_or(i64::MIN);
	let subagents = path.with_extension("").join("subagents");
	signals.extend(subagent_signals(&session_id, &subagents, earliest).into_iter().filter(|signal| signal.at >= earliest));
	signals.sort_by_key(|signal| signal.at);
	for signal in &signals {
		apply(model, config_dir, signal);
	}
	Ok(signals.len())
}

#[cfg(test)]
mod tests {
	use super::{Synthesizer, TranscriptCursor};
	use crate::transcript::Signal;
	use serde_json::json;
	use std::fs::{self, OpenOptions};
	use std::io::Write;

	#[test]
	fn cursor_keeps_partial_lines_and_survives_truncation() {
		let directory = tempfile::tempdir().unwrap();
		let path = directory.path().join("t.jsonl");
		fs::write(&path, "{\"a\":1}\n{\"b\":").unwrap();
		let mut cursor = TranscriptCursor::from_start(&path);
		assert_eq!(cursor.read_new().unwrap().len(), 1);
		OpenOptions::new().append(true).open(&path).unwrap().write_all(b"2}\nnot json\n{\"c\":3}\r\n").unwrap();
		let records = cursor.read_new().unwrap();
		assert_eq!(records, vec![json!({"b": 2}), json!({"c": 3})]);
		fs::write(&path, "{\"d\":4}\n").unwrap();
		assert_eq!(cursor.read_new().unwrap(), vec![json!({"d": 4})]);
		fs::remove_file(&path).unwrap();
		assert!(cursor.read_new().unwrap().is_empty());
	}

	#[test]
	fn tail_cursor_drops_the_cut_line() {
		let directory = tempfile::tempdir().unwrap();
		let path = directory.path().join("t.jsonl");
		fs::write(&path, "{\"first\":\"xxxxxxxxxxxxxxxx\"}\n{\"second\":2}\n").unwrap();
		let mut cursor = TranscriptCursor::from_tail(&path, 20);
		assert_eq!(cursor.read_new().unwrap(), vec![json!({"second": 2})]);
	}

	#[test]
	fn synthesizes_a_turn() {
		let mut synthesizer = Synthesizer::new("s");
		let records = [
			json!({"type": "user", "timestamp": "2026-12-07T10:00:00Z", "gitBranch": "main", "message": {"role": "user", "content": "Lance les tests"}}),
			json!({"type": "assistant", "timestamp": "2026-12-07T10:00:01Z", "message": {"content": [{"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "npm test"}}]}}),
			json!({"type": "user", "timestamp": "2026-12-07T10:00:05Z", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]}}),
			json!({"type": "assistant", "timestamp": "2026-12-07T10:00:06Z", "message": {"content": [{"type": "text", "text": "Tout est vert. Je commite ?"}]}}),
			json!({"type": "system", "subtype": "turn_duration", "timestamp": "2026-12-07T10:00:06Z"}),
			json!({"type": "ai-title", "aiTitle": "Tests"}),
		];
		let signals: Vec<_> = records.iter().flat_map(|record| synthesizer.feed(record)).collect();
		let names: Vec<String> = signals
			.iter()
			.map(|signal| match &signal.signal {
				Signal::Hook(input) => input.hook_event_name.clone(),
				Signal::Title(_) => "Title".to_owned(),
				Signal::Branch(_) => "Branch".to_owned(),
				_ => "Other".to_owned(),
			})
			.collect();
		assert_eq!(names, ["UserPromptSubmit", "Branch", "PreToolUse", "PostToolUse", "Stop", "Title"]);
		let Signal::Hook(post) = &signals[3].signal else { panic!() };
		assert_eq!(post.tool_name.as_deref(), Some("Bash"));
		let Signal::Hook(stop) = &signals[4].signal else { panic!() };
		assert_eq!(stop.last_assistant_message.as_deref(), Some("Tout est vert. Je commite ?"));
	}

	#[test]
	fn api_errors_become_stop_failures() {
		let mut synthesizer = Synthesizer::new("s");
		let signals = synthesizer.feed(&json!({
			"type": "assistant", "timestamp": "2026-11-16T21:52:09.634Z", "isApiErrorMessage": true, "error": "server_error",
			"message": {"content": [{"type": "text", "text": "API Error: Can't reach the API server"}]}
		}));
		let Signal::Hook(input) = &signals[0].signal else { panic!() };
		assert_eq!(input.hook_event_name, "StopFailure");
		assert_eq!(input.error_kind().as_deref(), Some("server_error"));
	}

	#[test]
	fn meta_sidechain_and_local_commands_are_not_prompts() {
		let mut synthesizer = Synthesizer::new("s");
		assert!(synthesizer.feed(&json!({"type": "user", "isMeta": true, "message": {"content": "x"}})).is_empty());
		assert!(synthesizer.feed(&json!({"type": "user", "isSidechain": true, "message": {"content": "x"}})).is_empty());
		assert!(synthesizer.feed(&json!({"type": "user", "message": {"content": "<command-name>/clear</command-name>"}})).is_empty());
	}
}