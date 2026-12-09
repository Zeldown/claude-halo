use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use halo_core::hook::HookEvent;
use halo_core::install::{plan_install, plan_uninstall, Change, Launcher};
use halo_core::model::Model;
use halo_core::registry;
use halo_core::time::now_ms;
use halo_core::transcript::replay_file;
use halo_core::view::snapshot;
use halo_core::wire::{self, Envelope, EnvelopeKind, PROTOCOL_VERSION};
use serde_json::Value;

use crate::engine::{Engine, Input};
use crate::locale;
use crate::platform;
use crate::plugins;

const DELIVERY_TIMEOUT: Duration = Duration::from_millis(1500);
const TAP_TIMEOUT: Duration = Duration::from_millis(300);
const CONNECT_RETRIES: usize = 8;
const PIPE_BUSY: i32 = 231;
const AGENTS_SCAN_MS: i64 = 3_000;
const REGISTRY_ATTEMPTS: u32 = 4;
const STDIN_LIMIT: u64 = 8 * 1024 * 1024;
pub const INTERNAL: &str = "CLAUDE_HALO_INTERNAL";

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

static ORIGIN: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn set_wsl_origin(distro: &str, config: &str) {
	let _ = ORIGIN.set(halo_core::install::wsl_config_dir(distro, config));
}

