use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::model::Urgency;

pub const API_VERSION: u32 = 1;
pub const MANIFEST_FILE: &str = "halo-plugin.json";
pub const DEFAULT_MEMORY_MB: u32 = 64;
pub const MAX_MEMORY_MB: u32 = 256;
pub const MAX_ITEMS: usize = 16;
pub const MAX_ROWS: usize = 8;
pub const MAX_ACTIONS: usize = 3;
pub const MAX_TEXT: usize = 160;

pub const ICONS: [&str; 11] = ["spinner", "check", "question", "warn", "shield", "chat", "plan", "pause", "dot", "download", "clock"];
pub const TONES: [&str; 5] = ["neutral", "accent", "success", "warning", "danger"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
	pub command: String,
	#[serde(default)]
	pub args: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Permissions {
	pub network: Vec<String>,
	pub read: Vec<String>,
	pub exec: Vec<String>,
	pub sessions: Option<String>,
	pub memory_mb: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
	pub api: u32,
	pub id: String,
	pub name: String,
	pub version: String,
	pub entry: Entry,
	#[serde(default)]
	pub description: Option<String>,
	#[serde(default)]
	pub permissions: Permissions,
	#[serde(default = "default_urgency")]
	pub max_urgency: Urgency,
	#[serde(default = "default_priority")]
	pub priority: i32,
	#[serde(default)]
	pub locales: BTreeMap<String, String>,
}

fn default_urgency() -> Urgency {
	Urgency::Working
}

fn default_priority() -> i32 {
	50
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
	Unreadable(String),
	UnsupportedApi(u32),
	InvalidId(String),
	InvalidVersion(String),
	EntryOutsidePlugin(String),
	InvalidHost(String),
	InvalidPath(String),
	InvalidCommand(String),
	MemoryTooHigh(u32),
	InvalidLocale(String),
}

impl Manifest {
	pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
		let manifest: Manifest = serde_json::from_str(text).map_err(|error| ManifestError::Unreadable(error.to_string()))?;
		manifest.validate()?;
		Ok(manifest)
	}

	pub fn validate(&self) -> Result<(), ManifestError> {
		if self.api != API_VERSION {
			return Err(ManifestError::UnsupportedApi(self.api));
		}
		let segments: Vec<&str> = self.id.split('.').collect();
		let valid_segment = |segment: &&str| !segment.is_empty() && segment.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-');
		if segments.len() < 2 || !segments.iter().all(valid_segment) || self.id.len() > 64 {
			return Err(ManifestError::InvalidId(self.id.clone()));
		}
		let numbers: Vec<&str> = self.version.split(['.', '-', '+']).take(3).collect();
		if numbers.len() < 3 || !numbers.iter().all(|part| !part.is_empty() && part.chars().all(|character| character.is_ascii_digit())) {
			return Err(ManifestError::InvalidVersion(self.version.clone()));
		}
		if !is_relative_inside(&self.entry.command) {
			return Err(ManifestError::EntryOutsidePlugin(self.entry.command.clone()));
		}
		for host in &self.permissions.network {
			let bare = host.strip_prefix("*.").unwrap_or(host);
			if bare.is_empty() || bare.contains(['/', ':', '*', ' ']) || !bare.contains('.') {
				return Err(ManifestError::InvalidHost(host.clone()));
			}
		}
		for pattern in &self.permissions.read {
			if pattern.trim().is_empty() || pattern.contains("..") {
				return Err(ManifestError::InvalidPath(pattern.clone()));
			}
		}
		for command in &self.permissions.exec {
			if command.is_empty() || command.contains(['/', '\\', ' ', '&', '|', ';', '<', '>']) {
				return Err(ManifestError::InvalidCommand(command.clone()));
			}
		}
		if let Some(memory) = self.permissions.memory_mb {
			if memory > MAX_MEMORY_MB {
				return Err(ManifestError::MemoryTooHigh(memory));
			}
		}
		for (language, path) in &self.locales {
			if language.is_empty() || !is_relative_inside(path) || !path.ends_with(".json") {
				return Err(ManifestError::InvalidLocale(language.clone()));
			}
		}
		Ok(())
	}

	pub fn memory_mb(&self) -> u32 {
		self.permissions.memory_mb.unwrap_or(DEFAULT_MEMORY_MB).min(MAX_MEMORY_MB)
	}

	pub fn reads_sessions(&self) -> bool {
		self.permissions.sessions.as_deref() == Some("read")
	}

	pub fn widens(&self, previous: &Permissions, previous_urgency: Urgency) -> bool {
		let more = |now: &[String], before: &[String]| now.iter().any(|value| !before.contains(value));
		more(&self.permissions.network, &previous.network)
			|| more(&self.permissions.read, &previous.read)
			|| more(&self.permissions.exec, &previous.exec)
			|| self.reads_sessions() && previous.sessions.as_deref() != Some("read")
			|| self.memory_mb() > previous.memory_mb.unwrap_or(DEFAULT_MEMORY_MB)
			|| self.max_urgency < previous_urgency
	}
}

