use std::fmt::Display;
use std::fs;
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

use halo_core::i18n::{self, Catalog};
use serde::{Deserialize, Serialize};

use crate::platform;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
	pub language: Option<String>,
	pub answers: bool,
	pub quiet_until: i64,
	pub game_follow_only: bool,
	pub game_sound: bool,
	pub answer_modifiers: String,
	pub compact_mode: String,
	pub hold_seconds: u32,
	pub pin_shortcut: String,
	pub launcher_shortcut: String,
	pub terminal: String,
	pub remote_auto: bool,
	pub sounds: bool,
	pub voice_vocabulary: Vec<String>,
	pub voice_engine: String,
	pub voice_correction: String,
	pub remote_confirmed: bool,
	pub update_mode: String,
	pub update_channel: String,
	pub wsl: Vec<WslInstall>,
}

#[cfg(target_os = "macos")]
pub const DEFAULT_SHORTCUT: &str = "Ctrl+Alt+Shift+Space";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_SHORTCUT: &str = "Ctrl+Alt+Space";
#[cfg(target_os = "macos")]
pub const DEFAULT_LAUNCHER_SHORTCUT: &str = "Ctrl+Alt+Space";
#[cfg(not(target_os = "macos"))]
pub const DEFAULT_LAUNCHER_SHORTCUT: &str = "Alt+Space";
pub const DEFAULT_ANSWER_MODIFIERS: &str = "Ctrl+Alt";

impl Settings {
	pub fn voice_engine(&self) -> &str {
		if self.voice_engine == "whisper" {
			"whisper"
		} else {
			"parakeet"
		}
	}

	pub fn voice_correction(&self) -> &str {
		match self.voice_correction.as_str() {
			"auto" => "auto",
			"off" => "off",
			_ => "preview",
		}
	}

	pub fn answer_modifiers(&self) -> &str {
		if self.answer_modifiers.is_empty() {
			DEFAULT_ANSWER_MODIFIERS
		} else {
			&self.answer_modifiers
		}
	}

	pub fn launcher_shortcut(&self) -> &str {
		if self.launcher_shortcut.is_empty() {
			DEFAULT_LAUNCHER_SHORTCUT
		} else {
			&self.launcher_shortcut
		}
	}

	pub fn shortcut(&self) -> &str {
		if self.pin_shortcut.is_empty() {
			DEFAULT_SHORTCUT
		} else {
			&self.pin_shortcut
		}
	}

	pub fn hold_ms(&self) -> i64 {
		if self.hold_seconds == 0 {
			90_000
		} else {
			i64::from(self.hold_seconds.clamp(10, 600)) * 1_000
		}
	}
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WslInstall {
	pub distro: String,
	pub config: String,
}

static CATALOG: OnceLock<RwLock<Catalog>> = OnceLock::new();

fn settings_path() -> PathBuf {
	let root = std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| halo_core::wire::data_dir());
	root.join("ClaudeHalo").join("settings.json")
}

pub fn first_launch() -> bool {
	!settings_path().exists()
}

pub fn settings() -> Settings {
	fs::read_to_string(settings_path()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub fn save(settings: &Settings) -> std::io::Result<()> {
	let path = settings_path();
	if let Some(parent) = path.parent() {
		fs::create_dir_all(parent)?;
	}
	fs::write(path, serde_json::to_string_pretty(settings)?)
}

pub fn resolved(settings: &Settings) -> String {
	let system = platform::system_languages();
	let mut requested: Vec<&str> = settings.language.iter().map(String::as_str).collect();
	requested.extend(system.iter().map(String::as_str));
	i18n::resolve(&requested)
}

fn cell() -> &'static RwLock<Catalog> {
	CATALOG.get_or_init(|| RwLock::new(Catalog::new(&resolved(&settings()))))
}

pub fn language() -> String {
	cell().read().map(|catalog| catalog.language().to_owned()).unwrap_or_else(|_| i18n::FALLBACK.to_owned())
}

pub fn apply(settings: &Settings) -> String {
	let language = resolved(settings);
	if let Ok(mut catalog) = cell().write() {
		*catalog = Catalog::new(&language);
	}
	language
}

pub fn t(key: &str, params: &[(&str, &dyn Display)]) -> String {
	cell().read().map(|catalog| catalog.t(key, params)).unwrap_or_else(|_| key.to_owned())
}

pub fn say(key: &str, params: &[(&str, &dyn Display)]) {
	println!("[Claude Halo] {}", t(key, params));
}

pub fn warn(key: &str, params: &[(&str, &dyn Display)]) {
	eprintln!("[Claude Halo] {}", t(key, params));
}