fn envelope(kind: EnvelopeKind, payload: Value, wait: bool) -> Envelope {
	Envelope {
		v: PROTOCOL_VERSION,
		kind,
		at: now_ms(),
		config_dir: ORIGIN.get().cloned().unwrap_or_else(|| wire::default_config_dir().display().to_string()),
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

fn launched_by_halo(value: Option<std::ffi::OsString>) -> bool {
	value.is_some_and(|value| value == "1")
}

pub fn hook(wait_flag: bool) -> i32 {
	let input = read_stdin();
	if launched_by_halo(std::env::var_os(INTERNAL)) {
		return 0;
	}
	let Ok(payload) = serde_json::from_slice::<Value>(&input) else {
		return 0;
	};
	let event = HookEvent::parse(payload.get("hook_event_name").and_then(Value::as_str).unwrap_or(""));
	let decides = event.waits_for_decision(payload.get("tool_name").and_then(Value::as_str));
	let skip = match (decides, wait_flag) {
		(false, _) => None,
		(true, false) => Some("noWaitHook"),
		(true, true) => skip_reason(&payload),
	};
	let mut payload = payload;
	if let Some(object) = payload.as_object_mut() {
		object.insert("halo_remote".to_owned(), Value::Bool(std::env::var("CLAUDE_CODE_BRIDGE_SESSION_ID").is_ok_and(|value| !value.is_empty())));
	}
	if !decides || skip.is_some() {
		if let (Some(reason), Some(object)) = (skip, payload.as_object_mut()) {
			object.insert("halo_skip".to_owned(), Value::String(reason.to_owned()));
		}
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

fn skip_reason(payload: &Value) -> Option<&'static str> {
	if payload.get("agent_id").and_then(Value::as_str).is_some_and(|id| !id.is_empty()) {
		return Some("agent");
	}
	if std::env::var("ATHENA_AGENT").is_ok_and(|agent| !agent.trim().is_empty()) {
		return Some("agent");
	}
	let Some(session_id) = payload.get("session_id").and_then(Value::as_str) else {
		return Some("notInteractive");
	};
	let config_dir = ORIGIN.get().map(PathBuf::from).unwrap_or_else(wire::default_config_dir);
	for _ in 0..REGISTRY_ATTEMPTS {
		if let Some(entry) = registry::scan(&config_dir).entries.into_iter().find(|entry| entry.session_id == session_id) {
			return (entry.kind.as_deref() != Some("interactive")).then_some("notInteractive");
		}
		thread::sleep(Duration::from_millis(150));
	}
	Some("notInteractive")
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

pub struct Target {
	pub settings: Option<PathBuf>,
	pub answers: bool,
	pub wsl: Vec<locale::WslInstall>,
}

fn wsl_command(arguments: &[&str]) -> Option<Vec<u8>> {
	let mut command = std::process::Command::new("wsl.exe");
	command.args(arguments).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
	#[cfg(windows)]
	{
		use std::os::windows::process::CommandExt;
		command.creation_flags(0x0800_0000);
	}
	command.output().ok().filter(|output| output.status.success()).map(|output| output.stdout)
}

pub fn wsl_installs() -> Vec<locale::WslInstall> {
	let Some(listing) = wsl_command(&["-l", "-q"]) else {
		return Vec::new();
	};
	let units: Vec<u16> = listing.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
	let mut installs = Vec::new();
	for distro in String::from_utf16_lossy(&units).lines().map(|line| line.trim().trim_matches('\0')).filter(|line| !line.is_empty() && !line.starts_with("docker-desktop")) {
		let Some(home) = wsl_command(&["-d", distro, "--", "sh", "-c", "printf %s \"$HOME\""]).map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned()) else {
			continue;
		};
		let config = format!("{home}/.claude");
		if Path::new(&halo_core::install::wsl_config_dir(distro, &config)).is_dir() {
			installs.push(locale::WslInstall { distro: distro.to_owned(), config });
		}
	}
	installs
}

pub(crate) fn settings_changes(install: bool, exe: &Path, target: &Target) -> Vec<(Change, Option<String>)> {
	let files: Vec<(PathBuf, Launcher)> = match &target.settings {
		Some(file) => vec![(file.clone(), Launcher::windows(exe))],
		None => config_dirs()
			.into_iter()
			.map(|directory| (directory.join("settings.json"), Launcher::windows(exe)))
			.chain(target.wsl.iter().map(|install| (PathBuf::from(halo_core::install::wsl_config_dir(&install.distro, &install.config)).join("settings.json"), Launcher::wsl(exe, &install.distro, &install.config))))
			.collect(),
	};
	files
		.into_iter()
		.map(|(path, launcher)| {
			let text = fs::read_to_string(&path).unwrap_or_default();
			let plan = if install { plan_install(&path, &text, &launcher, target.answers) } else { plan_uninstall(&path, &text) };
			match plan {
				Ok(change) => (change, None),
				Err(error) => (Change { path: path.clone(), before: text.clone(), after: text }, Some(format!("{error:?}"))),
			}
		})
		.collect()
}

pub fn install(install: bool, dry_run: bool, exe: Option<PathBuf>, target: &Target) -> i32 {
	let exe = exe.unwrap_or_else(platform::program);
	if install && !exe.is_file() {
		locale::warn("cli.missingExe", &[("path", &exe.display())]);
		return 1;
	}
	let stamp = platform::local_stamp();
	let mut status = 0;
	for (change, error) in settings_changes(install, &exe, target) {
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
	let watchers: Vec<notify::RecommendedWatcher> = config_dirs()
		.into_iter()
		.filter_map(|directory| {
			let target = directory.clone();
			let registry = sender.clone();
			let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
				if event.is_ok() {
					let _ = registry.send(Input::RegistryChanged(target.clone()));
				}
			})
			.ok()?;
			notify::Watcher::watch(&mut watcher, &directory.join("sessions"), notify::RecursiveMode::NonRecursive).ok()?;
			Some(watcher)
		})
		.collect();
	let agents_sender = sender.clone();
	let mut agents_watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
		if event.is_ok_and(|event| event.paths.iter().any(|path| path.components().any(|part| part.as_os_str() == "subagents"))) {
			let _ = agents_sender.send(Input::AgentsChanged);
		}
	})
	.ok();
	if let Some(watcher) = agents_watcher.as_mut() {
		for directory in config_dirs() {
			let _ = notify::Watcher::watch(watcher, &directory.join("projects"), notify::RecursiveMode::Recursive);
		}
	}
	let mut engine = Engine::new(token, config_dirs(), sender, answers);
	let now = now_ms();
	engine.ingest(Input::SetHold(crate::locale::settings().hold_ms()), now);
	engine.start(now);
	for spooled in wire::spool_drain(&data) {
		engine.ingest(Input::Envelope(spooled, None), now);
	}
	engine.tick(now);
	on_change(&engine, now);
	let mut last_agents_scan = 0i64;
	let mut agents_pending = false;
	loop {
		let now = now_ms();
		if agents_pending && now - last_agents_scan >= AGENTS_SCAN_MS {
			last_agents_scan = now;
			agents_pending = false;
			if engine.ingest(Input::AgentsChanged, now) {
				on_change(&engine, now);
			}
		}
		if data.join("spool.jsonl").exists() || data.join("spool.1.jsonl").exists() {
			for spooled in wire::spool_drain(&data) {
				engine.ingest(Input::Envelope(spooled, None), now);
			}
		}
		let deadline = if agents_pending { Some(engine.deadline().map_or(last_agents_scan + AGENTS_SCAN_MS, |deadline| deadline.min(last_agents_scan + AGENTS_SCAN_MS))) } else { engine.deadline() };
		let input = match deadline {
			Some(deadline) => receiver.recv_timeout(Duration::from_millis((deadline - now).clamp(0, 3_600_000) as u64 + 1)),
			None => receiver.recv().map_err(|_| RecvTimeoutError::Disconnected),
		};
		let now = now_ms();
		let _ = (&watchers, &agents_watcher);
		let changed = match input {
			Ok(Input::AgentsChanged) => {
				if now - last_agents_scan < AGENTS_SCAN_MS {
					agents_pending = true;
					false
				} else {
					last_agents_scan = now;
					agents_pending = false;
					engine.ingest(Input::AgentsChanged, now)
				}
			}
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

pub fn describe_permissions(manifest: &halo_core::plugin::Manifest) -> Vec<String> {
	let permissions = &manifest.permissions;
	let mut lines = Vec::new();
	if permissions.network.full() {
		lines.push(locale::t("extensions.permission.internet", &[]));
	} else if !permissions.network.is_empty() {
		lines.push(locale::t("extensions.permission.network", &[("hosts", &permissions.network.hosts().join(", "))]));
	}
	if !permissions.read.is_empty() {
		lines.push(locale::t("extensions.permission.read", &[("paths", &permissions.read.join(", "))]));
	}
	if !permissions.exec.is_empty() {
		lines.push(locale::t("extensions.permission.exec", &[("commands", &permissions.exec.join(", "))]));
	}
	if manifest.reads_sessions() {
		lines.push(locale::t("extensions.permission.sessions", &[]));
	}
	if !manifest.contributes.commands.is_empty() {
		let commands: Vec<String> = manifest
			.contributes
			.commands
			.iter()
			.map(|command| {
				let key = match command.risk {
					halo_core::plugin::Risk::Read => "extensions.risk.read",
					halo_core::plugin::Risk::Medium => "extensions.risk.medium",
					halo_core::plugin::Risk::High => "extensions.risk.high",
				};
				locale::t(key, &[("name", &command.id)])
			})
			.collect();
		lines.push(locale::t("extensions.permission.commands", &[("commands", &commands.join(", "))]));
	}
	if !manifest.contributes.sources.is_empty() {
		let sources: Vec<String> = manifest.contributes.sources.iter().map(|source| format!("{} ({})", source.id, source.keyword)).collect();
		lines.push(locale::t("extensions.permission.sources", &[("sources", &sources.join(", "))]));
	}
	if !manifest.contributes.views.is_empty() {
		let views: Vec<&str> = manifest.contributes.views.iter().map(|view| view.id.as_str()).collect();
		lines.push(locale::t("extensions.permission.views", &[("views", &views.join(", "))]));
	}
	if !manifest.contributes.tools.is_empty() {
		let tools: Vec<String> = manifest.contributes.tools.iter().map(|tool| locale::t(if tool.risk == halo_core::plugin::Risk::Read { "extensions.risk.read" } else { "extensions.risk.medium" }, &[("name", &tool.name)])).collect();
		lines.push(locale::t("extensions.permission.tools", &[("tools", &tools.join(", "))]));
	}
	lines.push(locale::t("extensions.permission.memory", &[("mb", &manifest.memory_mb())]));
	let urgency = match manifest.max_urgency {
		halo_core::model::Urgency::Blocking => "extensions.urgency.blocking",
		halo_core::model::Urgency::Problem => "extensions.urgency.problem",
		halo_core::model::Urgency::Question => "extensions.urgency.question",
		halo_core::model::Urgency::Working => "extensions.urgency.working",
		halo_core::model::Urgency::Done | halo_core::model::Urgency::Idle => "extensions.urgency.quiet",
	};
	lines.push(locale::t(urgency, &[]));
	lines
}

fn confirm(assume_yes: bool) -> bool {
	if assume_yes {
		return true;
	}
	print!("{} ", locale::t("extensions.prompt", &[]));
	let _ = io::stdout().flush();
	let mut answer = String::new();
	let _ = io::stdin().read_line(&mut answer);
	matches!(answer.trim().to_lowercase().as_str(), "y" | "yes" | "o" | "oui")
}

fn install_plugin(source: &str, expected: Option<&str>, assume_yes: bool) -> i32 {
	let prepared = match plugins::prepare(source, expected) {
		Ok(prepared) => prepared,
		Err(error) => {
			locale::warn("extensions.invalid", &[("error", &error)]);
			return 1;
		}
	};
	let manifest = &prepared.manifest;
	if prepared.signer.is_none() && !locale::settings().plugin_developer {
		locale::warn("extensions.developerOnly", &[]);
		return 1;
	}
	let previous = plugins::Registry::load().get(&manifest.id).cloned();
	if plugins::consent_needed(manifest, previous.as_ref()) {
		locale::say("extensions.confirm", &[("name", &manifest.name), ("version", &manifest.version), ("id", &manifest.id)]);
		for line in describe_permissions(manifest) {
			println!("  - {line}");
		}
		match &prepared.signer {
			Some(signer) => locale::say("extensions.signed", &[("key", &signer.key.fingerprint())]),
			None => locale::say("extensions.unsigned", &[]),
		}
		if !confirm(assume_yes) {
			locale::say("extensions.cancelled", &[]);
			return 1;
		}
	}
	match plugins::commit(&prepared, source, None) {
		Ok(()) => {
			locale::say("extensions.installed", &[("name", &manifest.name), ("version", &manifest.version)]);
			0
		}
		Err(error) => {
			locale::warn("extensions.invalid", &[("error", &error)]);
			1
		}
	}
}

pub fn ping() -> i32 {
	let (sender, receiver) = mpsc::channel();
	let message = envelope(EnvelopeKind::Control, serde_json::json!({ "ping": true }), true);
	thread::spawn(move || {
		let mut result = wire::deliver(&wire::pipe_name(), &message);
		for _ in 0..CONNECT_RETRIES {
			if result.is_ok() {
				break;
			}
			thread::sleep(Duration::from_millis(40));
			result = wire::deliver(&wire::pipe_name(), &message);
		}
		let _ = sender.send(result);
	});
	match receiver.recv_timeout(DELIVERY_TIMEOUT) {
		Ok(Ok(Some(_))) => 0,
		_ => 1,
	}
}

pub fn toggle_pin() -> i32 {
	match wire::deliver(&wire::pipe_name(), &envelope(EnvelopeKind::Control, serde_json::json!({ "pin": "toggle" }), false)) {
		Ok(_) => 0,
		Err(_) => 1,
	}
}

pub fn toggle_bar() -> i32 {
	match wire::deliver(&wire::pipe_name(), &envelope(EnvelopeKind::Control, serde_json::json!({ "bar": "toggle" }), false)) {
		Ok(_) => 0,
		Err(_) => 1,
	}
}

pub fn open_bar() {
	let _ = wire::deliver(&wire::pipe_name(), &envelope(EnvelopeKind::Control, serde_json::json!({ "bar": "open" }), false));
}

fn notify_plugins_changed() {
	let _ = wire::deliver(&wire::pipe_name(), &envelope(EnvelopeKind::Control, serde_json::json!({ "reload": "plugins" }), false));
}

pub fn plugin(arguments: &[String]) -> i32 {
	let code = plugin_command(arguments);
	if code == 0 && arguments.first().is_some_and(|command| command != "list") {
		notify_plugins_changed();
	}
	code
}

fn plugin_command(arguments: &[String]) -> i32 {
	let flag = |name: &str| arguments.iter().any(|argument| argument == name);
	let value = |name: &str| arguments.iter().position(|argument| argument == name).and_then(|index| arguments.get(index + 1)).cloned();
	let target = arguments.get(1).filter(|argument| !argument.starts_with("--")).cloned();
	match (arguments.first().map(String::as_str), target) {
		(Some("install"), Some(source)) => install_plugin(&source, value("--sha256").as_deref(), flag("--yes")),
		(Some("update"), Some(id)) => match plugins::Registry::load().get(&id).cloned() {
			Some(record) => install_plugin(&record.source, value("--sha256").as_deref(), flag("--yes")),
			None => {
				locale::warn("extensions.notFound", &[("id", &id)]);
				1
			}
		},
		(Some(command @ ("enable" | "disable")), Some(id)) => match plugins::set_enabled(&id, command == "enable") {
			Ok(true) => {
				locale::say(if command == "enable" { "extensions.enabled" } else { "extensions.disabled" }, &[("id", &id)]);
				0
			}
			_ => {
				locale::warn("extensions.notFound", &[("id", &id)]);
				1
			}
		},
		(Some("remove"), Some(id)) => match plugins::remove(&id) {
			Ok(true) => {
				locale::say("extensions.removed", &[("id", &id)]);
				0
			}
			_ => {
				locale::warn("extensions.notFound", &[("id", &id)]);
				1
			}
		},
		(Some("keygen"), Some(path)) => {
			let target = PathBuf::from(&path);
			if target.exists() {
				locale::warn("extensions.keyExists", &[("path", &target.display())]);
				return 1;
			}
			let secret = halo_core::signing::SecretKey::generate();
			let public = target.with_extension("pub");
			match fs::write(&target, secret.to_file()).and_then(|_| fs::write(&public, secret.public().to_file())) {
				Ok(()) => {
					locale::say("extensions.keyCreated", &[("path", &target.display()), ("public", &public.display()), ("key", &secret.public().fingerprint())]);
					0
				}
				Err(error) => {
					locale::warn("cli.writeFailed", &[("path", &target.display()), ("error", &error)]);
					1
				}
			}
		}
		(Some("pack"), Some(folder)) => {
			let Some(secret) = value("--key").and_then(|path| fs::read_to_string(path).ok()).and_then(|text| halo_core::signing::SecretKey::parse(&text)) else {
				locale::warn("extensions.keyMissing", &[]);
				return 1;
			};
			let rotation = value("--rotation").and_then(|path| fs::read_to_string(path).ok());
			let output = PathBuf::from(value("--out").unwrap_or_else(|| ".".to_owned()));
			match crate::package::pack(Path::new(&folder), &secret, rotation.as_deref(), &output) {
				Ok(archive) => {
					let bytes = fs::read(&archive).unwrap_or_default();
					locale::say("extensions.packed", &[("path", &archive.display()), ("sha256", &crate::package::sha256_bytes(&bytes)), ("size", &bytes.len())]);
					0
				}
				Err(error) => {
					locale::warn("extensions.invalid", &[("error", &error)]);
					1
				}
			}
		}
		(Some("rotate"), Some(previous)) => {
			let secret = fs::read_to_string(&previous).ok().and_then(|text| halo_core::signing::SecretKey::parse(&text));
			let next = value("--to").and_then(|path| fs::read_to_string(path).ok()).and_then(|text| halo_core::signing::PublicKey::parse(&text));
			match (secret, next) {
				(Some(secret), Some(next)) => {
					print!("{}", crate::package::rotate(&secret, &next));
					0
				}
				_ => {
					locale::warn("extensions.keyMissing", &[]);
					1
				}
			}
		}
		(Some("validate"), Some(source)) => match plugins::prepare(&source, None) {
			Ok(prepared) => {
				locale::say("extensions.valid", &[("name", &prepared.manifest.name), ("version", &prepared.manifest.version)]);
				for line in describe_permissions(&prepared.manifest) {
					println!("  - {line}");
				}
				match &prepared.signer {
					Some(signer) => locale::say("extensions.signed", &[("key", &signer.key.fingerprint())]),
					None => locale::say("extensions.unsigned", &[]),
				}
				0
			}
			Err(error) => {
				locale::warn("extensions.invalid", &[("error", &error)]);
				1
			}
		},
		(Some("check"), _) => {
			for (name, error) in crate::registry::refresh(true) {
				locale::warn("extensions.registryFailed", &[("name", &name), ("error", &error)]);
			}
			for outcome in plugins::check_updates(&|_| {}) {
				match outcome {
					plugins::Checked::Updated(id, version) => locale::say("extensions.updated", &[("id", &id), ("version", &version)]),
					plugins::Checked::Waiting(id, version) => locale::say("extensions.waiting", &[("id", &id), ("version", &version)]),
					plugins::Checked::Failed(id, error) => locale::warn("extensions.updateFailed", &[("id", &id), ("error", &error)]),
				}
			}
			0
		}
		(Some("list"), _) => {
			let registry = plugins::Registry::load();
			if registry.plugins.is_empty() {
				locale::say("extensions.none", &[]);
			}
			for record in &registry.plugins {
				let state = locale::t(
					if record.crashed {
						"extensions.state.crashed"
					} else if record.enabled {
						"extensions.state.enabled"
					} else {
						"extensions.state.disabled"
					},
					&[],
				);
				println!("{} {} · {state}", record.id, record.version);
			}
			0
		}
		_ => {
			locale::warn("cli.usage", &[]);
			2
		}
	}
}

pub const STARTUP_NAME: &str = "Claude Halo";

fn startup_value(exe: &Path) -> String {
	format!("\"{}\"", exe.display())
}

pub fn setup(dry_run: bool, startup: bool) -> i32 {
	let target = installed_exe();
	let current = std::env::current_exe().unwrap_or_else(|_| target.clone());
	if current != target {
		locale::say("setup.copy", &[("from", &current.display()), ("to", &target.display())]);
		if !dry_run {
			if let Err(error) = fs::create_dir_all(install_dir()).and_then(|_| fs::copy(&current, &target)) {
				locale::warn("cli.writeFailed", &[("path", &target.display()), ("error", &error)]);
				return 1;
			}
		}
	}
	if startup {
		let value = startup_value(&target);
		locale::say("setup.startup", &[("command", &value)]);
		if !dry_run && !platform::set_startup(STARTUP_NAME, Some(&value)) {
			locale::warn("cli.writeFailed", &[("path", &r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run"), ("error", &"registry")]);
			return 1;
		}
	}
	let wsl = wsl_installs();
	for found in &wsl {
		locale::say("setup.wsl", &[("distro", &found.distro), ("config", &found.config)]);
	}
	if !dry_run {
		let mut settings = locale::settings();
		settings.wsl = wsl.clone();
		let _ = locale::save(&settings);
	}
	let status = install(true, dry_run, Some(target.clone()), &Target { settings: None, answers: locale::settings().answers, wsl });
	if dry_run {
		locale::say("setup.dryRun", &[]);
	} else {
		locale::say("setup.done", &[("command", &startup_value(&target))]);
	}
	status
}

pub fn restore() -> i32 {
	if locale::first_launch() {
		return 0;
	}
	let settings = locale::settings();
	let exe = platform::program();
	let target = Target { settings: None, answers: settings.answers, wsl: settings.wsl.clone() };
	let stamp = platform::local_stamp();
	let mut status = 0;
	for (change, error) in settings_changes(true, &exe, &target) {
		if error.is_none() && !change.is_empty() && change.apply(&stamp).is_err() {
			status = 1;
		}
	}
	if settings.startup && !platform::set_startup(STARTUP_NAME, Some(&startup_value(&exe))) {
		status = 1;
	}
	status
}

pub fn teardown(dry_run: bool, keep_data: bool) -> i32 {
	let mut status = install(false, dry_run, None, &Target { settings: None, answers: false, wsl: locale::settings().wsl });
	if platform::startup_command(STARTUP_NAME).is_some() {
		locale::say("setup.startupRemoved", &[]);
		if !dry_run {
			platform::set_startup(STARTUP_NAME, None);
		}
	}
	for record in plugins::Registry::load().plugins {
		locale::say("extensions.removed", &[("id", &record.id)]);
		if !dry_run && plugins::remove(&record.id).is_err() {
			status = 1;
		}
	}
	let mut folders = Vec::new();
	let mut running_installed = false;
	if cfg!(windows) {
		let local = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| wire::home_dir());
		let roaming = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| wire::home_dir());
		folders.push(local.join("dev.claudehalo"));
		if !keep_data {
			folders.push(wire::data_dir());
			folders.push(roaming.join("ClaudeHalo"));
		}
		let current = std::env::current_exe().ok();
		running_installed = current.as_deref().is_some_and(|path| path.starts_with(install_dir()));
		if !running_installed {
			folders.push(install_dir());
		}
	} else if !keep_data && cfg!(target_os = "macos") {
		let library = wire::home_dir().join("Library");
		folders.extend([wire::data_dir(), library.join("WebKit").join("dev.claudehalo"), library.join("Caches").join("dev.claudehalo")]);
	} else if !keep_data {
		let home = wire::home_dir();
		folders.extend([wire::data_dir(), home.join(".local").join("share").join("dev.claudehalo"), home.join(".cache").join("dev.claudehalo")]);
	}
	for folder in folders.into_iter().filter(|folder| folder.exists()) {
		locale::say("setup.delete", &[("path", &folder.display())]);
		if !dry_run && fs::remove_dir_all(&folder).is_err() {
			status = 1;
		}
	}
	if running_installed {
		locale::say("setup.deleteLater", &[("path", &install_dir().display())]);
	}
	if dry_run {
		locale::say("setup.dryRun", &[]);
	}
	status
}

#[cfg(test)]
mod interactive_tests {
	use serde_json::json;

	use super::Target;

	#[test]
	fn install_points_the_hooks_at_the_running_program() {
		let directory = tempfile::tempdir().unwrap();
		let settings = directory.path().join("settings.json");
		std::fs::write(&settings, "{}").unwrap();
		let target = Target { settings: Some(settings.clone()), answers: false, wsl: Vec::new() };
		assert_eq!(super::install(true, false, None, &target), 0);
		let program = std::env::current_exe().unwrap().display().to_string().replace('\\', "/");
		assert!(std::fs::read_to_string(&settings).unwrap().contains(&program));
	}

	#[test]
	fn install_never_writes_a_program_that_does_not_exist() {
		let directory = tempfile::tempdir().unwrap();
		let settings = directory.path().join("settings.json");
		std::fs::write(&settings, "{}").unwrap();
		let target = Target { settings: Some(settings.clone()), answers: false, wsl: Vec::new() };
		assert_eq!(super::install(true, false, Some(directory.path().join("missing").join("claude-halo.exe")), &target), 1);
		assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{}");
	}

	#[test]
	fn hooks_of_claude_processes_launched_by_halo_are_ignored() {
		assert!(super::launched_by_halo(Some("1".into())));
		assert!(!super::launched_by_halo(Some("0".into())));
		assert!(!super::launched_by_halo(None));
	}

	#[test]
	fn only_a_registered_interactive_top_level_session_waits() {
		let directory = tempfile::tempdir().unwrap();
		std::fs::create_dir_all(directory.path().join("sessions")).unwrap();
		std::fs::write(directory.path().join("sessions").join("8404.json"), r#"{"pid":8404,"sessionId":"ae8c78ea-fa26-453e-8c0c-e0caa139c73a","cwd":"C:/x","startedAt":1796676913027,"procStart":"134411505115952941","version":"2.1.337","peerProtocol":1,"peerFeatures":["notify_idle"],"kind":"interactive","entrypoint":"cli","status":"idle"}"#).unwrap();
		std::env::set_var("CLAUDE_CONFIG_DIR", directory.path());
		std::env::remove_var("ATHENA_AGENT");
		assert_eq!(super::skip_reason(&json!({ "session_id": "ae8c78ea-fa26-453e-8c0c-e0caa139c73a" })), None);
		assert_eq!(super::skip_reason(&json!({ "session_id": "ae8c78ea-fa26-453e-8c0c-e0caa139c73a", "agent_id": "a1" })), Some("agent"));
		assert_eq!(super::skip_reason(&json!({ "session_id": "unknown" })), Some("notInteractive"));
	}
}