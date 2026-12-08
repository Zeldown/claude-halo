use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use halo_core::decision::Decision;
use halo_core::i18n;
use halo_core::presence::Surface;
use serde::Serialize;
use serde_json::{Map, Value};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::cli;
use crate::engine::Input;
use crate::locale;
use crate::plugins::{self, Plugins};
use crate::native::{self, NativeEvent};
use crate::platform;

const WINDOW_WIDTH: f64 = 720.0;
const WINDOW_HEIGHT: f64 = 600.0;
pub(crate) const LABEL: &str = "island";
const PUBLISH_EVERY_MS: u64 = 250;
const PEEK_HALF_WIDTH: f64 = 120.0;
const REPOSITORY: &str = "https://github.com/Zeldown/claude-halo";
pub(crate) const BROWSER_ARGUMENTS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,Translate,msEdgeTranslate,AutofillServerCommunication,OptimizationHints,MediaRouter,SpareRendererForSitePerProcess --disable-extensions --disable-sync --disable-background-networking --disable-component-update --no-first-run --renderer-process-limit=1 --disk-cache-size=1";

#[derive(Clone, Serialize)]
pub(crate) struct Payload {
	pub(crate) snapshot: halo_core::view::Snapshot,
	surface: Surface,
}

#[derive(Default)]
pub(crate) struct Shared {
	pub(crate) latest: Mutex<Option<Payload>>,
	engine: Mutex<Option<Sender<Input>>>,
	pub(crate) fullscreen: AtomicBool,
	shown: AtomicBool,
	pending: AtomicBool,
	suspended: AtomicBool,
	game_follow_only: AtomicBool,
	chimed: std::sync::atomic::AtomicU64,
	sent: Mutex<String>,
	pub(crate) plugins: Plugins,
}

#[cfg(windows)]
pub(crate) fn set_webview_active(window: &WebviewWindow, active: bool) {
	use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_19, ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL};
	use webview2_com::TrySuspendCompletedHandler;
	use windows_core::Interface;
	let _ = window.with_webview(move |webview| unsafe {
		let controller = webview.controller();
		let Ok(core) = controller.CoreWebView2() else {
			return;
		};
		if active {
			if let Ok(suspendable) = core.cast::<ICoreWebView2_3>() {
				let _ = suspendable.Resume();
			}
			let _ = controller.SetIsVisible(true);
		}
		if let Ok(level) = core.cast::<ICoreWebView2_19>() {
			let _ = level.SetMemoryUsageTargetLevel(if active { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW });
		}
		if !active {
			let _ = controller.SetIsVisible(false);
			if let Ok(suspendable) = core.cast::<ICoreWebView2_3>() {
				let _ = suspendable.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))));
			}
		}
	});
}

#[cfg(not(windows))]
pub(crate) fn set_webview_active(_window: &WebviewWindow, _active: bool) {}

pub(crate) fn wake_island(app: &AppHandle) {
	let shared = app.state::<Arc<Shared>>();
	wake_webview(app, &shared);
}

fn wake_webview(app: &AppHandle, shared: &Shared) {
	if shared.suspended.swap(false, Ordering::SeqCst) {
		if let Some(window) = app.get_webview_window(LABEL) {
			set_webview_active(&window, true);
		}
	}
}

fn hwnd_of(app: &AppHandle) -> Option<*mut c_void> {
	app.get_webview_window(LABEL).and_then(|window| hwnd(&window))
}

#[cfg(windows)]
fn hwnd(window: &WebviewWindow) -> Option<*mut c_void> {
	window.hwnd().ok().map(|handle| handle.0)
}

