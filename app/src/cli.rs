use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use halo_core::hook::HookEvent;
use halo_core::install::{plan_install, plan_uninstall, Change};
use halo_core::model::Model;
use halo_core::time::now_ms;
use halo_core::transcript::replay_file;
use halo_core::view::snapshot;
use halo_core::wire::{self, Envelope, EnvelopeKind, PROTOCOL_VERSION};
use serde_json::Value;

use crate::engine::{Engine, Input};
use crate::locale;

const DELIVERY_TIMEOUT: Duration = Duration::from_millis(1500);
const TAP_TIMEOUT: Duration = Duration::from_millis(300);
const CONNECT_RETRIES: usize = 8;
const PIPE_BUSY: i32 = 231;
const STDIN_LIMIT: u64 = 8 * 1024 * 1024;

pub fn install_dir() -> PathBuf {
	let local = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| wire::home_dir());
	local.join("Programs").join("Claude Halo")
}

pub fn installed_exe() -> PathBuf {
	install_dir().join(if cfg!(windows) { "claude-halo.exe" } else { "claude-halo" })
}

pub fn config_dirs() -> Vec<PathBuf> {
	let mut directories = vec![wire::home_dir().join(".claude")];
	if let Ok(custom) = std::env::var("CLAUDE_CONFIG_DIR") {
		if !custom.trim().is_empty() {
			directories.push(PathBuf::from(custom));
		}
	}
	if let Ok(items) = fs::read_dir(wire::home_dir()) {
		for item in items.flatten() {
			let path = item.path();
			let name = item.file_name().to_string_lossy().to_string();
			if name.starts_with(".claude") && path.is_dir() && (path.join("settings.json").is_file() || path.join("projects").is_dir()) {
				directories.push(path);
			}
		}
	}
	let mut unique: Vec<PathBuf> = Vec::new();
	for directory in directories {
		let key = directory.display().to_string().to_lowercase().trim_end_matches(['\\', '/']).to_owned();
		if !unique.iter().any(|known| known.display().to_string().to_lowercase().trim_end_matches(['\\', '/']) == key) {
			unique.push(directory);
		}
	}
	unique
}

fn read_stdin() -> Vec<u8> {
	let mut buffer = Vec::new();
	let _ = io::stdin().take(STDIN_LIMIT).read_to_end(&mut buffer);
	buffer
}

fn envelope(kind: EnvelopeKind, payload: Value, wait: bool) -> Envelope {
	Envelope {
		v: PROTOCOL_VERSION,
		kind,
		at: now_ms(),
		config_dir: wire::default_config_dir().display().to_string(),
		claude_pid: std::env::var("CLAUDE_PID").ok().and_then(|pid| pid.parse().ok()),
		wait,
		payload,
	}
}

fn deliver_within(envelope: Envelope, timeout: Option<Duration>) -> Option<wire::Reply> {
	let (sender, receiver) = mpsc::channel();
	let name = wire::pipe_name();
	let sent = envelope.clone();
	thread::spawn(move || {
		let mut result = wire::deliver(&name, &sent);
		for _ in 0..CONNECT_RETRIES {
			if !matches!(&result, Err(error) if error.raw_os_error() == Some(PIPE_BUSY)) {
				break;
			}
			thread::sleep(Duration::from_millis(40));
			result = wire::deliver(&name, &sent);
		}
		let _ = sender.send(result);
	});
	let result = match timeout {
		Some(timeout) => receiver.recv_timeout(timeout).ok(),
		None => receiver.recv().ok(),
	};
	match result {
		Some(Ok(reply)) => reply,
		_ => {
			let _ = wire::spool_append(&wire::data_dir(), &Envelope { wait: false, ..envelope });
			None
		}
	}
}

pub fn hook(wait_flag: bool) -> i32 {
	let input = read_stdin();
	let Ok(payload) = serde_json::from_slice::<Value>(&input) else {
		return 0;
	};
	let event = HookEvent::parse(payload.get("hook_event_name").and_then(Value::as_str).unwrap_or(""));
	let waits = event.waits_for_decision(payload.get("tool_name").and_then(Value::as_str));
	if waits != wait_flag {
		return 0;
	}
	if !waits {
		deliver_within(envelope(EnvelopeKind::Hook, payload, false), Some(DELIVERY_TIMEOUT));
		return 0;
	}
	let token = wire::read_token(&wire::data_dir());
	let reply = deliver_within(envelope(EnvelopeKind::Hook, payload, true), None);
	if let (Some(reply), Some(token)) = (reply, token) {
		if reply.token == token {
			if let Some(output) = reply.output {
				let mut stdout = io::stdout();
				let _ = stdout.write_all(output.to_string().as_bytes());
				let _ = stdout.flush();
			}
		}
	}
	0
}

pub fn tap() -> i32 {
	let input = read_stdin();
	{
		let mut stdout = io::stdout();
		let _ = stdout.write_all(&input);
		let _ = stdout.flush();
	}
	if let Ok(payload) = serde_json::from_slice::<Value>(&input) {
		let name = wire::pipe_name();
		let (sender, receiver) = mpsc::channel();
		let message = envelope(EnvelopeKind::Statusline, payload, false);
		thread::spawn(move || {
			let _ = sender.send(wire::deliver(&name, &message));
		});
		let _ = receiver.recv_timeout(TAP_TIMEOUT);
	}
	0
}

