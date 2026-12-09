use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

use halo_core::install::DiffLine;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::cli;
use crate::gui;
use crate::launcher::{self, ClaudeInfo};
use crate::locale::{self, WslInstall};
use crate::native;
use crate::platform;

pub const LABEL: &str = "welcome";
const WIDTH: f64 = 820.0;
const HEIGHT: f64 = 580.0;
const INSTALL_DOCS: &str = "https://code.claude.com/docs/en/setup";
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Choices {
	answers: bool,
	game_follow_only: bool,
	game_sound: bool,
	startup: bool,
	wsl: Vec<String>,
	language: Option<String>,
	update_mode: String,
	update_channel: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsFile {
	path: String,
	error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WelcomeState {
	claude: ClaudeInfo,
	files: Vec<SettingsFile>,
	wsl: Vec<WslInstall>,
	launcher_shortcut: String,
	launcher_wanted: String,
	pin_shortcut: String,
	answer_modifiers: String,
	version: String,
	wayland: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedFile {
	kind: &'static str,
	path: String,
	added: usize,
	removed: usize,
	lines: Vec<DiffLine>,
	error: Option<String>,
	wsl: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
	id: &'static str,
	ok: bool,
	count: usize,
	detail: Option<String>,
}

pub fn open(app: &AppHandle) -> tauri::Result<()> {
	if let Some(window) = app.get_webview_window(LABEL) {
		window.set_focus()?;
		return Ok(());
	}
	let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("onboarding.html".into()))
		.title("Claude Halo")
		.inner_size(WIDTH, HEIGHT)
		.min_inner_size(WIDTH, HEIGHT)
		.resizable(false)
		.maximizable(false)
		.center()
		.focused(true)
		.additional_browser_args(gui::BROWSER_ARGUMENTS)
		.build()?;
	gui::front(&window);
	Ok(())
}

fn abbreviate(path: &Path) -> String {
	let text = path.display().to_string();
	let home = halo_core::wire::home_dir().display().to_string();
	match text.strip_prefix(&home) {
		Some(rest) if !home.is_empty() => format!("~{rest}"),
		_ => text,
	}
}

fn exe() -> PathBuf {
	crate::platform::program()
}

fn target(choices: &Choices, wsl: &[WslInstall]) -> cli::Target {
	cli::Target { settings: None, answers: choices.answers, wsl: wsl.iter().filter(|install| choices.wsl.contains(&install.distro)).cloned().collect() }
}

fn readable(error: Option<String>) -> Option<String> {
	error.map(|error| error.trim_start_matches("Unreadable(\"").trim_end_matches("\")").replace("\\\"", "\""))
}

#[tauri::command]
pub async fn welcome_state(app: AppHandle) -> WelcomeState {
	let shortcut = launcher::active_shortcut(&app);
	tauri::async_runtime::spawn_blocking(move || {
		let settings = locale::settings();
		let wsl = cli::wsl_installs();
		let files = cli::settings_changes(true, &exe(), &cli::Target { settings: None, answers: true, wsl: Vec::new() })
			.into_iter()
			.map(|(change, error)| SettingsFile { path: abbreviate(&change.path), error: readable(error) })
			.collect();
		WelcomeState {
			claude: launcher::detect_claude(),
			files,
			wsl,
			launcher_shortcut: shortcut,
			launcher_wanted: settings.launcher_shortcut().to_owned(),
			pin_shortcut: settings.shortcut().to_owned(),
			answer_modifiers: settings.answer_modifiers().to_owned(),
			version: env!("CARGO_PKG_VERSION").to_owned(),
			wayland: crate::platform::wayland(),
		}
	})
	.await
	.unwrap_or_else(|_| WelcomeState {
		claude: launcher::detect_claude(),
		files: Vec::new(),
		wsl: Vec::new(),
		launcher_shortcut: String::new(),
		launcher_wanted: String::new(),
		pin_shortcut: String::new(),
		answer_modifiers: String::new(),
		version: env!("CARGO_PKG_VERSION").to_owned(),
		wayland: crate::platform::wayland(),
	})
}

fn plan(choices: &Choices) -> Vec<PlannedFile> {
	let wsl = cli::wsl_installs();
	let mut planned: Vec<PlannedFile> = cli::settings_changes(true, &exe(), &target(choices, &wsl))
		.into_iter()
		.map(|(change, error)| {
			let (added, removed) = change.counts();
			let distro = halo_core::install::wsl_distro(&change.path.display().to_string()).map(str::to_owned);
			PlannedFile { kind: "settings", path: abbreviate(&change.path), added, removed, lines: change.lines(2), error: readable(error), wsl: distro }
		})
		.collect();
	let wanted = choices.startup.then(|| format!("\"{}\"", exe().display()));
	if platform::startup_command(cli::STARTUP_NAME) != wanted {
		planned.push(PlannedFile {
			kind: "startup",
			path: format!("HKCU\\…\\CurrentVersion\\Run · {}", cli::STARTUP_NAME),
			added: usize::from(wanted.is_some()),
			removed: usize::from(wanted.is_none()),
			lines: Vec::new(),
			error: None,
			wsl: None,
		});
	}
	planned
}

pub fn repair() {
	let settings = locale::settings();
	let stamp = platform::local_stamp();
	let target = cli::Target { settings: None, answers: settings.answers, wsl: settings.wsl.clone() };
	for (change, error) in cli::settings_changes(true, &exe(), &target) {
		if error.is_none() && !change.is_empty() && halo_core::install::is_installed(&change.before) {
			let _ = change.apply(&stamp);
		}
	}
	let wanted = format!("\"{}\"", exe().display());
	if platform::startup_command(cli::STARTUP_NAME).is_some_and(|command| command != wanted) {
		platform::set_startup(cli::STARTUP_NAME, Some(&wanted));
	}
}

#[tauri::command]
pub async fn welcome_plan(choices: Choices) -> Vec<PlannedFile> {
	tauri::async_runtime::spawn_blocking(move || plan(&choices)).await.unwrap_or_default()
}

fn ping() -> Option<u128> {
	let started = Instant::now();
	let mut command = Command::new(exe());
	command.arg("ping");
	#[cfg(windows)]
	command.creation_flags(NO_WINDOW);
	command.status().ok().filter(|status| status.success()).map(|_| started.elapsed().as_millis())
}

fn apply(app: &AppHandle, choices: &Choices) -> Vec<Step> {
	let mut steps = Vec::new();
	let mut emit = |step: Step| {
		let _ = app.emit_to(LABEL, "welcome://step", step.clone());
		steps.push(step);
	};
	let wsl_found = cli::wsl_installs();
	let chosen: Vec<WslInstall> = wsl_found.iter().filter(|install| choices.wsl.contains(&install.distro)).cloned().collect();
	let mut settings = locale::settings();
	settings.answers = choices.answers;
	settings.game_follow_only = choices.game_follow_only;
	settings.game_sound = choices.game_sound;
	settings.language = choices.language.clone();
	settings.update_mode = if choices.update_mode == "manual" { "manual".to_owned() } else { "auto".to_owned() };
	settings.update_channel = if choices.update_channel == "beta" { "beta".to_owned() } else { "stable".to_owned() };
	settings.startup = choices.startup;
	settings.wsl = chosen.clone();
	let saved = locale::save(&settings).is_ok();
	locale::apply(&settings);
	emit(Step { id: "settings", ok: saved, count: 0, detail: None });
	let stamp = platform::local_stamp();
	let (mut written, mut backups, mut failed) = (0, 0, None);
	let mut wsl_written = 0;
	for (change, error) in cli::settings_changes(true, &exe(), &target(choices, &wsl_found)) {
		if let Some(error) = readable(error) {
			failed = Some(format!("{}: {error}", abbreviate(&change.path)));
			continue;
		}
		if change.is_empty() {
			continue;
		}
		match change.apply(&stamp) {
			Ok(backup) => {
				written += 1;
				backups += usize::from(backup.is_some());
				if halo_core::install::wsl_distro(&change.path.display().to_string()).is_some() {
					wsl_written += 1;
				}
			}
			Err(error) => failed = Some(format!("{}: {error}", abbreviate(&change.path))),
		}
	}
	emit(Step { id: "backup", ok: true, count: backups, detail: None });
	emit(Step { id: "hooks", ok: failed.is_none(), count: written, detail: failed });
	if !chosen.is_empty() {
		emit(Step { id: "wsl", ok: wsl_written > 0 || written > 0, count: chosen.len(), detail: Some(chosen.iter().map(|install| install.distro.clone()).collect::<Vec<_>>().join(", ")) });
	}
	let command = choices.startup.then(|| format!("\"{}\"", exe().display()));
	let startup = platform::set_startup(cli::STARTUP_NAME, command.as_deref());
	emit(Step { id: "startup", ok: startup, count: usize::from(choices.startup), detail: None });
	let reached = ping();
	emit(Step { id: "test", ok: reached.is_some(), count: reached.map(|milliseconds| milliseconds as usize).unwrap_or(0), detail: None });
	if let Some(shared) = app.try_state::<std::sync::Arc<gui::Shared>>() {
		gui::apply_choices(app, &shared, choices.answers, choices.game_follow_only);
	}
	steps
}

#[tauri::command]
pub async fn welcome_apply(app: AppHandle, choices: Choices) -> Vec<Step> {
	tauri::async_runtime::spawn_blocking(move || apply(&app, &choices)).await.unwrap_or_default()
}

#[tauri::command]
pub fn welcome_claude(action: String) -> bool {
	match action.as_str() {
		"docs" => {
			native::open_url(INSTALL_DOCS);
			true
		}
		"signIn" => launcher::open_in_terminal(None, &[]),
		"update" => launcher::open_in_terminal(None, &["update"]),
		_ => false,
	}
}

#[tauri::command]
pub fn welcome_finish(app: AppHandle, open_bar: bool) {
	if locale::first_launch() {
		let _ = locale::save(&locale::settings());
	}
	if let Some(window) = app.get_webview_window(LABEL) {
		let _ = window.close();
	}
	if open_bar {
		if let Some(shared) = app.try_state::<std::sync::Arc<gui::Shared>>() {
			let target = app.clone();
			let shared = shared.inner().clone();
			let _ = app.run_on_main_thread(move || launcher::toggle(&target, &shared));
		}
	}
}