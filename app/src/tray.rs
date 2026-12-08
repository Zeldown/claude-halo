use std::sync::Arc;

use halo_core::time::now_ms;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};

use crate::gui::{self, Shared};
use crate::launcher;
use crate::locale;
use crate::preferences;

const ID: &str = "halo";

pub fn setup(app: &tauri::App) -> tauri::Result<()> {
	let menu = menu(app.handle())?;
	let mut builder = TrayIconBuilder::with_id(ID).tooltip("Claude Halo").menu(&menu).show_menu_on_left_click(true).on_menu_event(|app, event| choose(app, event.id().as_ref()));
	if let Some(icon) = app.default_window_icon() {
		builder = builder.icon(icon.clone());
	}
	builder.build(app)?;
	Ok(())
}

fn paused() -> bool {
	let until = locale::settings().quiet_until;
	until == -1 || until > now_ms()
}

fn menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
	let shortcut = launcher::active_shortcut(app).replace("Win", "Super");
	let pause = if paused() { ("resume", "tray.resume") } else { ("pause", "tray.pause") };
	Menu::with_items(
		app,
		&[
			&MenuItem::with_id(app, "bar", locale::t("tray.bar", &[]), true, (!shortcut.is_empty()).then_some(shortcut.as_str()))?,
			&PredefinedMenuItem::separator(app)?,
			&MenuItem::with_id(app, pause.0, locale::t(pause.1, &[]), true, None::<&str>)?,
			&MenuItem::with_id(app, "plugins", locale::t("tray.plugins", &[]), true, None::<&str>)?,
			&MenuItem::with_id(app, "settings", locale::t("tray.settings", &[]), true, None::<&str>)?,
			&MenuItem::with_id(app, "updates", locale::t("tray.updates", &[]), true, None::<&str>)?,
			&PredefinedMenuItem::separator(app)?,
			&MenuItem::with_id(app, "quit", locale::t("tray.quit", &[]), true, None::<&str>)?,
		],
	)
}

pub fn refresh(app: &AppHandle) {
	if let (Some(tray), Ok(menu)) = (app.tray_by_id(ID), menu(app)) {
		let _ = tray.set_menu(Some(menu));
	}
}

fn choose(app: &AppHandle, id: &str) {
	match id {
		"bar" => {
			let shared = app.state::<Arc<Shared>>().inner().clone();
			launcher::toggle(app, &shared);
		}
		"pause" => {
			gui::pause_notifications(app, now_ms() + 3_600_000);
		}
		"resume" => {
			gui::pause_notifications(app, 0);
		}
		"plugins" | "updates" => preferences::open_later(app, Some(id)),
		"settings" => preferences::open_later(app, None),
		"quit" => app.exit(0),
		_ => {}
	}
}