fn settings_changes(install: bool, exe: &Path) -> Vec<(Change, Option<String>)> {
	config_dirs()
		.into_iter()
		.map(|directory| {
			let path = directory.join("settings.json");
			let text = fs::read_to_string(&path).unwrap_or_default();
			let plan = if install { plan_install(&path, &text, exe) } else { plan_uninstall(&path, &text) };
			match plan {
				Ok(change) => (change, None),
				Err(error) => (Change { path: path.clone(), before: text.clone(), after: text }, Some(format!("{error:?}"))),
			}
		})
		.collect()
}

pub fn install(install: bool, dry_run: bool, exe: Option<PathBuf>) -> i32 {
	let exe = exe.unwrap_or_else(installed_exe);
	let stamp = format!("{}", now_ms());
	let mut status = 0;
	for (change, error) in settings_changes(install, &exe) {
		if let Some(error) = error {
			locale::warn("cli.unreadable", &[("path", &change.path.display()), ("error", &error)]);
			status = 1;
			continue;
		}
		if change.is_empty() {
			locale::say("cli.unchanged", &[("path", &change.path.display())]);
			continue;
		}
		print!("{}", change.diff(&locale::t("cli.before", &[]), &locale::t("cli.after", &[])));
		if dry_run {
			locale::say("cli.simulated", &[("path", &change.path.display())]);
			continue;
		}
		match change.apply(&stamp) {
			Ok(Some(backup)) => locale::say("cli.writtenWithBackup", &[("path", &change.path.display()), ("backup", &backup.display())]),
			Ok(None) => locale::say("cli.written", &[("path", &change.path.display())]),
			Err(error) => {
				locale::warn("cli.writeFailed", &[("path", &change.path.display()), ("error", &error)]);
				status = 1;
			}
		}
	}
	status
}

pub fn replay(path: &Path) -> i32 {
	let mut model = Model::new();
	match replay_file(&mut model, "replay", path, None) {
		Ok(count) => {
			let view = snapshot(&model, now_ms());
			locale::say("cli.replayed", &[("count", &count)]);
			println!("{}", serde_json::to_string_pretty(&view).unwrap_or_default());
			0
		}
		Err(error) => {
			locale::warn("cli.readFailed", &[("error", &error)]);
			1
		}
	}
}

pub fn run_loop(answers: bool, on_ready: impl FnOnce(mpsc::Sender<Input>), mut on_change: impl FnMut(&Engine, i64)) -> io::Result<()> {
	let data = wire::data_dir();
	let token = wire::new_token();
	wire::write_token(&data, &token)?;
	let (sender, receiver) = mpsc::channel::<Input>();
	let pipe_sender = Arc::new(Mutex::new(sender.clone()));
	wire::listen(&wire::pipe_name(), move |envelope, responder| {
		if let Ok(sender) = pipe_sender.lock() {
			let _ = sender.send(Input::Envelope(envelope, responder));
		}
	})?;
	on_ready(sender.clone());
	let mut engine = Engine::new(token, config_dirs(), sender, answers);
	let now = now_ms();
	engine.start(now);
	for spooled in wire::spool_drain(&data) {
		engine.ingest(Input::Envelope(spooled, None), now);
	}
	engine.tick(now);
	on_change(&engine, now);
	loop {
		let now = now_ms();
		if data.join("spool.jsonl").exists() || data.join("spool.1.jsonl").exists() {
			for spooled in wire::spool_drain(&data) {
				engine.ingest(Input::Envelope(spooled, None), now);
			}
		}
		let input = match engine.deadline() {
			Some(deadline) => receiver.recv_timeout(Duration::from_millis((deadline - now).clamp(0, 3_600_000) as u64 + 1)),
			None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
		};
		let now = now_ms();
		let changed = match input {
			Ok(input) => engine.ingest(input, now) | engine.tick(now),
			Err(RecvTimeoutError::Timeout) => engine.tick(now),
			Err(RecvTimeoutError::Disconnected) => return Ok(()),
		};
		if changed {
			on_change(&engine, now);
		}
	}
}

pub fn collect() -> i32 {
	let result = run_loop(false, |_| {}, |engine, now| {
		let view = engine.snapshot(now);
		let line = serde_json::json!({
			"at": now,
			"visible": engine.presence().is_visible(),
			"live": view.live_sessions,
			"blocking": view.blocking,
			"agents": view.active_agents,
			"sessions": view.sessions.iter().map(|session| serde_json::json!({
				"title": session.title,
				"urgency": session.urgency,
				"tool": session.tool,
				"detail": session.detail,
				"question": session.question,
				"agents": session.active_agents,
			})).collect::<Vec<_>>(),
			"alerts": view.alerts,
		});
		println!("{line}");
		let _ = io::stdout().flush();
	});
	match result {
		Ok(()) => 0,
		Err(error) => {
			locale::warn("cli.collectorFailed", &[("error", &error)]);
			1
		}
	}
}