fn is_relative_inside(path: &str) -> bool {
	let candidate = Path::new(path);
	!path.is_empty() && !path.contains(':') && !path.starts_with('\\') && !candidate.is_absolute() && candidate.components().all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}

pub fn host_allowed(permissions: &Permissions, url: &str) -> bool {
	let Some(rest) = url.strip_prefix("https://") else {
		return false;
	};
	let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
	if authority.contains('@') {
		return false;
	}
	let host = authority.split(':').next().unwrap_or("").to_ascii_lowercase();
	permissions.network.iter().any(|allowed| match allowed.strip_prefix("*.") {
		Some(domain) => host.ends_with(&format!(".{domain}")),
		None => host == allowed.to_ascii_lowercase(),
	})
}

pub fn expand_home(pattern: &str, home: &Path) -> String {
	let expanded = match pattern.strip_prefix("~") {
		Some(rest) => format!("{}{}", home.display(), rest),
		None => pattern.to_owned(),
	};
	expanded.replace('\\', "/")
}

pub fn glob_match(pattern: &str, path: &str) -> bool {
	fn walk(pattern: &[&str], path: &[&str]) -> bool {
		match (pattern.first(), path.first()) {
			(None, None) => true,
			(Some(&"**"), _) => walk(&pattern[1..], path) || (!path.is_empty() && walk(pattern, &path[1..])),
			(Some(segment), Some(part)) => segment_match(segment, part) && walk(&pattern[1..], &path[1..]),
			_ => false,
		}
	}
	fn segment_match(pattern: &str, text: &str) -> bool {
		match pattern.split_once('*') {
			None => pattern.eq_ignore_ascii_case(text),
			Some((prefix, rest)) => {
				let lower = text.to_ascii_lowercase();
				lower.starts_with(&prefix.to_ascii_lowercase()) && (0..=text.len() - prefix.len()).any(|start| text.is_char_boundary(prefix.len() + start) && segment_match(rest, &text[prefix.len() + start..]))
			}
		}
	}
	let pattern = pattern.replace('\\', "/");
	let path = path.replace('\\', "/");
	let pattern_parts: Vec<&str> = pattern.split('/').filter(|part| !part.is_empty()).collect();
	let path_parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
	if path_parts.contains(&"..") {
		return false;
	}
	walk(&pattern_parts, &path_parts)
}

pub fn read_allowed(permissions: &Permissions, path: &Path, home: &Path) -> bool {
	let text = path.display().to_string();
	permissions.read.iter().any(|pattern| glob_match(&expand_home(pattern, home), &text))
}

