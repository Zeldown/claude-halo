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
use crate::platform::{self, Package};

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
	let name = match (platform::package(), platform::appimage()) {
		(Some(Package::Deb), _) => "pending-update.deb",
		(Some(Package::Rpm), _) => "pending-update.rpm",
		(None, Some(_)) => "pending-update.AppImage",
		_ if cfg!(target_os = "macos") => "pending-update.tar.gz",
		_ => "pending-setup.exe",
	};
	updates_dir().join(name)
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

#[cfg(windows)]
pub fn managed() -> bool {
	!cfg!(debug_assertions) && install_dir().is_some_and(|directory| directory.join("uninstall.exe").is_file())
}

#[cfg(target_os = "macos")]
pub fn managed() -> bool {
	!cfg!(debug_assertions) && bundle::path().is_some_and(|path| !path.starts_with("/Volumes"))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn managed() -> bool {
	!cfg!(debug_assertions) && (platform::appimage().is_some() || platform::package().is_some())
}

fn pending() -> Option<String> {
	let pending: Pending = serde_json::from_str(&fs::read_to_string(updates_dir().join("pending.json")).ok()?).ok()?;
	(pending_installer().is_file() && update::is_newer(&pending.version, CURRENT)).then_some(pending.version)
}

fn clear_pending() {
	let _ = fs::remove_dir_all(updates_dir());
}

fn backed_up(version: &str) -> bool {
	if cfg!(target_os = "macos") {
		rollback_dir().join(version).join(bundle::NAME).is_dir()
	} else if cfg!(target_os = "linux") {
		platform::appimage().is_some() && rollback_dir().join(version).join(linux::NAME).is_file()
	} else {
		rollback_dir().join(version).join(BINARIES[0]).is_file()
	}
}

fn back_up_current() {
	let health = read_health();
	if health.healthy.as_deref() != Some(CURRENT) || backed_up(CURRENT) {
		return;
	}
	let _ = fs::remove_dir_all(rollback_dir());
	if cfg!(target_os = "macos") {
		bundle::back_up(&rollback_dir().join(CURRENT));
		return;
	}
	if cfg!(target_os = "linux") {
		linux::back_up(&rollback_dir().join(CURRENT));
		return;
	}
	let Some(directory) = install_dir() else {
		return;
	};
	let target = rollback_dir().join(CURRENT);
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
	let started = if cfg!(target_os = "macos") {
		bundle::swap(&pending_installer(), true)
	} else if cfg!(target_os = "linux") {
		linux::swap(&pending_installer(), silent)
	} else {
		Command::new(pending_installer()).args([mode, "/UPDATE", "/R"]).spawn().is_ok()
	};
	if started {
		let _ = fs::remove_file(updates_dir().join("pending.json"));
	}
	started
}

fn restore(version: &str) -> bool {
	if cfg!(target_os = "macos") {
		return bundle::swap(&rollback_dir().join(version).join(bundle::NAME), true);
	}
	if cfg!(target_os = "linux") {
		return linux::swap(&rollback_dir().join(version).join(linux::NAME), true);
	}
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
	match update::start(&read_health(), CURRENT, backed_up) {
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
	if !download && (settings.update_mode == "manual" || platform::package().is_some()) {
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

mod bundle {
	use std::path::{Path, PathBuf};
	use std::process::Command;

	pub const NAME: &str = "Claude Halo.app";
	const SWAP: &str = r#"waited=0
while kill -0 "$1" 2>/dev/null && [ "$waited" -lt 300 ]; do sleep 0.2; waited=$((waited + 1)); done
staging="$(mktemp -d)"
if [ -d "$2" ]; then /usr/bin/ditto "$2" "$staging/$(basename "$3")"; else /usr/bin/tar -xzf "$2" -C "$staging"; fi
fresh="$(find "$staging" -maxdepth 1 -name '*.app' | head -n 1)"
if [ -n "$fresh" ]; then
	rm -rf "$3.old"
	mv "$3" "$3.old" && { mv "$fresh" "$3" || mv "$3.old" "$3"; }
	rm -rf "$3.old"
fi
rm -rf "$staging"
if [ "$4" = open ]; then open "$3"; fi"#;

	pub fn path() -> Option<PathBuf> {
		let executable = std::env::current_exe().ok()?;
		let bundle = executable.parent()?.parent()?.parent()?;
		bundle.extension().is_some_and(|extension| extension == "app").then(|| bundle.to_path_buf())
	}

	pub fn back_up(target: &Path) {
		let Some(bundle) = path() else {
			return;
		};
		if std::fs::create_dir_all(target).is_ok() && !Command::new("/usr/bin/ditto").arg(&bundle).arg(target.join(NAME)).status().is_ok_and(|status| status.success()) {
			let _ = std::fs::remove_dir_all(target);
		}
	}

	pub fn command(waiting: u32, source: &Path, bundle: &Path, relaunch: bool) -> Command {
		let mut command = Command::new("/bin/sh");
		command.arg("-c").arg(SWAP).arg("halo-update").arg(waiting.to_string()).arg(source).arg(bundle).arg(if relaunch { "open" } else { "stay" });
		command
	}

	pub fn swap(source: &Path, relaunch: bool) -> bool {
		path().is_some_and(|bundle| command(std::process::id(), source, &bundle, relaunch).spawn().is_ok())
	}

	#[cfg(all(test, target_os = "macos"))]
	mod tests {
		use std::fs;
		use std::process::Command;

		use super::command;

		#[test]
		fn an_update_archive_replaces_the_bundle_and_a_backup_restores_it() {
			let root = tempfile::tempdir().unwrap();
			let installed = root.path().join("Applications").join(super::NAME);
			let fresh = root.path().join("build").join(super::NAME);
			for (bundle, text) in [(&installed, "0.1.0"), (&fresh, "0.2.0")] {
				fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
				fs::write(bundle.join("Contents/MacOS/claude-halo"), text).unwrap();
			}
			let archive = root.path().join("update.tar.gz");
			assert!(Command::new("/usr/bin/tar").arg("-czf").arg(&archive).arg("-C").arg(root.path().join("build")).arg(super::NAME).status().unwrap().success());
			let backup = root.path().join("rollback").join(super::NAME);
			assert!(Command::new("/usr/bin/ditto").arg(&installed).arg(&backup).status().unwrap().success());
			let mut finished = Command::new("true").spawn().unwrap();
			let gone = finished.id();
			finished.wait().unwrap();
			assert!(command(gone, &archive, &installed, false).status().unwrap().success());
			assert_eq!(fs::read_to_string(installed.join("Contents/MacOS/claude-halo")).unwrap(), "0.2.0");
			assert!(!root.path().join("Applications").join("Claude Halo.app.old").exists());
			assert!(command(gone, &backup, &installed, false).status().unwrap().success());
			assert_eq!(fs::read_to_string(installed.join("Contents/MacOS/claude-halo")).unwrap(), "0.1.0");
		}
	}
}

mod linux {
	use std::path::Path;
	use std::process::Command;

	use crate::platform::{self, Package};

	pub const NAME: &str = "Claude Halo.AppImage";
	const SWAP: &str = r#"waited=0
while kill -0 "$1" 2>/dev/null && [ "$waited" -lt 300 ]; do sleep 0.2; waited=$((waited + 1)); done
case "$3" in
	deb) pkexec /usr/bin/dpkg -i "$2" ;;
	rpm) pkexec /usr/bin/rpm -U --force "$2" ;;
	*) cp "$2" "$4.new" && chmod 755 "$4.new" && mv -f "$4.new" "$4" ;;
esac
if [ "$5" = open ]; then CLAUDE_HALO_RESTARTED=1 nohup "$4" >/dev/null 2>&1 & fi"#;

	pub fn back_up(target: &Path) {
		let Some(image) = platform::appimage() else {
			return;
		};
		if std::fs::create_dir_all(target).is_ok() && std::fs::copy(&image, target.join(NAME)).is_err() {
			let _ = std::fs::remove_dir_all(target);
		}
	}

	pub fn command(waiting: u32, source: &Path, kind: &str, program: &Path, relaunch: bool) -> Command {
		let mut command = Command::new("/bin/sh");
		command.arg("-c").arg(SWAP).arg("halo-update").arg(waiting.to_string()).arg(source).arg(kind).arg(program).arg(if relaunch { "open" } else { "stay" });
		command
	}

	pub fn swap(source: &Path, unattended: bool) -> bool {
		let (kind, program) = match (platform::package(), platform::appimage()) {
			(Some(_), _) if unattended => return false,
			(Some(Package::Deb), _) => ("deb", platform::program()),
			(Some(Package::Rpm), _) => ("rpm", platform::program()),
			(None, Some(image)) => ("appimage", image),
			(None, None) => return false,
		};
		command(std::process::id(), source, kind, &program, true).spawn().is_ok()
	}

	#[cfg(all(test, target_os = "linux"))]
	mod tests {
		use std::fs;
		use std::os::unix::fs::PermissionsExt;
		use std::process::Command;

		use super::command;

		#[test]
		fn a_downloaded_appimage_replaces_the_installed_one() {
			let root = tempfile::tempdir().unwrap();
			let installed = root.path().join("Claude Halo.AppImage");
			let fresh = root.path().join("pending-update.AppImage");
			fs::write(&installed, "0.1.0").unwrap();
			fs::write(&fresh, "0.2.0").unwrap();
			let mut finished = Command::new("true").spawn().unwrap();
			let gone = finished.id();
			finished.wait().unwrap();
			assert!(command(gone, &fresh, "appimage", &installed, false).status().unwrap().success());
			assert_eq!(fs::read_to_string(&installed).unwrap(), "0.2.0");
			assert_eq!(fs::metadata(&installed).unwrap().permissions().mode() & 0o777, 0o755);
			assert!(!root.path().join("Claude Halo.AppImage.new").exists());
		}
	}
}