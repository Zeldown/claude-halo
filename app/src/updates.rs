use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use halo_core::time::now_ms;
use halo_core::update::{self, Channel, Health, Start};
use halo_core::wire;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, Url};
use tauri_plugin_updater::UpdaterExt;

use crate::locale;

const FIRST_CHECK: Duration = Duration::from_secs(60);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3_600);
const PROVEN_AFTER: Duration = Duration::from_secs(30);
const BINARIES: [&str; 2] = ["claude-halo.exe", "claude-halo-voice.exe"];
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const CHANGELOG_EN: &str = include_str!("../../CHANGELOG.md");
const CHANGELOG_FR: &str = include_str!("../../CHANGELOG.fr.md");
const RELEASES: &str = "https://github.com/Zeldown/claude-halo/releases/tag/v";

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
	state: &'static str,
	version: Option<String>,
	checked_at: i64,
	restored: Option<update::Restored>,
	current: String,
	managed: bool,
	news: Option<News>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct News {
	version: String,
	en: Vec<String>,
	fr: Vec<String>,
}

#[derive(Default)]
pub struct Updates {
	status: Mutex<Status>,
	busy: AtomicBool,
}

struct Busy<'a>(&'a AtomicBool);

impl Drop for Busy<'_> {
	fn drop(&mut self) {
		self.0.store(false, Ordering::SeqCst);
	}
}

#[derive(Serialize, Deserialize)]
struct Pending {
	version: String,
}

fn updates_dir() -> PathBuf {
	wire::data_dir().join("updates")
}

fn rollback_dir() -> PathBuf {
	wire::data_dir().join("rollback")
}

fn health_path() -> PathBuf {
	wire::data_dir().join("health.json")
}

fn pending_installer() -> PathBuf {
	updates_dir().join("pending-setup.exe")
}