pub fn exec_allowed(permissions: &Permissions, command: &str) -> bool {
	permissions.exec.iter().any(|allowed| allowed.eq_ignore_ascii_case(command))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Text {
	Plain(String),
	Key {
		key: String,
		#[serde(default)]
		params: BTreeMap<String, Value>,
	},
}

impl Default for Text {
	fn default() -> Text {
		Text::Plain(String::new())
	}
}

impl Text {
	fn clipped(self, max: usize) -> Option<Text> {
		match self {
			Text::Plain(text) => Some(Text::Plain(crate::question::ellipsis(&text, max))),
			Text::Key { key, params } if !key.is_empty() && key.len() <= 128 => Some(Text::Key {
				key,
				params: params.into_iter().filter(|(_, value)| value.is_string() || value.is_number()).map(|(name, value)| match value {
					Value::String(text) => (name, Value::String(crate::question::ellipsis(&text, max))),
					other => (name, other),
				}).collect(),
			}),
			Text::Key { .. } => None,
		}
	}
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Action {
	pub id: String,
	pub label: Text,
	#[serde(default = "default_style")]
	pub style: String,
}

fn default_style() -> String {
	"secondary".to_owned()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
	#[serde(default)]
	pub icon: Option<String>,
	#[serde(default)]
	pub tone: Option<String>,
	pub title: Text,
	#[serde(default)]
	pub meta: Option<Text>,
	#[serde(default)]
	pub at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
	pub id: String,
	pub template: String,
	#[serde(default = "default_item_urgency")]
	pub urgency: Urgency,
	#[serde(default)]
	pub icon: Option<String>,
	#[serde(default)]
	pub tone: Option<String>,
	#[serde(default)]
	pub title: Text,
	#[serde(default)]
	pub meta: Option<Text>,
	#[serde(default)]
	pub message: Option<Text>,
	#[serde(default)]
	pub value: Option<f64>,
	#[serde(default)]
	pub eta: Option<i64>,
	#[serde(default)]
	pub at: Option<i64>,
	#[serde(default)]
	pub rows: Vec<Row>,
	#[serde(default)]
	pub actions: Vec<Action>,
}

fn default_item_urgency() -> Urgency {
	Urgency::Idle
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginItem {
	pub plugin: String,
	pub plugin_name: String,
	pub priority: i32,
	#[serde(flatten)]
	pub item: Item,
}

fn known(value: Option<String>, allowed: &[&str]) -> Option<String> {
	value.filter(|value| allowed.contains(&value.as_str()))
}

pub fn sanitize(manifest: &Manifest, item: Item) -> Option<Item> {
	if !["status", "progress", "list", "alert", "metric"].contains(&item.template.as_str()) || item.id.is_empty() || item.id.len() > 64 {
		return None;
	}
	let urgency = if item.urgency < manifest.max_urgency { manifest.max_urgency } else { item.urgency };
	Some(Item {
		id: item.id,
		template: item.template,
		urgency,
		icon: known(item.icon, &ICONS),
		tone: known(item.tone, &TONES),
		title: item.title.clipped(MAX_TEXT)?,
		meta: item.meta.and_then(|text| text.clipped(MAX_TEXT)),
		message: item.message.and_then(|text| text.clipped(MAX_TEXT * 2)),
		value: item.value.map(|value| if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 }),
		eta: item.eta,
		at: item.at,
		rows: item
			.rows
			.into_iter()
			.take(MAX_ROWS)
			.filter_map(|row| Some(Row { icon: known(row.icon, &ICONS), tone: known(row.tone, &TONES), title: row.title.clipped(MAX_TEXT)?, meta: row.meta.and_then(|text| text.clipped(MAX_TEXT)), at: row.at }))
			.collect(),
		actions: item
			.actions
			.into_iter()
			.filter(|action| !action.id.is_empty() && action.id.len() <= 64)
			.take(MAX_ACTIONS)
			.filter_map(|action| {
				Some(Action {
					id: action.id,
					label: action.label.clipped(32)?,
					style: if ["primary", "secondary", "ghost"].contains(&action.style.as_str()) { action.style } else { default_style() },
				})
			})
			.collect(),
	})
}

pub fn sanitize_all(manifest: &Manifest, items: Vec<Item>) -> Vec<Item> {
	let mut seen: Vec<String> = Vec::new();
	items
		.into_iter()
		.filter_map(|item| sanitize(manifest, item))
		.filter(|item| {
			let fresh = !seen.contains(&item.id);
			seen.push(item.id.clone());
			fresh
		})
		.take(MAX_ITEMS)
		.collect()
}

pub fn request(id: u64, method: &str, params: Value) -> Value {
	json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

pub fn notification(method: &str, params: Value) -> Value {
	json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

pub fn result(id: &Value, value: Value) -> Value {
	json!({ "jsonrpc": "2.0", "id": id, "result": value })
}

pub fn error(id: &Value, code: i64, message: &str) -> Value {
	json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

pub const ERROR_DENIED: i64 = -32001;
pub const ERROR_INVALID: i64 = -32602;
pub const ERROR_UNKNOWN_METHOD: i64 = -32601;
pub const ERROR_FAILED: i64 = -32002;

pub fn plugins_dir(data: &Path) -> PathBuf {
	data.join("plugins")
}

#[cfg(test)]
mod tests {
	use super::{exec_allowed, glob_match, host_allowed, read_allowed, sanitize, sanitize_all, Item, Manifest, ManifestError, Permissions, MAX_ITEMS};
	use crate::model::Urgency;
	use serde_json::json;
	use std::path::Path;

	const MANIFEST: &str = r#"{
		"api": 1,
		"id": "dev.example.tasks",
		"name": "Tasks",
		"version": "1.2.0",
		"entry": { "command": "bin/tasks.exe", "args": ["--quiet"] },
		"permissions": { "network": ["api.example.com", "*.example.org"], "read": ["~/.tasks/**/*.json"], "exec": ["git"], "sessions": "read" },
		"maxUrgency": "problem",
		"priority": 70,
		"locales": { "en": "locales/en.json", "fr": "locales/fr.json" }
	}"#;

	fn manifest() -> Manifest {
		Manifest::parse(MANIFEST).unwrap()
	}

	#[test]
	fn parses_a_complete_manifest() {
		let manifest = manifest();
		assert_eq!(manifest.entry.args, ["--quiet"]);
		assert_eq!(manifest.max_urgency, Urgency::Problem);
		assert_eq!(manifest.memory_mb(), 64);
		assert!(manifest.reads_sessions());
	}

	#[test]
	fn minimal_manifest_gets_safe_defaults() {
		let manifest = Manifest::parse(r#"{ "api": 1, "id": "dev.example.min", "name": "Min", "version": "0.1.0", "entry": { "command": "min.exe" } }"#).unwrap();
		assert_eq!(manifest.max_urgency, Urgency::Working);
		assert_eq!(manifest.priority, 50);
		assert!(manifest.permissions.network.is_empty());
	}

	#[test]
	fn rejects_unsafe_manifests() {
		let base = |patch: serde_json::Value| {
			let mut value: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
			for (key, item) in patch.as_object().unwrap() {
				value[key] = item.clone();
			}
			Manifest::parse(&value.to_string())
		};
		assert_eq!(base(json!({ "api": 2 })), Err(ManifestError::UnsupportedApi(2)));
		assert!(matches!(base(json!({ "id": "Tasks" })), Err(ManifestError::InvalidId(_))));
		assert!(matches!(base(json!({ "version": "one" })), Err(ManifestError::InvalidVersion(_))));
		assert!(matches!(base(json!({ "entry": { "command": "../evil.exe" } })), Err(ManifestError::EntryOutsidePlugin(_))));
		assert!(matches!(base(json!({ "entry": { "command": "C:/Windows/cmd.exe" } })), Err(ManifestError::EntryOutsidePlugin(_))));
		assert!(matches!(base(json!({ "permissions": { "network": ["*"] } })), Err(ManifestError::InvalidHost(_))));
		assert!(matches!(base(json!({ "permissions": { "exec": ["cmd /c del"] } })), Err(ManifestError::InvalidCommand(_))));
		assert!(matches!(base(json!({ "permissions": { "memoryMb": 4096 } })), Err(ManifestError::MemoryTooHigh(4096))));
		assert!(matches!(base(json!({ "locales": { "en": "../x.json" } })), Err(ManifestError::InvalidLocale(_))));
	}

	#[test]
	fn network_is_limited_to_declared_https_hosts() {
		let permissions = manifest().permissions;
		assert!(host_allowed(&permissions, "https://api.example.com/v1/tasks"));
		assert!(host_allowed(&permissions, "https://eu.example.org:8443/x"));
		assert!(!host_allowed(&permissions, "https://example.org/"));
		assert!(!host_allowed(&permissions, "http://api.example.com/"));
		assert!(!host_allowed(&permissions, "https://api.example.com.evil.net/"));
		assert!(!host_allowed(&permissions, "https://api.example.com@evil.net/"));
	}

	#[test]
	fn reads_follow_the_declared_globs() {
		let permissions = manifest().permissions;
		let home = Path::new("C:/Users/dev");
		assert!(read_allowed(&permissions, Path::new("C:/Users/dev/.tasks/a/b/today.json"), home));
		assert!(read_allowed(&permissions, Path::new("C:\\Users\\dev\\.tasks\\today.json"), home));
		assert!(!read_allowed(&permissions, Path::new("C:/Users/dev/.tasks/../.ssh/id.json"), home));
		assert!(!read_allowed(&permissions, Path::new("C:/Users/dev/.ssh/key"), home));
		assert!(glob_match("C:/a/*.log", "C:/a/x.log"));
		assert!(!glob_match("C:/a/*.log", "C:/a/b/x.log"));
	}

	#[test]
	fn exec_is_limited_to_declared_commands() {
		let permissions = Permissions { exec: vec!["git".to_owned()], ..Permissions::default() };
		assert!(exec_allowed(&permissions, "git"));
		assert!(!exec_allowed(&permissions, "powershell"));
	}

	#[test]
	fn items_are_clamped_to_the_templates() {
		let manifest = manifest();
		let item: Item = serde_json::from_value(json!({
			"id": "build", "template": "progress", "urgency": "blocking", "icon": "rocket", "tone": "danger",
			"title": "x".repeat(400), "value": 1.7,
			"actions": [{ "id": "a", "label": "Open", "style": "fancy" }, { "id": "b", "label": "B" }, { "id": "c", "label": "C" }, { "id": "d", "label": "D" }]
		}))
		.unwrap();
		let clean = sanitize(&manifest, item).unwrap();
		assert_eq!(clean.urgency, Urgency::Problem);
		assert_eq!(clean.icon, None);
		assert_eq!(clean.tone.as_deref(), Some("danger"));
		assert!(matches!(&clean.title, super::Text::Plain(text) if text.chars().count() == 160));
		assert_eq!(clean.value, Some(1.0));
		assert_eq!(clean.actions.len(), 3);
		assert_eq!(clean.actions[0].style, "secondary");
		let html: Item = serde_json::from_value(json!({ "id": "x", "template": "html", "title": "<b>" })).unwrap();
		assert!(sanitize(&manifest, html).is_none());
	}

	#[test]
	fn texts_can_reference_the_plugin_locales() {
		let item: Item = serde_json::from_value(json!({ "id": "b", "template": "status", "title": { "key": "build.running", "params": { "count": 3, "bad": [1] } } })).unwrap();
		let clean = sanitize(&manifest(), item).unwrap();
		assert_eq!(serde_json::to_value(&clean.title).unwrap(), json!({ "key": "build.running", "params": { "count": 3 } }));
	}

	#[test]
	fn item_lists_are_deduplicated_and_capped() {
		let manifest = manifest();
		let items: Vec<Item> = (0..40).map(|index| serde_json::from_value(json!({ "id": format!("i{}", index % 20), "template": "status", "title": "t" })).unwrap()).collect();
		assert_eq!(sanitize_all(&manifest, items).len(), MAX_ITEMS);
	}

	#[test]
	fn widening_permissions_needs_a_new_consent() {
		let manifest = manifest();
		assert!(!manifest.widens(&manifest.permissions, manifest.max_urgency));
		assert!(manifest.widens(&Permissions::default(), manifest.max_urgency));
		assert!(manifest.widens(&manifest.permissions, Urgency::Working));
	}
}