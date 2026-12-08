use std::sync::atomic::Ordering;
use std::sync::Arc;

use halo_core::settings::{self, Refusal, Section, Settings, Spec};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

use crate::cli;
use crate::engine::Input;
use crate::gui::{self, Shared};
use crate::locale;
use crate::native;
use crate::platform;
use crate::plugins;

pub const LABEL: &str = "settings";
const WIDTH: f64 = 920.0;
const HEIGHT: f64 = 640.0;
const SHORTCUTS: [&str; 4] = ["launcherShortcut", "pinShortcut", "dictateShortcut", "readShortcut"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PluginInfo {
	id: String,
	name: String,
	version: String,
	enabled: bool,
	crashed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsInfo {
	#[serde(flatten)]
	values: Settings,
	accent_light: String,
	locale: gui::LocaleInfo,
	changed: Vec<String>,
	launcher_active: String,
	terminals: Vec<crate::terminals::TerminalInfo>,
	plugins: Vec<PluginInfo>,
	version: String,
	repository: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaInfo {
	sections: Vec<Section>,
	specs: &'static [Spec],
	reserved: Vec<&'static str>,
	plugin_settings: Vec<Value>,
}

pub fn report(app: &AppHandle) -> SettingsInfo {
	let mut values = locale::settings();
	values.startup = platform::startup_command(cli::STARTUP_NAME).is_some();
	let terminals = crate::terminals::detect();
	SettingsInfo {
		accent_light: settings::swatches().into_iter().find(|swatch| swatch.dark == values.accent).map_or_else(|| values.accent.clone(), |swatch| swatch.light.to_owned()),
		changed: values.changed(),
		values,
		locale: gui::locale_info(),
		launcher_active: crate::launcher::active_shortcut(app),
		terminals,
		plugins: plugins::Registry::load()
			.plugins
			.into_iter()
			.map(|record| PluginInfo {
				name: plugins::load_manifest(&plugins::plugin_dir(&record.id)).map(|manifest| manifest.name).unwrap_or_else(|_| record.id.clone()),
				id: record.id,
				version: record.version,
				enabled: record.enabled,
				crashed: record.crashed,
			})
			.collect(),
		version: env!("CARGO_PKG_VERSION").to_owned(),
		repository: gui::REPOSITORY.to_owned(),
	}
}

pub fn broadcast(app: &AppHandle) {
	let _ = app.emit("halo://settings", &report(app));
	crate::tray::refresh(app);
}

pub fn open(app: &AppHandle, target: Option<String>) -> tauri::Result<()> {
	let target = target.filter(|target| !target.is_empty() && target.chars().all(|character| character.is_ascii_alphanumeric() || character == ':' || character == '-' || character == '.'));
	if let Some(window) = app.get_webview_window(LABEL) {
		let _ = window.unminimize();
		window.show()?;
		window.set_focus()?;
		if let Some(target) = target {
			let _ = app.emit_to(LABEL, "settings://goto", target);
		}
		return Ok(());
	}
	let page = target.map_or_else(|| "settings.html".to_owned(), |target| format!("settings.html?goto={target}"));
	let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(page.into()))
		.title(locale::t("prefs.window", &[]))
		.inner_size(WIDTH, HEIGHT)
		.min_inner_size(760.0, 560.0)
		.resizable(true)
		.maximizable(true)
		.center()
		.visible(false)
		.focused(true)
		.additional_browser_args(gui::BROWSER_ARGUMENTS)
		.build()?;
	let handle = app.clone();
	window.on_window_event(move |event| {
		if let WindowEvent::Destroyed = event {
			resume(&handle);
		}
	});
	Ok(())
}

fn resume(app: &AppHandle) {
	let Some(handle) = island_handle(app) else {
		return;
	};
	if let Some((modifiers, key)) = native::parse_shortcut(locale::settings().shortcut()) {
		native::set_hotkey(handle, modifiers, key);
	}
	crate::launcher::register_shortcut(app, handle);
}

#[tauri::command]
pub fn settings_recording(app: AppHandle, active: bool) {
	match (active, island_handle(&app)) {
		(true, Some(handle)) => native::suspend_hotkeys(handle),
		_ => resume(&app),
	}
}

pub fn open_later(app: &AppHandle, target: Option<&str>) {
	let app = app.clone();
	let target = target.map(str::to_owned);
	tauri::async_runtime::spawn(async move {
		let _ = open(&app, target);
	});
}

#[tauri::command]
pub async fn settings_open(app: AppHandle, target: Option<String>) -> bool {
	open(&app, target).is_ok()
}

#[tauri::command]
pub fn settings_shown(window: WebviewWindow) {
	let _ = window.show();
	let _ = window.set_focus();
}

#[tauri::command]
pub fn settings_info(app: AppHandle) -> SettingsInfo {
	report(&app)
}

#[tauri::command]
pub fn settings_schema() -> SchemaInfo {
	SchemaInfo { sections: settings::SECTIONS.to_vec(), specs: settings::specs(), reserved: settings::RESERVED.to_vec(), plugin_settings: Vec::new() }
}

fn allowed(key: &str) -> Option<Vec<Value>> {
	match key {
		"language" => Some(std::iter::once(Value::Null).chain(halo_core::i18n::languages().into_iter().map(|language| Value::from(language.code))).collect()),
		"terminal" => Some(std::iter::once(Value::from("")).chain(crate::terminals::detect().into_iter().map(|terminal| Value::from(terminal.id))).collect()),
		_ => None,
	}
}

fn refusal(refusal: Refusal) -> String {
	match refusal {
		Refusal::Unknown => "unknown".to_owned(),
		Refusal::Invalid => "invalid".to_owned(),
		Refusal::Reserved => "reserved".to_owned(),
		Refusal::Conflict(other) => format!("conflict:{other}"),
	}
}

fn island_handle(app: &AppHandle) -> Option<*mut std::ffi::c_void> {
	app.get_webview_window(gui::LABEL).and_then(|window| gui::hwnd(&window))
}

fn register(app: &AppHandle, key: &str, combo: &str) -> bool {
	let Some(handle) = island_handle(app) else {
		return false;
	};
	match key {
		"pinShortcut" => native::parse_shortcut(combo).is_some_and(|(modifiers, code)| native::set_hotkey(handle, modifiers, code)),
		"launcherShortcut" => {
			let done = native::set_launcher_hotkey(handle, combo);
			if done {
				crate::launcher::set_active_shortcut(app, combo);
			}
			done
		}
		"dictateShortcut" => native::set_dictation_hotkey(handle, combo),
		"readShortcut" => native::set_read_hotkey(handle, combo),
		_ => true,
	}
}

fn effect(app: &AppHandle, shared: &Shared, key: &str, settings: &Settings) {
	match key {
		"startup" => {
			let exe = platform::program();
			platform::set_startup(cli::STARTUP_NAME, settings.startup.then(|| format!("\"{}\"", exe.display())).as_deref());
		}
		"answers" => {
			cli::install(true, false, Some(platform::program()), &cli::Target { settings: None, answers: settings.answers, wsl: settings.wsl.clone() });
			gui::send_engine(shared, Input::SetAnswers(settings.answers));
		}
		"gameFollowOnly" => {
			shared.game_follow_only.store(settings.game_follow_only, Ordering::SeqCst);
			gui::send_engine(shared, Input::Refresh);
		}
		"holdSeconds" => gui::send_engine(shared, Input::SetHold(settings.hold_ms())),
		"sounds" => {
			let _ = app.emit("halo://sounds", settings.sounds);
		}
		"language" => {
			locale::apply(settings);
			let info = gui::locale_info();
			shared.plugins.broadcast("language.changed", serde_json::json!({ "language": info.language }));
			let _ = app.emit("halo://language", &info);
			if let Some(window) = app.get_webview_window(LABEL) {
				let _ = window.set_title(&locale::t("prefs.window", &[]));
			}
		}
		"claudePath" => crate::launcher::forget_claude(app),
		_ => {}
	}
}

fn store(app: &AppHandle, shared: &Shared, previous: &Settings, next: &Settings) -> Result<(), String> {
	let before = previous.values();
	let after = next.values();
	let changed: Vec<&str> = settings::specs().iter().map(|spec| spec.key.as_str()).filter(|key| before.get(*key) != after.get(*key)).collect();
	let mut registered = Vec::new();
	for _ in 0..2 {
		let pending: Vec<&str> = changed.iter().copied().filter(|key| SHORTCUTS.contains(key) && !registered.contains(key)).collect();
		for key in pending {
			if register(app, key, after.get(key).and_then(Value::as_str).unwrap_or_default()) {
				registered.push(key);
			}
		}
	}
	if let Some(failed) = changed.iter().find(|key| SHORTCUTS.contains(key) && !registered.contains(*key)) {
		resume(app);
		return Err(format!("taken:{failed}"));
	}
	locale::save(next).map_err(|_| "save".to_owned())?;
	for key in changed.iter().filter(|key| !SHORTCUTS.contains(key)) {
		effect(app, shared, key, next);
	}
	broadcast(app);
	Ok(())
}

#[tauri::command]
pub fn set_setting(app: AppHandle, shared: State<'_, Arc<Shared>>, key: String, value: Value) -> Result<SettingsInfo, String> {
	let mut current = locale::settings();
	current.startup = platform::startup_command(cli::STARTUP_NAME).is_some();
	if let Some(id) = key.strip_prefix("plugin:") {
		if plugins::set_enabled(id, value.as_bool().unwrap_or(false)).unwrap_or(false) {
			if let Some(sender) = gui::engine(&shared) {
				shared.plugins.reload(sender, locale::language());
			}
		}
		broadcast(&app);
		return Ok(report(&app));
	}
	if key == "remoteConfirmed" || key == "quietUntil" {
		let mut next = current.clone();
		next.remote_confirmed = if key == "remoteConfirmed" { value.as_bool().unwrap_or(false) } else { next.remote_confirmed };
		next.quiet_until = if key == "quietUntil" { value.as_i64().unwrap_or(0) } else { next.quiet_until };
		store(&app, &shared, &current, &next)?;
		return Ok(report(&app));
	}
	let mut next = current.clone();
	next.set(&key, value, allowed(&key).as_deref()).map_err(refusal)?;
	store(&app, &shared, &current, &next)?;
	Ok(report(&app))
}

#[tauri::command]
pub fn reset_setting(app: AppHandle, shared: State<'_, Arc<Shared>>, key: Option<String>) -> Result<SettingsInfo, String> {
	let mut current = locale::settings();
	current.startup = platform::startup_command(cli::STARTUP_NAME).is_some();
	let mut next = current.clone();
	match key {
		Some(key) => {
			let default = settings::spec(&key).map(|spec| spec.default.clone()).ok_or_else(|| refusal(Refusal::Unknown))?;
			next.set(&key, default, allowed(&key).as_deref()).map_err(refusal)?;
		}
		None => next.reset_all(),
	}
	store(&app, &shared, &current, &next)?;
	Ok(report(&app))
}