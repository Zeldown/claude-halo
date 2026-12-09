use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use halo_core::history::{History, HistoryEntry};
use halo_core::time::now_ms;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::gui::{self, Shared};
use crate::locale;
use crate::native;
use crate::platform::Hidden;

pub const LABEL: &str = "launcher";
const WIDTH: f64 = 720.0;
const HEIGHT: f64 = 481.0;
const MARGIN: f64 = 24.0;
const MINIMUM_VERSION: (u32, u32, u32) = (2, 1, 223);
const CLAUDE_REFRESH: Duration = Duration::from_secs(300);
#[cfg(not(windows))]
const FALLBACK_SHORTCUT: &str = "Ctrl+Shift+Space";
#[cfg(windows)]
const FALLBACK_SHORTCUT: &str = "Alt+Shift+Space";
const INSTALL_DOCS: &str = "https://code.claude.com/docs/en/setup";

#[derive(Default)]
pub struct Launcher {
	previous: AtomicUsize,
	open: AtomicBool,
	shortcut: Mutex<String>,
	history: Mutex<History>,
	claude: Mutex<Option<(Instant, ClaudeInfo)>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeInfo {
	state: &'static str,
	version: Option<String>,
	path: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherSession {
	id: String,
	title: String,
	project: Option<String>,
	cwd: Option<String>,
	urgency: String,
	since: i64,
	active_agents: usize,
	waiting: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherData {
	sessions: Vec<LauncherSession>,
	history: Vec<HistoryEntry>,
	projects: Vec<String>,
	claude: ClaudeInfo,
	terminals: Vec<crate::terminals::TerminalInfo>,
	terminal: String,
	models: Vec<crate::ask::ModelInfo>,
	limit: Option<f64>,
	limit_resets: Option<i64>,
	shortcut: String,
	remote_confirmed: bool,
	sounds: bool,
	voice_correction: String,
	now: i64,
}

pub fn setup(app: &tauri::App) {
	app.manage(Arc::new(Launcher::default()));
	let launcher = app.state::<Arc<Launcher>>().inner().clone();
	let watcher = app.handle().clone();
	thread::spawn(move || {
		let mut last: Option<&'static str> = None;
		loop {
			let info = launcher.refresh_claude();
			if last != Some(info.state) {
				last = Some(info.state);
				let _ = watcher.emit("halo://claude", &info);
			}
			thread::sleep(CLAUDE_REFRESH);
		}
	});
}

pub fn create_window(app: &AppHandle) -> tauri::Result<()> {
	if app.get_webview_window(LABEL).is_some() {
		return Ok(());
	}
	let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("launcher.html".into()))
		.title("Claude Halo")
		.transparent(true)
		.decorations(false)
		.shadow(false)
		.resizable(false)
		.always_on_top(true)
		.skip_taskbar(true)
		.visible(false)
		.inner_size(WIDTH, HEIGHT)
		.disable_drag_drop_handler()
		.additional_browser_args(gui::BROWSER_ARGUMENTS)
		.build()?;
	let handle = app.clone();
	window.on_window_event(move |event| {
		if let WindowEvent::Focused(false) = event {
			hide(&handle, false);
		}
	});
	gui::set_webview_active(&window, false);
	Ok(())
}

pub fn register_shortcut(app: &AppHandle, island: *mut c_void) {
	let settings = locale::settings();
	native::set_dictation_hotkey(island, &settings.dictate_shortcut);
	native::set_read_hotkey(island, &settings.read_shortcut);
	let launcher = app.state::<Arc<Launcher>>();
	let wanted = settings.launcher_shortcut().to_owned();
	let effective = if native::set_launcher_hotkey(island, &wanted) {
		wanted
	} else if native::set_launcher_hotkey(island, FALLBACK_SHORTCUT) {
		FALLBACK_SHORTCUT.to_owned()
	} else {
		String::new()
	};
	if let Ok(mut shortcut) = launcher.shortcut.lock() {
		*shortcut = effective;
	};
}

pub fn set_active_shortcut(app: &AppHandle, shortcut: &str) {
	if let Some(launcher) = app.try_state::<Arc<Launcher>>() {
		if let Ok(mut current) = launcher.shortcut.lock() {
			*current = shortcut.to_owned();
		}
	}
}

pub fn forget_claude(app: &AppHandle) {
	if let Some(launcher) = app.try_state::<Arc<Launcher>>() {
		if let Ok(mut claude) = launcher.claude.lock() {
			*claude = None;
		}
	}
}

fn chosen_claude() -> Option<PathBuf> {
	let path = locale::settings().claude_path;
	(!path.is_empty()).then(|| PathBuf::from(path)).filter(|path| path.is_file())
}

pub fn active_shortcut(app: &AppHandle) -> String {
	app.try_state::<Arc<Launcher>>().and_then(|launcher| launcher.shortcut.lock().ok().map(|shortcut| shortcut.clone())).unwrap_or_default()
}

pub fn toggle(app: &AppHandle, shared: &Shared) {
	let launcher = app.state::<Arc<Launcher>>();
	if launcher.open.load(Ordering::SeqCst) {
		hide(app, true);
		return;
	}
	if shared.fullscreen.load(Ordering::SeqCst) {
		return;
	}
	let Some(window) = app.get_webview_window(LABEL) else {
		return;
	};
	let previous = native::foreground_window();
	launcher.previous.store(previous as usize, Ordering::SeqCst);
	place(app, &window, previous);
	gui::set_webview_active(&window, true);
	launcher.open.store(true, Ordering::SeqCst);
	let _ = window.show();
	let _ = window.set_focus();
	#[cfg(windows)]
	if let Ok(handle) = window.hwnd() {
		native::activate(handle.0);
	}
	let _ = window.emit("launcher://open", ());
}

pub fn open(app: &AppHandle, shared: &Shared) {
	if !app.state::<Arc<Launcher>>().open.load(Ordering::SeqCst) {
		toggle(app, shared);
	}
}

pub fn is_open(app: &AppHandle) -> bool {
	app.get_webview_window(LABEL).is_some_and(|window| window.is_visible().unwrap_or(false))
}

pub fn hide(app: &AppHandle, restore: bool) {
	let launcher = app.state::<Arc<Launcher>>();
	if !launcher.open.swap(false, Ordering::SeqCst) {
		return;
	}
	crate::voice::bar_closed(app);
	let Some(window) = app.get_webview_window(LABEL) else {
		return;
	};
	let _ = window.emit("launcher://close", ());
	let _ = window.hide();
	gui::set_webview_active(&window, false);
	let previous = launcher.previous.swap(0, Ordering::SeqCst) as *mut c_void;
	if restore {
		native::activate(previous);
	}
}

fn place(app: &AppHandle, window: &WebviewWindow, previous: *mut c_void) {
	let (x, y) = native::center_of(previous).unwrap_or((0, 0));
	let monitor = app.monitor_from_point(x as f64, y as f64).ok().flatten().or_else(|| app.primary_monitor().ok().flatten());
	let Some(monitor) = monitor else {
		return;
	};
	let scale = monitor.scale_factor();
	let area = monitor.work_area();
	let available = area.size.width as f64 / scale - 2.0 * MARGIN;
	let width = WIDTH.min(available).max(360.0);
	let height = HEIGHT.min(area.size.height as f64 / scale - 2.0 * MARGIN);
	let physical = PhysicalSize::new((width * scale).round() as u32, (height * scale).round() as u32);
	let left = area.position.x + (area.size.width as i32 - physical.width as i32) / 2;
	let top = area.position.y + (area.size.height as f64 * 0.2) as i32;
	let top = top.min(area.position.y + area.size.height as i32 - physical.height as i32);
	let _ = window.set_size(physical);
	let _ = window.set_position(PhysicalPosition::new(left, top));
}

impl Launcher {
	fn refresh_claude(&self) -> ClaudeInfo {
		let info = detect_claude();
		if let Ok(mut claude) = self.claude.lock() {
			*claude = Some((Instant::now(), info.clone()));
		}
		info
	}

	fn claude_info(&self) -> ClaudeInfo {
		if let Some((at, info)) = self.claude.lock().ok().and_then(|claude| claude.clone()) {
			if at.elapsed() < CLAUDE_REFRESH {
				return info;
			}
		}
		let info = detect_claude();
		if let Ok(mut claude) = self.claude.lock() {
			*claude = Some((Instant::now(), info.clone()));
		}
		info
	}
}

fn run(program: &Path, arguments: &[&str]) -> Option<String> {
	let output = Command::new(program).args(arguments).hidden().output().ok()?;
	output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(not(windows))]
pub fn claude_path() -> Option<PathBuf> {
	if let Some(chosen) = chosen_claude() {
		return Some(chosen);
	}
	let home = halo_core::wire::home_dir();
	let candidates = [home.join(".local").join("bin").join("claude"), home.join(".claude").join("local").join("claude"), PathBuf::from("/opt/homebrew/bin/claude"), PathBuf::from("/usr/local/bin/claude")];
	if let Some(found) = candidates.into_iter().find(|path| path.is_file()) {
		return Some(found);
	}
	let shell = std::env::var("SHELL").ok().filter(|shell| shell.starts_with('/')).unwrap_or_else(|| "/bin/zsh".to_owned());
	let found = run(Path::new(&shell), &["-lc", "command -v claude"])?;
	found.lines().map(str::trim).find(|line| line.starts_with('/')).map(PathBuf::from)
}

#[cfg(windows)]
pub fn claude_path() -> Option<PathBuf> {
	if let Some(chosen) = chosen_claude() {
		return Some(chosen);
	}
	let installed = halo_core::wire::home_dir().join(".local").join("bin").join("claude.exe");
	if installed.is_file() {
		return Some(installed);
	}
	let found = run(Path::new("where.exe"), &["claude"])?;
	found.lines().map(str::trim).find(|line| line.to_ascii_lowercase().ends_with(".exe") || line.to_ascii_lowercase().ends_with(".cmd")).map(PathBuf::from)
}

fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
	let mut parts = text.split_whitespace().next()?.split('.').map(|part| part.parse::<u32>().ok());
	Some((parts.next()??, parts.next()??, parts.next()??))
}

pub(crate) fn detect_claude() -> ClaudeInfo {
	let Some(path) = claude_path() else {
		return ClaudeInfo { state: "missing", version: None, path: None };
	};
	let version = run(&path, &["--version"]).map(|text| text.trim().to_owned());
	let display = Some(path.display().to_string());
	if version.as_deref().and_then(parse_version).is_some_and(|found| found < MINIMUM_VERSION) {
		return ClaudeInfo { state: "outdated", version, path: display };
	}
	let status = Command::new(&path).args(["auth", "status"]).hidden().output().ok().map(|output| output.status.code());
	let state = match status {
		Some(Some(1)) => "signedOut",
		_ => "ready",
	};
	ClaudeInfo { state, version, path: display }
}

#[tauri::command]
pub fn launcher_data(launcher: State<'_, Arc<Launcher>>, shared: State<'_, Arc<Shared>>, questions: State<'_, Arc<crate::ask::Questions>>) -> LauncherData {
	let now = now_ms();
	let accounts = shared.latest.lock().ok().and_then(|latest| latest.as_ref().map(|payload| payload.snapshot.accounts.clone())).unwrap_or_default();
	let tightest = accounts.iter().flat_map(|account| [account.five_hour, account.seven_day]).flatten().max_by(|left, right| left.percent.total_cmp(&right.percent));
	let sessions: Vec<LauncherSession> = shared
		.latest
		.lock()
		.ok()
		.and_then(|latest| latest.as_ref().map(|payload| payload.snapshot.sessions.clone()))
		.unwrap_or_default()
		.into_iter()
		.filter(|session| !session.ended)
		.map(|session| LauncherSession {
			title: session.title.clone().or_else(|| session.project.clone()).unwrap_or_default(),
			project: session.project.clone(),
			cwd: session.cwd.clone(),
			urgency: serde_json::to_value(session.urgency).ok().and_then(|value| value.as_str().map(str::to_owned)).unwrap_or_default(),
			since: session.since,
			active_agents: session.active_agents,
			waiting: session.blocking.is_some(),
			id: session.id,
		})
		.collect();
	let history = launcher.history.lock().map(|mut history| history.refresh(&crate::cli::config_dirs()[0], now)).unwrap_or_default();
	let mut projects: Vec<String> = Vec::new();
	for cwd in sessions.iter().filter_map(|session| session.cwd.clone()).chain(history.iter().filter_map(|entry| entry.cwd.clone())) {
		if !projects.iter().any(|known| known.eq_ignore_ascii_case(&cwd)) && Path::new(&cwd).is_dir() {
			projects.push(cwd);
		}
	}
	let terminals = crate::terminals::detect();
	let terminal = crate::terminals::chosen(&terminals, &locale::settings().terminal).map(|terminal| terminal.id).unwrap_or_default();
	LauncherData { sessions, history, projects, claude: launcher.claude_info(), terminals, terminal, models: crate::ask::models(&questions), limit: tightest.map(|limit| limit.percent), limit_resets: tightest.and_then(|limit| limit.resets_at), shortcut: launcher.shortcut.lock().map(|shortcut| shortcut.clone()).unwrap_or_default(), remote_confirmed: locale::settings().remote_confirmed, sounds: locale::settings().sounds, voice_correction: locale::settings().voice_correction().to_owned(), now }
}

#[tauri::command]
pub fn claude_status(launcher: State<'_, Arc<Launcher>>) -> ClaudeInfo {
	launcher.claude_info()
}

#[tauri::command]
pub fn claude_help(launcher: State<'_, Arc<Launcher>>) -> bool {
	match launcher.claude_info().state {
		"missing" => {
			native::open_url(INSTALL_DOCS);
			true
		}
		"signedOut" => open_in_terminal(None, &[]),
		"outdated" => open_in_terminal(None, &["update"]),
		_ => false,
	}
}

#[tauri::command]
pub fn launcher_close(app: AppHandle, restore: bool) {
	hide(&app, restore);
}

#[tauri::command]
pub fn launcher_run(app: AppHandle, shared: State<'_, Arc<Shared>>, action: String, target: Option<String>, folder: Option<String>) -> bool {
	let done = match action.as_str() {
		"focusSession" => target.is_some_and(|id| gui::focus_session_id(&shared, &id)),
		"openFolder" => folder.is_some_and(|folder| open_folder(&folder)),
		"resume" => match (target, folder) {
			(Some(id), Some(folder)) => resume_in_terminal(&id, &folder),
			_ => false,
		},
		"signIn" => open_in_terminal(None, &[]),
		"settings" => {
			crate::preferences::open_later(&app, None);
			true
		}
		"pinIsland" => app.emit_to(gui::LABEL, "halo://pin", ()).is_ok(),
		"pauseHour" => gui::pause_notifications(&app, now_ms() + 3_600_000),
		"resumeNotifications" => gui::pause_notifications(&app, 0),
		_ => false,
	};
	if done && action != "focusSession" {
		hide(&app, action == "pinIsland" || action == "pauseHour" || action == "resumeNotifications");
	} else if done {
		hide(&app, false);
	}
	done
}

fn open_folder(folder: &str) -> bool {
	Path::new(folder).is_dir() && Command::new("explorer.exe").arg(folder).spawn().is_ok()
}

pub(crate) fn open_in_terminal(folder: Option<&str>, claude_arguments: &[&str]) -> bool {
	let home = halo_core::wire::home_dir().display().to_string();
	let owned: Vec<String> = claude_arguments.iter().map(|argument| (*argument).to_owned()).collect();
	crate::terminals::open(&locale::settings().terminal, folder.unwrap_or(&home), &owned)
}

fn resume_in_terminal(session_id: &str, folder: &str) -> bool {
	session_id.chars().all(|character| character.is_ascii_hexdigit() || character == '-') && open_in_terminal(Some(folder), &["--resume", session_id])
}

#[cfg(test)]
mod tests {
	use super::parse_version;

	#[test]
	fn versions_are_read_from_the_cli_banner() {
		assert_eq!(parse_version("2.1.339 (Claude Code)"), Some((2, 1, 339)));
		assert_eq!(parse_version("garbage"), None);
		assert!(parse_version("2.0.9 (Claude Code)").unwrap() < super::MINIMUM_VERSION);
	}
}