fn read_health() -> Health {
	fs::read_to_string(health_path()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn write_health(health: &Health) {
	if let Some(parent) = health_path().parent() {
		let _ = fs::create_dir_all(parent);
	}
	let _ = fs::write(health_path(), serde_json::to_string_pretty(health).unwrap_or_default());
}

fn install_dir() -> Option<PathBuf> {
	std::env::current_exe().ok()?.parent().map(Path::to_path_buf)
}

pub fn managed() -> bool {
	!cfg!(debug_assertions) && install_dir().is_some_and(|directory| directory.join("uninstall.exe").is_file())
}

fn pending() -> Option<String> {
	let pending: Pending = serde_json::from_str(&fs::read_to_string(updates_dir().join("pending.json")).ok()?).ok()?;
	(pending_installer().is_file() && update::is_newer(&pending.version, CURRENT)).then_some(pending.version)
}

fn clear_pending() {
	let _ = fs::remove_dir_all(updates_dir());
}

fn back_up_current() {
	let health = read_health();
	if health.healthy.as_deref() != Some(CURRENT) {
		return;
	}
	let Some(directory) = install_dir() else {
		return;
	};
	let target = rollback_dir().join(CURRENT);
	if target.join(BINARIES[0]).is_file() {
		return;
	}
	let _ = fs::remove_dir_all(rollback_dir());
	if fs::create_dir_all(&target).is_err() {
		return;
	}
	for name in BINARIES {
		if directory.join(name).is_file() && fs::copy(directory.join(name), target.join(name)).is_err() {
			let _ = fs::remove_dir_all(&target);
			return;
		}
	}
}

fn run_installer(silent: bool) -> bool {
	back_up_current();
	let mode = if silent { "/S" } else { "/P" };
	let started = Command::new(pending_installer()).args([mode, "/UPDATE", "/R"]).spawn().is_ok();
	if started {
		let _ = fs::remove_file(updates_dir().join("pending.json"));
	}
	started
}

fn restore(version: &str) -> bool {
	let (Some(directory), source) = (install_dir(), rollback_dir().join(version)) else {
		return false;
	};
	for name in BINARIES {
		let saved = source.join(name);
		if !saved.is_file() {
			continue;
		}
		let installed = directory.join(name);
		let aside = directory.join(format!("{name}.old"));
		let _ = fs::remove_file(&aside);
		if installed.is_file() && fs::rename(&installed, &aside).is_err() {
			return false;
		}
		if fs::copy(&saved, &installed).is_err() {
			let _ = fs::rename(&aside, &installed);
			return false;
		}
	}
	Command::new(directory.join(BINARIES[0])).env("CLAUDE_HALO_RESTARTED", "1").spawn().is_ok()
}

pub fn before_start() -> bool {
	if !managed() {
		return true;
	}
	if let Some(directory) = install_dir() {
		for name in BINARIES {
			let _ = fs::remove_file(directory.join(format!("{name}.old")));
		}
	}
	if pending().is_some() && run_installer(true) {
		return false;
	}
	clear_pending();
	let backup_of = |version: &str| rollback_dir().join(version).join(BINARIES[0]).is_file();
	match update::start(&read_health(), CURRENT, backup_of) {
		Start::Run(health) => {
			write_health(&health);
			true
		}
		Start::RollBack { to, health } => {
			write_health(&health);
			!restore(&to)
		}
	}
}

pub fn mark_running() {
	if !managed() {
		return;
	}
	std::thread::spawn(|| {
		std::thread::sleep(PROVEN_AFTER);
		write_health(&update::proven(&read_health(), CURRENT));
	});
}

fn publish(app: &AppHandle, state: &'static str, version: Option<String>) {
	let updates = app.state::<Arc<Updates>>();
	let status = {
		let Ok(mut status) = updates.status.lock() else {
			return;
		};
		status.state = state;
		status.version = version;
		if !matches!(state, "checking" | "downloading") {
			status.checked_at = now_ms();
		}
		status.clone()
	};
	let _ = app.emit("halo://update", status);
}

async fn check(app: AppHandle, download: bool) {
	let updates = app.state::<Arc<Updates>>().inner().clone();
	if updates.busy.swap(true, Ordering::SeqCst) {
		return;
	}
	let _busy = Busy(&updates.busy);
	if let Some(version) = pending() {
		publish(&app, "ready", Some(version));
		return;
	}
	publish(&app, "checking", None);
	let settings = locale::settings();
	let channel = Channel::parse(&settings.update_channel);
	let Some(endpoint) = Url::parse(&channel.endpoint()).ok() else {
		return;
	};
	let found = match app.updater_builder().endpoints(vec![endpoint]).and_then(|builder| builder.build()) {
		Ok(updater) => updater.check().await,
		Err(error) => Err(error),
	};
	let update = match found {
		Ok(Some(update)) if update::accepts(&update.version, CURRENT, &read_health()) => update,
		Ok(_) => return publish(&app, "upToDate", None),
		Err(_) => return publish(&app, "error", None),
	};
	let version = update.version.clone();
	if !download && settings.update_mode == "manual" {
		return publish(&app, "available", Some(version));
	}
	publish(&app, "downloading", Some(version.clone()));
	let saved = match update.download(|_, _| {}, || {}).await {
		Ok(bytes) => fs::create_dir_all(updates_dir())
			.and_then(|_| fs::write(pending_installer(), bytes))
			.and_then(|_| fs::write(updates_dir().join("pending.json"), serde_json::to_string(&Pending { version: version.clone() }).unwrap_or_default())),
		Err(_) => return publish(&app, "error", Some(version)),
	};
	match saved {
		Ok(()) => publish(&app, "ready", Some(version)),
		Err(_) => {
			clear_pending();
			publish(&app, "error", Some(version));
		}
	}
}

fn news() -> Option<News> {
	let (health, show) = update::news(&read_health(), CURRENT);
	write_health(&health);
	let news = News { version: CURRENT.to_owned(), en: update::notes(CHANGELOG_EN, CURRENT), fr: update::notes(CHANGELOG_FR, CURRENT) };
	(show && !news.en.is_empty()).then_some(news)
}

pub fn setup(app: &tauri::App) {
	let health = read_health();
	let status = Status {
		state: "idle",
		current: CURRENT.to_owned(),
		managed: managed(),
		restored: health.restored.clone().filter(|restored| restored.to == CURRENT),
		news: if managed() { news() } else { None },
		..Status::default()
	};
	app.manage(Arc::new(Updates { status: Mutex::new(status), busy: AtomicBool::new(false) }));
	if !managed() {
		return;
	}
	let handle = app.handle().clone();
	let _ = std::thread::Builder::new().name("halo-updates".to_owned()).spawn(move || {
		std::thread::sleep(FIRST_CHECK);
		loop {
			tauri::async_runtime::block_on(check(handle.clone(), false));
			std::thread::sleep(CHECK_EVERY);
		}
	});
}

#[tauri::command]
pub fn update_status(updates: State<'_, Arc<Updates>>) -> Status {
	updates.status.lock().map(|status| status.clone()).unwrap_or_default()
}

#[tauri::command]
pub fn update_check(app: AppHandle) {
	if managed() {
		tauri::async_runtime::spawn(check(app, false));
	}
}

#[tauri::command]
pub async fn update_install(app: AppHandle) -> bool {
	if !managed() {
		return false;
	}
	if pending().is_none() {
		check(app.clone(), true).await;
	}
	if pending().is_some() && run_installer(false) {
		app.exit(0);
		return true;
	}
	false
}

#[tauri::command]
pub fn update_dismiss_restored() {
	let mut health = read_health();
	health.restored = None;
	write_health(&health);
}

#[tauri::command]
pub fn update_news_done(app: AppHandle, open: bool) {
	let mut health = read_health();
	health.seen = Some(CURRENT.to_owned());
	write_health(&health);
	if open {
		crate::native::open_url(&format!("{RELEASES}{CURRENT}"));
	}
	let updates = app.state::<Arc<Updates>>();
	let status = {
		let Ok(mut status) = updates.status.lock() else {
			return;
		};
		status.news = None;
		status.clone()
	};
	let _ = app.emit("halo://update", status);
}