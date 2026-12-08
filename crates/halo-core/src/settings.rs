use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Section {
	General,
	Appearance,
	Shortcuts,
	Voice,
	Terminal,
	Remote,
	Updates,
	Plugins,
	About,
}

pub const SECTIONS: [Section; 9] = [
	Section::General,
	Section::Appearance,
	Section::Shortcuts,
	Section::Voice,
	Section::Terminal,
	Section::Remote,
	Section::Updates,
	Section::Plugins,
	Section::About,
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Kind {
	Toggle,
	Choice { options: Vec<Value> },
	Slider { min: u32, max: u32, step: u32, unit: &'static str },
	Shortcut,
	Color { swatches: Vec<Swatch> },
	List { max: usize },
	Text { max: usize },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Swatch {
	pub id: &'static str,
	pub dark: &'static str,
	pub light: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spec {
	pub key: String,
	pub section: Section,
	pub kind: Kind,
	pub default: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
	Unknown,
	Invalid,
	Reserved,
	Conflict(String),
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WslInstall {
	pub distro: String,
	pub config: String,
}

#[cfg(windows)]
const PIN_SHORTCUT: &str = "Ctrl+Alt+Space";
#[cfg(not(windows))]
const PIN_SHORTCUT: &str = "Ctrl+Alt+Shift+Space";
#[cfg(windows)]
const LAUNCHER_SHORTCUT: &str = "Alt+Space";
#[cfg(not(windows))]
const LAUNCHER_SHORTCUT: &str = "Ctrl+Alt+Space";
pub const ANSWER_MODIFIERS: [&str; 3] = ["Ctrl+Alt", "Ctrl+Shift", "Alt+Shift"];
const MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Win"];
pub const RESERVED: [&str; 6] = ["Shift+Win+S", "Ctrl+Win+Q", "Shift+Win+3", "Shift+Win+4", "Shift+Win+5", "Ctrl+Win+F"];

pub fn swatches() -> Vec<Swatch> {
	vec![
		Swatch { id: "indigo", dark: "#7C86F2", light: "#4E59C9" },
		Swatch { id: "blue", dark: "#4C9AFF", light: "#1F63C4" },
		Swatch { id: "teal", dark: "#3CB8A6", light: "#0F7063" },
		Swatch { id: "green", dark: "#4CB782", light: "#1F7A50" },
		Swatch { id: "amber", dark: "#F2B84B", light: "#8A5A00" },
		Swatch { id: "pink", dark: "#EC7FAE", light: "#B3346C" },
	]
}

fn choice(options: &[&str]) -> Kind {
	Kind::Choice { options: options.iter().map(|option| Value::from(*option)).collect() }
}

fn dynamic() -> Kind {
	Kind::Choice { options: Vec::new() }
}

fn camel(field: &str) -> String {
	let mut result = String::new();
	let mut upper = false;
	for character in field.chars() {
		if character == '_' {
			upper = true;
		} else if upper {
			result.push(character.to_ascii_uppercase());
			upper = false;
		} else {
			result.push(character);
		}
	}
	result
}

macro_rules! settings {
	(internal { $($internal:ident: $internal_type:ty = $internal_default:expr;)* } $($field:ident: $type:ty = $default:expr => $section:ident $kind:expr;)*) => {
		#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
		#[serde(default, rename_all = "camelCase")]
		pub struct Settings {
			$(pub $field: $type,)*
			$(pub $internal: $internal_type,)*
		}

		impl Default for Settings {
			fn default() -> Self {
				Self { $($field: $default,)* $($internal: $internal_default,)* }
			}
		}

		pub fn specs() -> &'static [Spec] {
			static SPECS: OnceLock<Vec<Spec>> = OnceLock::new();
			SPECS.get_or_init(|| vec![$(Spec { key: camel(stringify!($field)), section: Section::$section, kind: $kind, default: serde_json::to_value::<$type>($default).unwrap_or(Value::Null) },)*])
		}
	};
}

settings! {
	internal {
		quiet_until: i64 = 0;
		remote_confirmed: bool = false;
		wsl: Vec<WslInstall> = Vec::new();
	}
	language: Option<String> = None => General dynamic();
	startup: bool = true => General Kind::Toggle;
	answers: bool = true => General Kind::Toggle;
	hold_seconds: u32 = 90 => General Kind::Slider { min: 10, max: 600, step: 10, unit: "seconds" };
	game_follow_only: bool = false => General Kind::Toggle;
	game_sound: bool = false => General Kind::Toggle;
	sounds: bool = false => General Kind::Toggle;
	theme: String = "system".to_owned() => Appearance choice(&["system", "dark", "light"]);
	accent: String = "#7C86F2".to_owned() => Appearance Kind::Color { swatches: swatches() };
	bar_background: String = "opaque".to_owned() => Appearance choice(&["opaque", "translucent"]);
	compact_mode: String = "auto".to_owned() => Appearance choice(&["detailed", "auto", "hidden"]);
	launcher_shortcut: String = LAUNCHER_SHORTCUT.to_owned() => Shortcuts Kind::Shortcut;
	pin_shortcut: String = PIN_SHORTCUT.to_owned() => Shortcuts Kind::Shortcut;
	dictate_shortcut: String = "Ctrl+Alt+D".to_owned() => Shortcuts Kind::Shortcut;
	read_shortcut: String = "Ctrl+Alt+L".to_owned() => Shortcuts Kind::Shortcut;
	answer_modifiers: String = ANSWER_MODIFIERS[0].to_owned() => Shortcuts choice(&ANSWER_MODIFIERS);
	voice_engine: String = "parakeet".to_owned() => Voice choice(&["parakeet", "whisper"]);
	voice_correction: String = "preview".to_owned() => Voice choice(&["preview", "auto", "off"]);
	voice_vocabulary: Vec<String> = Vec::new() => Voice Kind::List { max: 200 };
	terminal: String = String::new() => Terminal dynamic();
	claude_path: String = String::new() => Terminal Kind::Text { max: 400 };
	remote_auto: bool = false => Remote Kind::Toggle;
	update_mode: String = "auto".to_owned() => Updates choice(&["auto", "manual"]);
	update_channel: String = "stable".to_owned() => Updates choice(&["stable", "beta"]);
	plugin_developer: bool = false => Plugins Kind::Toggle;
}

pub fn spec(key: &str) -> Option<&'static Spec> {
	specs().iter().find(|spec| spec.key == key)
}

pub fn shortcut(text: &str) -> Option<String> {
	let mut modifiers = [false; 4];
	let mut key = None;
	for part in text.split('+').map(str::trim) {
		let lower = part.to_ascii_lowercase();
		match lower.as_str() {
			"ctrl" | "control" => modifiers[0] = true,
			"alt" | "option" => modifiers[1] = true,
			"shift" => modifiers[2] = true,
			"win" | "cmd" | "super" | "meta" => modifiers[3] = true,
			"space" => key = Some("Space".to_owned()),
			name if name.len() == 1 && name.chars().all(|character| character.is_ascii_alphanumeric()) => key = Some(name.to_ascii_uppercase()),
			name if name.starts_with('f') && name[1..].parse::<u32>().is_ok_and(|number| (1..=24).contains(&number)) => key = Some(name.to_ascii_uppercase()),
			_ => return None,
		}
	}
	let held: Vec<&str> = MODIFIERS.iter().zip(modifiers).filter(|(_, held)| *held).map(|(name, _)| *name).collect();
	if held.is_empty() || held == ["Shift"] {
		return None;
	}
	Some(held.into_iter().map(str::to_owned).chain(key).collect::<Vec<_>>().join("+")).filter(|combo| combo.split('+').count() > held_count(combo))
}

fn held_count(combo: &str) -> usize {
	combo.split('+').filter(|part| MODIFIERS.contains(part)).count()
}

pub fn reserved(combo: &str) -> bool {
	let Some(combo) = shortcut(combo) else {
		return true;
	};
	let key = combo.rsplit('+').next().unwrap_or_default();
	let function = key.starts_with('F') && key.len() > 1 && key[1..].parse::<u32>().is_ok_and(|number| number >= 13);
	(held_count(&combo) < 2 && combo != "Alt+Space" && !function) || RESERVED.contains(&combo.as_str())
}

impl Settings {
	pub fn load(text: &str) -> Settings {
		let mut settings: Settings = serde_json::from_str(text).unwrap_or_default();
		settings.normalize();
		settings
	}

	pub fn normalize(&mut self) {
		let mut map = self.values();
		for spec in specs() {
			let current = map.get(&spec.key).cloned().unwrap_or(Value::Null);
			let valid = match &spec.kind {
				Kind::Choice { options } if options.is_empty() => Some(current),
				Kind::Shortcut => current.as_str().and_then(shortcut).map(Value::from),
				_ => validate(&spec.kind, current, None),
			};
			map.insert(spec.key.clone(), valid.unwrap_or_else(|| spec.default.clone()));
		}
		if let Ok(settings) = serde_json::from_value(Value::Object(map)) {
			*self = settings;
		}
	}

	pub fn values(&self) -> Map<String, Value> {
		match serde_json::to_value(self) {
			Ok(Value::Object(map)) => map,
			_ => Map::new(),
		}
	}

	pub fn get(&self, key: &str) -> Option<Value> {
		spec(key)?;
		self.values().get(key).cloned()
	}

	pub fn set(&mut self, key: &str, value: Value, allowed: Option<&[Value]>) -> Result<(), Refusal> {
		let spec = spec(key).ok_or(Refusal::Unknown)?;
		let value = validate(&spec.kind, value, allowed).ok_or(Refusal::Invalid)?;
		if spec.kind == Kind::Shortcut {
			let combo = value.as_str().unwrap_or_default();
			if reserved(combo) {
				return Err(Refusal::Reserved);
			}
			if let Some(other) = self.conflict(key, combo, &self.answer_modifiers) {
				return Err(Refusal::Conflict(other));
			}
		}
		if key == "answerModifiers" {
			let modifiers = value.as_str().unwrap_or_default().to_owned();
			if let Some(other) = specs().iter().filter(|spec| spec.kind == Kind::Shortcut).find(|spec| answer_key(self.get(&spec.key).and_then(|value| value.as_str().map(str::to_owned)).as_deref().unwrap_or_default(), &modifiers)) {
				return Err(Refusal::Conflict(other.key.clone()));
			}
		}
		let mut map = self.values();
		map.insert(key.to_owned(), value);
		*self = serde_json::from_value(Value::Object(map)).map_err(|_| Refusal::Invalid)?;
		Ok(())
	}

	pub fn reset(&mut self, key: &str) -> Result<(), Refusal> {
		let spec = spec(key).ok_or(Refusal::Unknown)?;
		let mut map = self.values();
		map.insert(key.to_owned(), spec.default.clone());
		*self = serde_json::from_value(Value::Object(map)).map_err(|_| Refusal::Invalid)?;
		Ok(())
	}

	pub fn reset_all(&mut self) {
		let mut fresh = Settings { quiet_until: self.quiet_until, remote_confirmed: self.remote_confirmed, wsl: self.wsl.clone(), ..Settings::default() };
		std::mem::swap(self, &mut fresh);
	}

	pub fn changed(&self) -> Vec<String> {
		let values = self.values();
		specs().iter().filter(|spec| values.get(&spec.key) != Some(&spec.default)).map(|spec| spec.key.clone()).collect()
	}

	pub fn conflict(&self, key: &str, combo: &str, modifiers: &str) -> Option<String> {
		let combo = shortcut(combo)?;
		let taken = specs().iter().filter(|spec| spec.kind == Kind::Shortcut && spec.key != key).find(|spec| self.get(&spec.key).and_then(|value| value.as_str().and_then(shortcut)).as_deref() == Some(combo.as_str()));
		match taken {
			Some(spec) => Some(spec.key.clone()),
			None => answer_key(&combo, modifiers).then(|| "answerModifiers".to_owned()),
		}
	}

	pub fn voice_engine(&self) -> &str {
		&self.voice_engine
	}

	pub fn voice_correction(&self) -> &str {
		&self.voice_correction
	}

	pub fn answer_modifiers(&self) -> &str {
		&self.answer_modifiers
	}

	pub fn launcher_shortcut(&self) -> &str {
		&self.launcher_shortcut
	}

	pub fn shortcut(&self) -> &str {
		&self.pin_shortcut
	}

	pub fn hold_ms(&self) -> i64 {
		i64::from(self.hold_seconds) * 1_000
	}
}

fn answer_key(combo: &str, modifiers: &str) -> bool {
	let (Some(combo), Some(answers)) = (shortcut(combo), shortcut(&format!("{modifiers}+1"))) else {
		return false;
	};
	let (held, key) = combo.rsplit_once('+').unwrap_or_default();
	key.len() == 1 && key.chars().all(|character| ('1'..='9').contains(&character)) && answers.rsplit_once('+').is_some_and(|(wanted, _)| wanted == held)
}

fn validate(kind: &Kind, value: Value, allowed: Option<&[Value]>) -> Option<Value> {
	match kind {
		Kind::Toggle => value.is_boolean().then_some(value),
		Kind::Choice { options } if options.is_empty() => allowed.map_or(value.is_string() || value.is_null(), |allowed| allowed.contains(&value)).then_some(value),
		Kind::Choice { options } => options.contains(&value).then_some(value),
		Kind::Slider { min, max, step, .. } => {
			let number = value.as_f64()?;
			let snapped = ((number - f64::from(*min)) / f64::from(*step)).round() * f64::from(*step) + f64::from(*min);
			(number >= f64::from(*min) && number <= f64::from(*max)).then(|| Value::from(snapped as u32))
		}
		Kind::Shortcut => value.as_str().and_then(shortcut).map(Value::from),
		Kind::Color { .. } => value.as_str().filter(|text| text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|character| character.is_ascii_hexdigit())).map(|text| Value::from(text.to_ascii_uppercase())),
		Kind::List { max } => {
			let items: Vec<String> = match &value {
				Value::String(text) => text.split([',', '\n']).map(str::to_owned).collect(),
				Value::Array(items) => items.iter().map(|item| item.as_str().map(str::to_owned)).collect::<Option<_>>()?,
				_ => return None,
			};
			let mut unique: Vec<String> = Vec::new();
			for item in items.iter().map(|item| item.trim()).filter(|item| !item.is_empty()) {
				let item: String = item.chars().take(64).collect();
				if !unique.iter().any(|known| known.eq_ignore_ascii_case(&item)) {
					unique.push(item);
				}
			}
			unique.truncate(*max);
			Some(json!(unique))
		}
		Kind::Text { max } => value.as_str().map(|text| Value::from(text.trim().chars().take(*max).collect::<String>())),
	}
}

pub fn schema() -> Value {
	let mut properties = Map::new();
	for spec in specs() {
		let mut property = match &spec.kind {
			Kind::Toggle => json!({ "type": "boolean" }),
			Kind::Choice { options } if options.is_empty() => json!({ "type": ["string", "null"] }),
			Kind::Choice { options } => json!({ "enum": options }),
			Kind::Slider { min, max, step, .. } => json!({ "type": "integer", "minimum": min, "maximum": max, "multipleOf": step }),
			Kind::Shortcut => json!({ "type": "string", "pattern": "^((Ctrl|Alt|Shift|Win)\\+)+([A-Z0-9]|F[0-9]{1,2}|Space)$" }),
			Kind::Color { .. } => json!({ "type": "string", "pattern": "^#[0-9A-Fa-f]{6}$" }),
			Kind::List { max } => json!({ "type": "array", "items": { "type": "string", "maxLength": 64 }, "maxItems": max }),
			Kind::Text { max } => json!({ "type": "string", "maxLength": max }),
		};
		property["default"] = spec.default.clone();
		property["x-section"] = serde_json::to_value(spec.section).unwrap_or(Value::Null);
		properties.insert(spec.key.clone(), property);
	}
	properties.insert("quietUntil".to_owned(), json!({ "type": "integer" }));
	properties.insert("remoteConfirmed".to_owned(), json!({ "type": "boolean" }));
	properties.insert("wsl".to_owned(), json!({ "type": "array", "items": { "type": "object", "properties": { "distro": { "type": "string" }, "config": { "type": "string" } } } }));
	json!({
		"$schema": "https://json-schema.org/draft/2020-12/schema",
		"$id": "https://github.com/Zeldown/claude-halo/blob/main/docs/settings.schema.json",
		"title": "Claude Halo settings",
		"type": "object",
		"properties": properties,
		"additionalProperties": false
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn legacy_files_are_read_with_sensible_defaults() {
		let settings = Settings::load(r#"{"answers":false,"compactMode":"","holdSeconds":0,"pinShortcut":"","updateChannel":"","voiceEngine":"whisper","terminal":"wt"}"#);
		assert!(!settings.answers);
		assert_eq!(settings.compact_mode, "auto");
		assert_eq!(settings.hold_seconds, 90);
		assert_eq!(settings.pin_shortcut, PIN_SHORTCUT);
		assert_eq!(settings.update_channel, "stable");
		assert_eq!(settings.voice_engine, "whisper");
		assert_eq!(settings.terminal, "wt");
		assert_eq!(settings.accent, "#7C86F2");
		assert_eq!(Settings::load("not json"), Settings::default());
	}

	#[test]
	fn every_setting_is_validated_by_its_type() {
		let mut settings = Settings::default();
		assert_eq!(settings.set("answers", json!("yes"), None), Err(Refusal::Invalid));
		assert_eq!(settings.set("compactMode", json!("tiny"), None), Err(Refusal::Invalid));
		assert_eq!(settings.set("holdSeconds", json!(5000), None), Err(Refusal::Invalid));
		assert_eq!(settings.set("holdSeconds", json!(123), None), Ok(()));
		assert_eq!(settings.hold_seconds, 120);
		assert_eq!(settings.set("accent", json!("#12abef"), None), Ok(()));
		assert_eq!(settings.accent, "#12ABEF");
		assert_eq!(settings.set("accent", json!("blue"), None), Err(Refusal::Invalid));
		assert_eq!(settings.set("voiceVocabulary", json!("Tauri, tauri,  serde ,"), None), Ok(()));
		assert_eq!(settings.voice_vocabulary, ["Tauri", "serde"]);
		assert_eq!(settings.set("claudePath", json!("  C:/bin/claude.exe "), None), Ok(()));
		assert_eq!(settings.claude_path, "C:/bin/claude.exe");
		assert_eq!(settings.set("terminal", json!("cmd"), Some(&[json!(""), json!("wt")])), Err(Refusal::Invalid));
		assert_eq!(settings.set("language", Value::Null, Some(&[Value::Null, json!("fr")])), Ok(()));
		assert_eq!(settings.set("quietUntil", json!(1), None), Err(Refusal::Unknown));
	}

	#[test]
	fn shortcuts_are_normalized_and_conflicts_found() {
		assert_eq!(shortcut("alt+ctrl+d").as_deref(), Some("Ctrl+Alt+D"));
		assert_eq!(shortcut("Shift+A"), None);
		assert_eq!(shortcut("Ctrl+Alt"), None);
		assert!(reserved("Ctrl+C"));
		assert!(reserved("Win+Shift+S"));
		assert!(!reserved("Alt+Space"));
		assert!(!reserved("Ctrl+Alt+K"));
		let mut settings = Settings::default();
		assert_eq!(settings.set("readShortcut", json!("Ctrl+Alt+D"), None), Err(Refusal::Conflict("dictateShortcut".to_owned())));
		assert_eq!(settings.set("readShortcut", json!("Ctrl+V"), None), Err(Refusal::Reserved));
		assert_eq!(settings.set("readShortcut", json!("Ctrl+Alt+3"), None), Err(Refusal::Conflict("answerModifiers".to_owned())));
		assert_eq!(settings.set("readShortcut", json!("ctrl+shift+3"), None), Ok(()));
		assert_eq!(settings.set("answerModifiers", json!("Ctrl+Shift"), None), Err(Refusal::Conflict("readShortcut".to_owned())));
		assert_eq!(settings.set("readShortcut", json!("Ctrl+Alt+R"), None), Ok(()));
		assert_eq!(settings.read_shortcut, "Ctrl+Alt+R");
	}

	#[test]
	fn resets_keep_the_internal_state() {
		let mut settings = Settings { quiet_until: 42, remote_confirmed: true, theme: "light".to_owned(), sounds: true, ..Settings::default() };
		assert_eq!(settings.changed(), ["sounds", "theme"]);
		settings.reset("theme").unwrap();
		assert_eq!(settings.theme, "system");
		settings.reset_all();
		assert!(settings.changed().is_empty());
		assert_eq!(settings.quiet_until, 42);
		assert!(settings.remote_confirmed);
	}

	#[cfg(windows)]
	#[test]
	fn the_published_schema_matches_the_model() {
		let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/settings.schema.json");
		let generated = serde_json::to_string_pretty(&schema()).unwrap().replace("  ", "\t");
		if std::env::var_os("HALO_WRITE_SCHEMA").is_some() {
			std::fs::write(&path, &generated).unwrap();
		}
		assert_eq!(std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n"), generated, "run the tests with HALO_WRITE_SCHEMA=1");
	}
}