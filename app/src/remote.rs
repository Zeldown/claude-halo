use std::collections::HashMap;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use halo_core::model::Urgency;
use halo_core::time::now_ms;
use halo_core::undocumented::registry_bridge;
use halo_core::view::SessionView;
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::console;
use crate::gui::Shared;
use crate::{locale, native};

const QUIET_MS: i64 = 5_000;
const RETRY: Duration = Duration::from_secs(2);
const GIVE_UP: Duration = Duration::from_secs(600);
const PROOF: Duration = Duration::from_secs(8);
const EVENT: &str = "halo://remote";
const HEALTH_EVENT: &str = "halo://remote-health";

#[derive(Default)]
pub struct Remote {
	pending: Mutex<HashMap<String, bool>>,
	health: Mutex<Health>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Health {
	#[default]
	Unchecked,
	Recognised,
	Registry,
	Prompt,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Update {
	session_id: String,
	enabled: bool,
	state: &'static str,
	reason: Option<&'static str>,
}

pub fn setup(app: &tauri::App) {
	let remote = Arc::new(Remote::default());
	app.manage(remote.clone());
	let handle = app.handle().clone();
	thread::spawn(move || {
		thread::sleep(Duration::from_secs(5));
		check_health(&handle, &remote);
	});
}

fn registry_entries() -> Vec<(u32, Value)> {
	let mut entries = Vec::new();
	for directory in crate::cli::config_dirs() {
		let Ok(items) = std::fs::read_dir(directory.join("sessions")) else {
			continue;
		};
		for item in items.flatten() {
			let path = item.path();
			let pid = path.file_stem().and_then(|stem| stem.to_str()).and_then(|stem| stem.parse().ok());
			let entry = std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok());
			if let (Some(pid), Some(entry)) = (pid, entry) {
				entries.push((pid, entry));
			}
		}
	}
	entries
}

fn registry_entry(pid: u32) -> Option<Value> {
	registry_entries().into_iter().find(|(entry_pid, _)| *entry_pid == pid).map(|(_, entry)| entry)
}

fn bridge_of(pid: u32) -> Option<bool> {
	registry_entry(pid).as_ref().and_then(registry_bridge)
}

fn settled(entry: &Value) -> bool {
	let idle = entry.get("status").and_then(Value::as_str) == Some("idle");
	idle && entry.get("statusUpdatedAt").and_then(Value::as_i64).is_some_and(|at| now_ms() - at >= QUIET_MS)
}

fn quiet(entry: &Value, session: &SessionView) -> bool {
	settled(entry) && session.blocking.is_none() && session.tool.is_none() && !matches!(session.urgency, Urgency::Working | Urgency::Blocking | Urgency::Question)
}

fn run_sender(pid: u32, mode: Option<&str>) -> i32 {
	let Ok(exe) = std::env::current_exe() else {
		return console::UNREACHABLE;
	};
	let mut command = Command::new(exe);
	command.args(["console-send", "--pid", &pid.to_string()]);
	if let Some(mode) = mode {
		command.arg(mode);
	}
	hide(&mut command);
	command.status().ok().and_then(|status| status.code()).unwrap_or(console::UNREACHABLE)
}

#[cfg(windows)]
fn hide(command: &mut Command) {
	use std::os::windows::process::CommandExt;
	command.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hide(_command: &mut Command) {}

fn set_health(app: &AppHandle, remote: &Remote, health: Health) {
	if let Ok(mut current) = remote.health.lock() {
		if *current != health {
			*current = health;
			let _ = app.emit(HEALTH_EVENT, health);
		}
	}
}

fn check_health(app: &AppHandle, remote: &Remote) -> Health {
	let entries = registry_entries();
	if !entries.is_empty() && entries.iter().all(|(_, entry)| registry_bridge(entry).is_none()) {
		set_health(app, remote, Health::Registry);
		return Health::Registry;
	}
	let readable: Vec<u32> = entries.iter().filter(|(pid, entry)| settled(entry) && native::process_name(*pid).is_some_and(|name| name.eq_ignore_ascii_case("claude.exe"))).map(|(pid, _)| *pid).collect();
	if readable.is_empty() {
		return remote.health.lock().map(|health| *health).unwrap_or_default();
	}
	let health = if readable.iter().any(|pid| run_sender(*pid, Some("--probe")) == console::SENT) { Health::Recognised } else { Health::Prompt };
	set_health(app, remote, health);
	health
}

fn emit(app: &AppHandle, session_id: &str, enabled: bool, state: &'static str, reason: Option<&'static str>) {
	let _ = app.emit(EVENT, Update { session_id: session_id.to_owned(), enabled, state, reason });
}

fn session_of(shared: &Shared, session_id: &str) -> Option<SessionView> {
	shared.latest.lock().ok().and_then(|latest| latest.as_ref().and_then(|payload| payload.snapshot.sessions.iter().find(|session| session.id == session_id).cloned()))
}

fn proven(shared: &Shared, session_id: &str, pid: u32, enabled: bool) -> bool {
	bridge_of(pid) == Some(enabled) || session_of(shared, session_id).is_some_and(|session| session.remote == enabled)
}

enum Step {
	Done,
	Wait,
	Fallback(&'static str),
}

fn attempt(app: &AppHandle, shared: &Shared, remote: &Remote, session_id: &str, enabled: bool) -> Step {
	if !locale::settings().remote_auto {
		return Step::Fallback("manual");
	}
	if matches!(remote.health.lock().map(|health| *health), Ok(Health::Registry | Health::Prompt)) {
		return Step::Fallback("unrecognised");
	}
	let Some(session) = session_of(shared, session_id) else {
		return Step::Fallback("ended");
	};
	if session.wsl.is_some() {
		return Step::Fallback("wsl");
	}
	let Some(pid) = session.pid else {
		return Step::Fallback("unreachable");
	};
	let Some(entry) = registry_entry(pid) else {
		return Step::Fallback("unreachable");
	};
	if entry.get("sessionId").and_then(Value::as_str) != Some(session_id) || !native::process_name(pid).is_some_and(|name| name.eq_ignore_ascii_case("claude.exe")) {
		return Step::Fallback("unreachable");
	}
	if registry_bridge(&entry).is_none() {
		set_health(app, remote, Health::Registry);
		return Step::Fallback("unrecognised");
	}
	if proven(shared, session_id, pid, enabled) {
		return Step::Done;
	}
	if !quiet(&entry, &session) {
		return Step::Wait;
	}
	match run_sender(pid, (!enabled).then_some("--off")) {
		console::SENT => {}
		console::INPUT_PENDING | console::DRAFT => return Step::Wait,
		console::UNRECOGNISED => {
			return if check_health(app, remote) == Health::Prompt { Step::Fallback("unrecognised") } else { Step::Wait };
		}
		_ => return Step::Fallback("unreachable"),
	}
	let started = Instant::now();
	while started.elapsed() < PROOF {
		thread::sleep(Duration::from_millis(400));
		if proven(shared, session_id, pid, enabled) {
			return Step::Done;
		}
	}
	Step::Fallback("noProof")
}

fn fall_back(app: &AppHandle, shared: &Shared, session_id: &str, enabled: bool, reason: &'static str) {
	if reason != "ended" {
		native::set_clipboard(console::REMOTE_CONTROL);
		crate::gui::focus_session_id(shared, session_id);
	}
	emit(app, session_id, enabled, "fallback", Some(reason));
}

#[tauri::command]
pub fn remote_set(app: AppHandle, remote: State<'_, Arc<Remote>>, session_id: String, enabled: bool) -> &'static str {
	if let Ok(mut pending) = remote.pending.lock() {
		if pending.insert(session_id.clone(), enabled).is_some() {
			return "waiting";
		}
	}
	let remote = remote.inner().clone();
	thread::spawn(move || {
		let started = Instant::now();
		let shared = app.state::<Arc<Shared>>().inner().clone();
		loop {
			let Some(wanted) = remote.pending.lock().ok().and_then(|pending| pending.get(&session_id).copied()) else {
				emit(&app, &session_id, enabled, "cancelled", None);
				break;
			};
			match attempt(&app, &shared, &remote, &session_id, wanted) {
				Step::Done => {
					emit(&app, &session_id, wanted, "done", None);
					break;
				}
				Step::Fallback(reason) => {
					fall_back(&app, &shared, &session_id, wanted, reason);
					break;
				}
				Step::Wait if started.elapsed() > GIVE_UP => {
					fall_back(&app, &shared, &session_id, wanted, "busy");
					break;
				}
				Step::Wait => {
					emit(&app, &session_id, wanted, "waiting", None);
					thread::sleep(RETRY);
				}
			}
		}
		if let Ok(mut pending) = remote.pending.lock() {
			pending.remove(&session_id);
		}
	});
	"started"
}

#[tauri::command]
pub fn remote_cancel(remote: State<'_, Arc<Remote>>, session_id: String) {
	if let Ok(mut pending) = remote.pending.lock() {
		pending.remove(&session_id);
	}
}

#[tauri::command]
pub fn remote_health(app: AppHandle, remote: State<'_, Arc<Remote>>) -> Health {
	let remote = remote.inner().clone();
	check_health(&app, &remote)
}