#[cfg(target_os = "macos")]
fn hwnd(window: &WebviewWindow) -> Option<*mut c_void> {
	window.ns_window().ok()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn hwnd(window: &WebviewWindow) -> Option<*mut c_void> {
	window.gtk_window().ok().map(|window| gtk::glib::object::ObjectType::as_ptr(&window).cast())
}

#[cfg(not(windows))]
fn track_pointer(window: WebviewWindow) {
	let _ = thread::Builder::new().name("halo-pointer".to_owned()).spawn(move || {
		let mut ignoring = None;
		loop {
			thread::sleep(Duration::from_millis(40));
			if !window.is_visible().unwrap_or(false) {
				ignoring = None;
				continue;
			}
			let inside = match (window.cursor_position(), window.outer_position()) {
				(Ok(cursor), Ok(origin)) => native::region_contains((cursor.x - origin.x as f64) as i32, (cursor.y - origin.y as f64) as i32),
				_ => false,
			};
			if ignoring != Some(!inside) {
				ignoring = Some(!inside);
				let _ = window.set_ignore_cursor_events(!inside);
			}
		}
	});
}

fn place(window: &WebviewWindow) {
	let Ok(Some(monitor)) = window.primary_monitor() else {
		return;
	};
	let scale = monitor.scale_factor();
	let width = (WINDOW_WIDTH * scale).round() as u32;
	let height = (WINDOW_HEIGHT * scale).round() as u32;
	let origin = monitor.position();
	let size = monitor.size();
	let top = if cfg!(target_os = "linux") { monitor.work_area().position.y } else { origin.y };
	let _ = window.set_size(PhysicalSize::new(width, height));
	let _ = window.set_position(PhysicalPosition::new(origin.x + (size.width as i32 - width as i32) / 2, top));
}

#[tauri::command]
async fn ready(app: AppHandle, window: WebviewWindow) {
	let _ = crate::launcher::create_window(&app);
	let shared = app.state::<Arc<Shared>>();
	let payload = shared.latest.lock().ok().and_then(|latest| latest.clone());
	let hidden = payload.as_ref().is_none_or(|payload| payload.surface == Surface::Hidden);
	if let Some(payload) = payload {
		let _ = app.emit("halo://snapshot", payload);
	}
	if hidden && !shared.shown.load(Ordering::SeqCst) && !shared.suspended.swap(true, Ordering::SeqCst) {
		set_webview_active(&window, false);
	}
}

#[tauri::command]
fn shape(window: WebviewWindow, shared: State<'_, Arc<Shared>>, width: f64, height: f64, radius: f64, top: f64) {
	let Some(handle) = hwnd(&window) else {
		return;
	};
	let scale = window.scale_factor().unwrap_or(1.0);
	let window_width = window.inner_size().map(|size| size.width as f64).unwrap_or(WINDOW_WIDTH * scale);
	let visible = width > 0.0 && height > 0.0;
	if visible {
		let left = ((window_width - width * scale) / 2.0).floor() as i32;
		let top = (top * scale).floor() as i32;
		native::set_region(handle, left, top, left + (width * scale).ceil() as i32, top + (height * scale).ceil() as i32, (radius * 2.0 * scale).round() as i32);
	} else {
		native::set_region(handle, 0, 0, 0, 0, 0);
	}
	if shared.shown.swap(visible, Ordering::SeqCst) != visible {
		native::show(handle, visible);
		#[cfg(not(windows))]
		let _ = if visible { window.show() } else { window.hide() };
		if !visible && !shared.suspended.swap(true, Ordering::SeqCst) {
			set_webview_active(&window, false);
		}
	}
}

#[tauri::command]
fn focus_session(shared: State<'_, Arc<Shared>>, session_id: String) -> bool {
	focus_session_id(&shared, &session_id)
}

pub(crate) fn focus_session_id(shared: &Shared, session_id: &str) -> bool {
	let session = shared.latest.lock().ok().and_then(|latest| latest.as_ref().and_then(|payload| payload.snapshot.sessions.iter().find(|session| session.id == session_id).cloned()));
	match session {
		Some(session) if session.wsl.is_some() => native::focus_named("WindowsTerminal.exe"),
		Some(session) => session.pid.is_some_and(native::focus_process),
		None => false,
	}
}

#[tauri::command]
fn answer(shared: State<'_, Arc<Shared>>, blocking_id: u64, decision: Decision, answers: Option<Map<String, Value>>) {
	if let Some(sender) = shared.engine.lock().ok().and_then(|engine| engine.clone()) {
		let _ = sender.send(Input::Answer { blocking_id, decision, answers });
	}
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LocaleInfo {
	language: String,
	setting: Option<String>,
	languages: Vec<LanguageInfo>,
}

#[derive(Serialize)]
struct LanguageInfo {
	code: String,
	name: String,
}

#[tauri::command]
fn locale_info() -> LocaleInfo {
	LocaleInfo {
		language: locale::language(),
		setting: locale::settings().language,
		languages: i18n::languages().into_iter().map(|language| LanguageInfo { code: language.code, name: language.name }).collect(),
	}
}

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
struct SettingsInfo {
	locale: LocaleInfo,
	startup: bool,
	answers: bool,
	quiet_until: i64,
	game_follow_only: bool,
	game_sound: bool,
	answer_modifiers: String,
	compact_mode: String,
	hold_seconds: i64,
	pin_shortcut: String,
	shortcut_error: bool,
	remote_auto: bool,
	remote_confirmed: bool,
	sounds: bool,
	voice_engine: String,
	voice_correction: String,
	voice_vocabulary: Vec<String>,
	update_mode: String,
	update_channel: String,
	terminal: String,
	terminals: Vec<crate::terminals::TerminalInfo>,
	plugins: Vec<PluginInfo>,
	version: String,
	repository: String,
}

#[tauri::command]
fn settings_info() -> SettingsInfo {
	settings_report(false)
}

fn settings_report(shortcut_error: bool) -> SettingsInfo {
	let settings = locale::settings();
	let terminals = crate::terminals::detect();
	SettingsInfo {
		locale: locale_info(),
		startup: platform::startup_command(cli::STARTUP_NAME).is_some(),
		answers: settings.answers,
		quiet_until: settings.quiet_until,
		game_follow_only: settings.game_follow_only,
		game_sound: settings.game_sound,
		answer_modifiers: settings.answer_modifiers().to_owned(),
		compact_mode: if settings.compact_mode.is_empty() { "auto".to_owned() } else { settings.compact_mode.clone() },
		hold_seconds: settings.hold_ms() / 1_000,
		pin_shortcut: settings.shortcut().to_owned(),
		shortcut_error,
		remote_auto: settings.remote_auto,
		remote_confirmed: settings.remote_confirmed,
		sounds: settings.sounds,
		voice_engine: settings.voice_engine().to_owned(),
		voice_correction: settings.voice_correction().to_owned(),
		voice_vocabulary: settings.voice_vocabulary.clone(),
		update_mode: if settings.update_mode == "manual" { "manual".to_owned() } else { "auto".to_owned() },
		update_channel: halo_core::update::Channel::parse(&settings.update_channel).name().to_owned(),
		terminal: crate::terminals::chosen(&terminals, &settings.terminal).map(|terminal| terminal.id).unwrap_or_default(),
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
		repository: REPOSITORY.to_owned(),
	}
}

#[tauri::command]
fn answer_keys(window: WebviewWindow, enabled: bool) {
	if let Some(handle) = hwnd(&window) {
		native::set_answer_keys(handle, enabled.then(|| native::parse_modifiers(locale::settings().answer_modifiers())).flatten());
	}
}

#[tauri::command]
fn peek_zone(window: WebviewWindow, active: bool) {
	match (active, hwnd(&window)) {
		(true, Some(handle)) => native::set_peek(handle, (PEEK_HALF_WIDTH * window.scale_factor().unwrap_or(1.0)).round() as i32),
		_ => native::clear_peek(),
	}
}

pub(crate) fn pause_notifications(app: &AppHandle, until: i64) -> bool {
	let mut settings = locale::settings();
	settings.quiet_until = until;
	if locale::save(&settings).is_err() {
		return false;
	}
	let _ = app.emit("halo://settings", &settings_report(false));
	true
}

#[tauri::command]
fn uninstall(app: AppHandle) -> bool {
	if cfg!(windows) || cli::teardown(false, false) != 0 {
		return false;
	}
	if !native::trash_app() {
		return false;
	}
	app.exit(0);
	true
}

#[tauri::command]
fn open_repository() {
	native::open_url(REPOSITORY);
}

#[tauri::command]
fn set_setting(app: AppHandle, shared: State<'_, Arc<Shared>>, key: String, value: Value) -> SettingsInfo {
	let mut settings = locale::settings();
	let flag = value.as_bool().unwrap_or(false);
	let mut shortcut_error = false;
	match key.as_str() {
		"startup" => {
			let exe = platform::program();
			platform::set_startup(cli::STARTUP_NAME, flag.then(|| format!("\"{}\"", exe.display())).as_deref());
		}
		"answers" => {
			settings.answers = flag;
			let _ = locale::save(&settings);
			let exe = platform::program();
			cli::install(true, false, Some(exe), &cli::Target { settings: None, answers: flag, wsl: settings.wsl.clone() });
			send_engine(&shared, Input::SetAnswers(flag));
		}
		"quietUntil" => settings.quiet_until = value.as_i64().unwrap_or(0),
		"gameFollowOnly" => {
			settings.game_follow_only = flag;
			shared.game_follow_only.store(flag, Ordering::SeqCst);
			wake_engine(&shared);
		}
		"gameSound" => settings.game_sound = flag,
		"updateMode" => {
			if let Some(mode) = value.as_str().filter(|mode| ["auto", "manual"].contains(mode)) {
				settings.update_mode = if mode == "manual" { mode.to_owned() } else { String::new() };
			}
		}
		"updateChannel" => {
			if let Some(channel) = value.as_str().filter(|channel| ["stable", "beta"].contains(channel)) {
				settings.update_channel = if channel == "beta" { channel.to_owned() } else { String::new() };
			}
		}
		"remoteAuto" => settings.remote_auto = flag,
		"remoteConfirmed" => settings.remote_confirmed = flag,
		"voiceEngine" => {
			if let Some(engine) = value.as_str().filter(|engine| ["parakeet", "whisper"].contains(engine)) {
				settings.voice_engine = engine.to_owned();
			}
		}
		"voiceCorrection" => {
			if let Some(mode) = value.as_str().filter(|mode| ["preview", "auto", "off"].contains(mode)) {
				settings.voice_correction = mode.to_owned();
			}
		}
		"voiceVocabulary" => {
			settings.voice_vocabulary = value.as_str().unwrap_or_default().split([',', '\n']).map(str::trim).filter(|term| !term.is_empty()).take(200).map(str::to_owned).collect();
		}
		"sounds" => {
			settings.sounds = flag;
			let _ = app.emit("halo://sounds", flag);
		}
		"terminal" => {
			if let Some(terminal) = value.as_str().filter(|wanted| crate::terminals::detect().iter().any(|terminal| terminal.id == *wanted)) {
				settings.terminal = terminal.to_owned();
			}
		}
		"answerModifiers" => {
			if let Some(modifiers) = value.as_str().filter(|modifiers| ["Ctrl+Alt", "Ctrl+Shift", "Alt+Shift"].contains(modifiers)) {
				settings.answer_modifiers = modifiers.to_owned();
			}
		}
		"compactMode" => {
			if let Some(mode) = value.as_str().filter(|mode| ["auto", "detailed", "hidden"].contains(mode)) {
				settings.compact_mode = mode.to_owned();
			}
		}
		"pinShortcut" => {
			let wanted = value.as_str().unwrap_or(locale::DEFAULT_SHORTCUT);
			match (hwnd_of(&app), native::parse_shortcut(wanted)) {
				(Some(handle), Some((modifiers, key))) if native::set_hotkey(handle, modifiers, key) => settings.pin_shortcut = wanted.to_owned(),
				_ => shortcut_error = true,
			}
		}
		"holdSeconds" => {
			settings.hold_seconds = value.as_u64().and_then(|seconds| u32::try_from(seconds).ok()).unwrap_or(90);
			send_engine(&shared, Input::SetHold(settings.hold_ms()));
		}
		other => {
			if let Some(id) = other.strip_prefix("plugin:") {
				if plugins::set_enabled(id, flag).unwrap_or(false) {
					if let Some(sender) = shared.engine.lock().ok().and_then(|engine| engine.clone()) {
						shared.plugins.reload(sender, locale::language());
					}
				}
			}
		}
	}
	if key != "answers" {
		let _ = locale::save(&settings);
	}
	let info = settings_report(shortcut_error);
	let _ = app.emit("halo://settings", &info);
	info
}

#[tauri::command]
fn set_language(app: AppHandle, language: Option<String>) -> LocaleInfo {
	let mut settings = locale::settings();
	settings.language = language;
	let _ = locale::save(&settings);
	locale::apply(&settings);
	let info = locale_info();
	if let Some(shared) = app.try_state::<Arc<Shared>>() {
		shared.plugins.broadcast("language.changed", serde_json::json!({ "language": info.language }));
	}
	let _ = app.emit("halo://language", &info);
	info
}

#[tauri::command]
fn plugin_action(shared: State<'_, Arc<Shared>>, plugin: String, item: String, action: String) {
	shared.plugins.invoke(&plugin, &item, &action);
}

#[tauri::command]
fn plugin_locales() -> Value {
	plugins::locales()
}

#[tauri::command]
fn keyboard(window: WebviewWindow, enabled: bool) {
	if let Some(handle) = hwnd(&window) {
		native::set_keyboard(handle, enabled);
	}
}

fn publish(app: &AppHandle, shared: &Shared, payload: Payload) {
	let Ok(mut latest) = shared.latest.lock() else {
		return;
	};
	let first = latest.is_none();
	*latest = Some(payload);
	if !first && shared.pending.swap(true, Ordering::SeqCst) {
		return;
	}
	let app = app.clone();
	let shared = app.state::<Arc<Shared>>().inner().clone();
	thread::spawn(move || {
		thread::sleep(Duration::from_millis(PUBLISH_EVERY_MS));
		shared.pending.store(false, Ordering::SeqCst);
		let Some(payload) = shared.latest.lock().ok().and_then(|latest| latest.clone()) else {
			return;
		};
		let mut comparable = serde_json::to_value(&payload).unwrap_or_default();
		comparable["snapshot"]["now"] = Value::Null;
		let signature = comparable.to_string();
		if let Ok(mut sent) = shared.sent.lock() {
			if *sent == signature {
				return;
			}
			*sent = signature;
		}
		if payload.surface != Surface::Hidden {
			wake_webview(&app, &shared);
		}
		let _ = app.emit_to(crate::launcher::LABEL, "launcher://task-permissions", crate::ask::task_permissions(&payload.snapshot.sessions));
		let _ = app.emit("halo://snapshot", payload);
	});
}

fn wake_engine(shared: &Shared) {
	send_engine(shared, Input::Refresh);
}

fn send_engine(shared: &Shared, input: Input) {
	if let Some(sender) = shared.engine.lock().ok().and_then(|engine| engine.clone()) {
		let _ = sender.send(input);
	}
}

fn alone() -> bool {
	if native::single_instance() {
		return true;
	}
	if std::env::var_os("CLAUDE_HALO_RESTARTED").is_none() {
		return false;
	}
	for _ in 0..50 {
		thread::sleep(Duration::from_millis(100));
		if native::single_instance() {
			return true;
		}
	}
	false
}

pub(crate) fn apply_choices(app: &AppHandle, shared: &Shared, answers: bool, game_follow_only: bool) {
	shared.game_follow_only.store(game_follow_only, Ordering::SeqCst);
	send_engine(shared, Input::SetAnswers(answers));
	let _ = app.emit("halo://settings", &settings_report(false));
	let _ = app.emit("halo://language", &locale_info());
}

#[tauri::command]
async fn welcome_open(app: AppHandle) -> bool {
	crate::welcome::open(&app).is_ok()
}

pub fn run(demo: bool, welcome: bool) -> i32 {
	platform::prepare_display();
	if !alone() {
		return 0;
	}
	if !demo && !crate::updates::before_start() {
		return 0;
	}
	let first_launch = !demo && (welcome || locale::first_launch());
	let shared = Arc::new(Shared::default());
	shared.game_follow_only.store(locale::settings().game_follow_only, Ordering::SeqCst);
	let result = tauri::Builder::default()
		.manage(shared.clone())
		.plugin(tauri_plugin_updater::Builder::new().build())
		.invoke_handler(tauri::generate_handler![ready, shape, focus_session, answer, keyboard, locale_info, set_language, settings_info, set_setting, open_repository, uninstall, answer_keys, peek_zone, plugin_action, plugin_locales, crate::plugins::plugin_catalog, crate::plugins::plugin_command, crate::plugins::plugin_complete, crate::plugins::plugin_prepare, crate::plugins::plugin_run, crate::plugins::plugin_query, crate::plugins::plugin_open, crate::launcher::launcher_data, crate::launcher::launcher_close, crate::launcher::launcher_run, crate::launcher::claude_status, crate::launcher::claude_help, crate::ask::ask_start, crate::ask::ask_send, crate::ask::ask_stop, crate::ask::ask_promote, crate::ask::ask_promote_command, crate::ask::ask_task, crate::ask::ask_task_command, crate::ask::ask_task_terminal, crate::voice::voice_correct, crate::voice::voice_send, crate::read::voice_read, crate::read::voice_read_choice, crate::read::voice_read_stop, crate::models::voice_status, crate::models::voice_install, crate::remote::remote_set, crate::remote::remote_cancel, crate::remote::remote_health, welcome_open, crate::welcome::welcome_state, crate::welcome::welcome_plan, crate::welcome::welcome_apply, crate::welcome::welcome_claude, crate::welcome::welcome_finish, crate::updates::update_status, crate::updates::update_check, crate::updates::update_install, crate::updates::update_dismiss_restored, crate::updates::update_news_done])
		.setup(move |app| {
			let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(if demo { "index.html?live-demo".into() } else { "index.html".into() }))
				.title("Claude Halo")
				.transparent(true)
				.decorations(false)
				.shadow(false)
				.resizable(false)
				.always_on_top(true)
				.skip_taskbar(true)
				.focused(false)
				.focusable(false)
				.visible(false)
				.inner_size(WINDOW_WIDTH, WINDOW_HEIGHT)
				.additional_browser_args(BROWSER_ARGUMENTS)
				.build()?;
			place(&window);
			#[cfg(target_os = "macos")]
			app.set_activation_policy(tauri::ActivationPolicy::Accessory);
			#[cfg(not(windows))]
			track_pointer(window.clone());
			#[cfg(target_os = "linux")]
			window.show()?;
			if let Some(handle) = hwnd(&window) {
				native::prepare(handle);
				native::set_region(handle, 0, 0, 0, 0, 0);
			}
			crate::launcher::setup(app);
			crate::ask::setup(app);
			crate::remote::setup(app);
			crate::voice::setup(app);
			crate::read::setup(app);
			crate::models::setup(app);
			crate::updates::setup(app);
			if let Some(handle) = hwnd(&window) {
				crate::launcher::register_shortcut(app.handle(), handle);
			}
			if first_launch {
				crate::welcome::open(app.handle())?;
			} else if crate::updates::managed() {
				thread::Builder::new().name("halo-repair".to_owned()).spawn(crate::welcome::repair)?;
			}
			let handle = app.handle().clone();
			let events = shared.clone();
			native::listen(move |event| {
				let Some(window) = handle.get_webview_window(LABEL) else {
					return;
				};
				match event {
					NativeEvent::Hotkey => {
						let _ = handle.emit("halo://pin", ());
					}
					NativeEvent::Read => {
						if !events.fullscreen.load(Ordering::SeqCst) {
							let target = handle.clone();
							std::thread::spawn(move || crate::read::pressed(&target));
						}
					}
					NativeEvent::Dictate => {
						if !events.fullscreen.load(Ordering::SeqCst) {
							let target = handle.clone();
							std::thread::spawn(move || crate::voice::pressed(&target));
						}
					}
					NativeEvent::Launcher => {
						let target = handle.clone();
						let shared = events.clone();
						let _ = handle.run_on_main_thread(move || crate::launcher::toggle(&target, &shared));
					}
					NativeEvent::Peek => {
						wake_webview(&handle, &events);
						let _ = handle.emit("halo://peek", ());
					}
					NativeEvent::AnswerKey(key) => {
						let _ = handle.emit("halo://answer-key", key);
					}
					NativeEvent::DisplayChanged => {
						let target = window.clone();
						let _ = handle.run_on_main_thread(move || place(&target));
					}
					NativeEvent::Resumed => {
						let target = window.clone();
						let _ = handle.run_on_main_thread(move || place(&target));
						wake_engine(&events);
					}
					NativeEvent::Foreground => {
						let own = hwnd(&window).unwrap_or(std::ptr::null_mut());
						let fullscreen = native::fullscreen_on_primary(own);
						if events.fullscreen.swap(fullscreen, Ordering::SeqCst) != fullscreen {
							let _ = handle.emit("halo://fullscreen", fullscreen);
							if fullscreen && events.game_follow_only.load(Ordering::SeqCst) {
								send_engine(&events, Input::ReleaseAll);
							}
							wake_engine(&events);
						}
					}
				}
			});
			let own = hwnd(&window).unwrap_or(std::ptr::null_mut());
			shared.fullscreen.store(native::fullscreen_on_primary(own), Ordering::SeqCst);
			let app_handle = app.handle().clone();
			if demo {
				thread::Builder::new().name("halo-demo".to_owned()).spawn(move || {
					for line in std::io::stdin().lines().map_while(Result::ok) {
						if let Some(shared) = app_handle.try_state::<Arc<Shared>>() {
							if line.trim() != "hidden" {
								wake_webview(&app_handle, &shared);
							}
						}
						let _ = app_handle.emit("halo://demo", line.trim().to_owned());
					}
				})?;
				return Ok(());
			}
			let loop_shared = shared.clone();
			thread::Builder::new().name("halo-engine".to_owned()).spawn(move || {
				let ready_shared = loop_shared.clone();
				let _ = cli::run_loop(
					locale::settings().answers,
					move |sender| {
						ready_shared.plugins.start(sender.clone(), locale::language());
						crate::updates::mark_running();
						if let Ok(mut engine) = ready_shared.engine.lock() {
							*engine = Some(sender);
						}
					},
					|engine, now| {
						let snapshot = engine.snapshot(now);
						let surface = engine.presence().surface(loop_shared.fullscreen.load(Ordering::SeqCst), snapshot.blocking > 0 || snapshot.limit_reached);
						let newest = snapshot.sessions.iter().filter_map(|session| session.blocking.as_ref()).filter(|blocking| blocking.answerable).map(|blocking| blocking.id).max().unwrap_or(0);
						if newest > loop_shared.chimed.swap(newest.max(loop_shared.chimed.load(Ordering::SeqCst)), Ordering::SeqCst) && loop_shared.fullscreen.load(Ordering::SeqCst) && locale::settings().game_sound {
							native::chime();
						}
						loop_shared.plugins.sessions_changed(&snapshot);
						for promotion in engine.take_promotions() {
							let _ = app_handle.emit_to(crate::launcher::LABEL, "launcher://promote-offer", promotion);
						}
						if engine.take_pin_toggle() {
							let _ = app_handle.emit("halo://pin", ());
						}
						if engine.take_bar_toggle() {
							let target = app_handle.clone();
							let shared = loop_shared.clone();
							let _ = app_handle.run_on_main_thread(move || crate::launcher::toggle(&target, &shared));
						}
						if engine.take_plugin_reload() {
							if let Some(sender) = loop_shared.engine.lock().ok().and_then(|engine| engine.clone()) {
								loop_shared.plugins.reload(sender, locale::language());
							}
							let _ = app_handle.emit("halo://plugins", ());
						}
						publish(&app_handle, &loop_shared, Payload { snapshot, surface });
					},
				);
			})?;
			Ok(())
		})
		.run(tauri::generate_context!());
	match result {
		Ok(()) => 0,
		Err(error) => {
			eprintln!("[Claude Halo] {error}");
			1
		}
	}
}