use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::model::Urgency;

pub const API_VERSION: u32 = 2;
pub const SUPPORTED_APIS: [u32; 2] = [1, 2];
pub const MANIFEST_FILE: &str = "halo-plugin.json";
pub const DEFAULT_MEMORY_MB: u32 = 64;
pub const MAX_MEMORY_MB: u32 = 256;
pub const MAX_ITEMS: usize = 16;
pub const MAX_ROWS: usize = 8;
pub const MAX_ACTIONS: usize = 3;
pub const MAX_TEXT: usize = 160;
pub const MAX_COMMANDS: usize = 32;
pub const MAX_SOURCES: usize = 8;
pub const MAX_PARAMS: usize = 8;
pub const MAX_CHOICES: usize = 50;
pub const MAX_SUGGESTIONS: usize = 20;
pub const MAX_RESULTS: usize = 50;
pub const MIXED_RESULTS: usize = 3;
pub const MAX_VALUE: usize = 1000;
pub const MAX_VIEWS: usize = 16;
pub const MAX_VIEW_ROWS: usize = 200;
pub const MAX_COLUMNS: usize = 6;
pub const MAX_FIELDS: usize = 12;
pub const MAX_LOG_LINES: usize = 500;
pub const MAX_VIEW_ACTIONS: usize = 8;
pub const MAX_TOOLS: usize = 16;
pub const MAX_TOOL_OUTPUT: usize = 64 * 1024;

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
	pub network: Network,
	pub read: Vec<String>,
	pub exec: Vec<String>,
	pub sessions: Option<String>,
	pub memory_mb: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Network {
	All(bool),
	Hosts(Vec<String>),
}

impl Default for Network {
	fn default() -> Network {
		Network::Hosts(Vec::new())
	}
}

impl Network {
	pub fn full(&self) -> bool {
		matches!(self, Network::All(true))
	}

	pub fn hosts(&self) -> &[String] {
		match self {
			Network::Hosts(hosts) => hosts,
			Network::All(_) => &[],
		}
	}

	pub fn is_empty(&self) -> bool {
		!self.full() && self.hosts().is_empty()
	}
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
	#[serde(default)]
	pub activation: Option<Activation>,
	#[serde(default)]
	pub contributes: Contributes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Activation {
	Startup,
	OnDemand,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Risk {
	Read,
	#[default]
	Medium,
	High,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Contributes {
	pub commands: Vec<CommandSpec>,
	pub sources: Vec<SourceSpec>,
	pub views: Vec<ViewSpec>,
	pub tools: Vec<ToolSpec>,
}

impl Contributes {
	pub fn is_empty(&self) -> bool {
		self.commands.is_empty() && self.sources.is_empty() && self.views.is_empty() && self.tools.is_empty()
	}
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandSpec {
	pub id: String,
	pub title: Text,
	#[serde(default)]
	pub subtitle: Option<Text>,
	#[serde(default)]
	pub risk: Risk,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceSpec {
	pub id: String,
	pub title: Text,
	pub keyword: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Template {
	List,
	Detail,
	Form,
	Table,
	Log,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewSpec {
	pub id: String,
	pub title: Text,
	#[serde(default)]
	pub subtitle: Option<Text>,
	pub template: Template,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolSpec {
	pub name: String,
	pub description: String,
	#[serde(default = "default_schema")]
	pub input_schema: Value,
	#[serde(default)]
	pub risk: Risk,
}

fn default_schema() -> Value {
	json!({ "type": "object", "properties": {} })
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
	InvalidContribution(String),
}

impl Manifest {
	pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
		let manifest: Manifest = serde_json::from_str(text).map_err(|error| ManifestError::Unreadable(error.to_string()))?;
		manifest.validate()?;
		Ok(manifest)
	}

	pub fn validate(&self) -> Result<(), ManifestError> {
		if !SUPPORTED_APIS.contains(&self.api) {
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
		if self.permissions.network.full() && self.api < 2 {
			return Err(ManifestError::InvalidHost("true".to_owned()));
		}
		for host in self.permissions.network.hosts() {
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
		self.validate_contributes()
	}

	fn validate_contributes(&self) -> Result<(), ManifestError> {
		let contributes = &self.contributes;
		let invalid = |name: &str| Err(ManifestError::InvalidContribution(name.to_owned()));
		if self.api < 2 && (!contributes.is_empty() || self.activation.is_some()) {
			return invalid("api");
		}
		if contributes.commands.len() > MAX_COMMANDS || contributes.sources.len() > MAX_SOURCES || contributes.views.len() > MAX_VIEWS || contributes.tools.len() > MAX_TOOLS {
			return invalid("count");
		}
		let mut ids: Vec<&str> = Vec::new();
		for command in &contributes.commands {
			if !is_name(&command.id, 32) || ids.contains(&command.id.as_str()) || command.title.clone().clipped(MAX_TEXT).is_none() {
				return invalid(&command.id);
			}
			ids.push(&command.id);
		}
		let mut keywords: Vec<&str> = Vec::new();
		ids.clear();
		for source in &contributes.sources {
			let keyword_valid = (1..=16).contains(&source.keyword.len()) && source.keyword.chars().all(|character| character.is_ascii_lowercase() || character.is_ascii_digit());
			if !is_name(&source.id, 32) || ids.contains(&source.id.as_str()) || !keyword_valid || keywords.contains(&source.keyword.as_str()) {
				return invalid(&source.id);
			}
			ids.push(&source.id);
			keywords.push(&source.keyword);
		}
		ids.clear();
		for view in &contributes.views {
			if !is_name(&view.id, 32) || ids.contains(&view.id.as_str()) || view.title.clone().clipped(MAX_TEXT).is_none() {
				return invalid(&view.id);
			}
			ids.push(&view.id);
		}
		ids.clear();
		for tool in &contributes.tools {
			let described = (1..=1000).contains(&tool.description.chars().count());
			let schema = tool.input_schema.get("type").and_then(Value::as_str) == Some("object");
			if !is_name(&tool.name, 32) || ids.contains(&tool.name.as_str()) || !described || !schema || tool.risk == Risk::High {
				return invalid(&tool.name);
			}
			ids.push(&tool.name);
		}
		Ok(())
	}

	pub fn activation(&self) -> Activation {
		self.activation.unwrap_or(if self.api < 2 { Activation::Startup } else { Activation::OnDemand })
	}

	pub fn command(&self, id: &str) -> Option<&CommandSpec> {
		self.contributes.commands.iter().find(|command| command.id == id)
	}

	pub fn source(&self, id: &str) -> Option<&SourceSpec> {
		self.contributes.sources.iter().find(|source| source.id == id)
	}

	pub fn view(&self, id: &str) -> Option<&ViewSpec> {
		self.contributes.views.iter().find(|view| view.id == id)
	}

	pub fn tool(&self, name: &str) -> Option<&ToolSpec> {
		self.contributes.tools.iter().find(|tool| tool.name == name)
	}

	pub fn contributes_more(&self, previous: &Contributes) -> bool {
		self.contributes.commands.iter().any(|command| previous.commands.iter().find(|before| before.id == command.id).is_none_or(|before| command.risk > before.risk))
			|| self.contributes.sources.iter().any(|source| !previous.sources.iter().any(|before| before.id == source.id))
			|| self.contributes.views.iter().any(|view| !previous.views.iter().any(|before| before.id == view.id))
			|| self.contributes.tools.iter().any(|tool| previous.tools.iter().find(|before| before.name == tool.name).is_none_or(|before| tool.risk > before.risk))
	}

	pub fn memory_mb(&self) -> u32 {
		self.permissions.memory_mb.unwrap_or(DEFAULT_MEMORY_MB).min(MAX_MEMORY_MB)
	}

	pub fn reads_sessions(&self) -> bool {
		self.permissions.sessions.as_deref() == Some("read")
	}

	pub fn widens(&self, previous: &Permissions, previous_urgency: Urgency) -> bool {
		let more = |now: &[String], before: &[String]| now.iter().any(|value| !before.contains(value));
		!previous.network.full() && (self.permissions.network.full() || more(self.permissions.network.hosts(), previous.network.hosts()))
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
	if permissions.network.full() {
		return !host.is_empty();
	}
	permissions.network.hosts().iter().any(|allowed| match allowed.strip_prefix("*.") {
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

fn is_name(value: &str, max: usize) -> bool {
	(1..=max).contains(&value.len()) && value.chars().all(|character| character.is_ascii_alphanumeric() || character == '-' || character == '_')
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParamKind {
	#[default]
	Text,
	Choice,
	Number,
	Toggle,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
	pub value: String,
	pub title: Text,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Param {
	pub name: String,
	pub title: Text,
	#[serde(default, rename = "type")]
	pub kind: ParamKind,
	#[serde(default)]
	pub required: bool,
	#[serde(default)]
	pub complete: bool,
	#[serde(default)]
	pub placeholder: Option<Text>,
	#[serde(default)]
	pub choices: Vec<Choice>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandDetail {
	pub id: String,
	#[serde(default)]
	pub params: Vec<Param>,
}

pub fn sanitize_commands(manifest: &Manifest, details: Vec<CommandDetail>) -> Vec<CommandDetail> {
	let mut seen: Vec<String> = Vec::new();
	details
		.into_iter()
		.filter(|detail| {
			let fresh = manifest.command(&detail.id).is_some() && !seen.contains(&detail.id);
			seen.push(detail.id.clone());
			fresh
		})
		.map(|detail| {
			let params = sanitize_params(detail.params, MAX_PARAMS);
			CommandDetail { id: detail.id, params }
		})
		.collect()
}

fn sanitize_params(params: Vec<Param>, max: usize) -> Vec<Param> {
	let mut names: Vec<String> = Vec::new();
	params
		.into_iter()
		.filter(|param| {
			let fresh = is_name(&param.name, 32) && !names.contains(&param.name);
			names.push(param.name.clone());
			fresh
		})
		.take(max)
		.filter_map(|param| {
			let choices: Vec<Choice> = param.choices.into_iter().take(MAX_CHOICES).filter_map(|choice| Some(Choice { title: choice.title.clipped(MAX_TEXT)?, value: crate::question::ellipsis(&choice.value, MAX_VALUE) })).collect();
			if param.kind == ParamKind::Choice && choices.is_empty() {
				return None;
			}
			Some(Param { title: param.title.clipped(48)?, placeholder: param.placeholder.and_then(|text| text.clipped(MAX_TEXT)), complete: param.complete && param.kind == ParamKind::Text, choices, ..param })
		})
		.collect()
}

pub fn params_valid(params: &[Param], values: &serde_json::Map<String, Value>) -> bool {
	if values.keys().any(|name| !params.iter().any(|param| &param.name == name)) {
		return false;
	}
	params.iter().all(|param| match values.get(&param.name) {
		None | Some(Value::Null) => !param.required,
		Some(Value::String(text)) if text.trim().is_empty() => !param.required && param.kind != ParamKind::Number,
		Some(Value::String(text)) => text.chars().count() <= MAX_VALUE && match param.kind {
			ParamKind::Text => true,
			ParamKind::Choice => param.choices.iter().any(|choice| &choice.value == text),
			ParamKind::Number => text.trim().parse::<f64>().is_ok_and(f64::is_finite),
			ParamKind::Toggle => false,
		},
		Some(Value::Number(_)) => param.kind == ParamKind::Number,
		Some(Value::Bool(_)) => param.kind == ParamKind::Toggle,
		Some(_) => false,
	})
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
	pub value: String,
	pub title: Text,
	#[serde(default)]
	pub subtitle: Option<Text>,
	#[serde(default)]
	pub icon: Option<String>,
}

pub fn sanitize_suggestions(list: Vec<Suggestion>) -> Vec<Suggestion> {
	list.into_iter()
		.filter(|suggestion| !suggestion.value.is_empty() && suggestion.value.chars().count() <= MAX_VALUE)
		.take(MAX_SUGGESTIONS)
		.filter_map(|suggestion| Some(Suggestion { title: suggestion.title.clipped(MAX_TEXT)?, subtitle: suggestion.subtitle.and_then(|text| text.clipped(MAX_TEXT)), icon: known(suggestion.icon, &ICONS), value: suggestion.value }))
		.collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResult {
	pub id: String,
	pub title: Text,
	#[serde(default)]
	pub snippet: Option<Text>,
	#[serde(default)]
	pub meta: Option<Text>,
	#[serde(default)]
	pub icon: Option<String>,
}

pub fn sanitize_results(list: Vec<SourceResult>, limit: usize) -> Vec<SourceResult> {
	let mut seen: Vec<String> = Vec::new();
	list.into_iter()
		.filter(|result| {
			let fresh = (1..=256).contains(&result.id.len()) && !seen.contains(&result.id);
			seen.push(result.id.clone());
			fresh
		})
		.take(limit.min(MAX_RESULTS))
		.filter_map(|result| Some(SourceResult { title: result.title.clipped(MAX_TEXT)?, snippet: result.snippet.and_then(|text| text.clipped(MAX_TEXT * 2)), meta: result.meta.and_then(|text| text.clipped(48)), icon: known(result.icon, &ICONS), id: result.id }))
		.collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
	pub summary: Text,
	#[serde(default)]
	pub effect: Option<String>,
	#[serde(default)]
	pub confirm: Option<String>,
}

pub fn sanitize_preview(preview: Preview, fallback_confirm: &str) -> Option<Preview> {
	let confirm = preview.confirm.map(|phrase| phrase.trim().to_owned()).filter(|phrase| (1..=40).contains(&phrase.chars().count()) && !phrase.contains('\n')).unwrap_or_else(|| fallback_confirm.to_owned());
	Some(Preview { summary: preview.summary.clipped(MAX_TEXT * 3)?, effect: preview.effect.map(|effect| crate::question::ellipsis(&effect, 400)).filter(|effect| !effect.is_empty()), confirm: Some(confirm) })
}

pub fn confirmation_matches(risk: Risk, phrase: &str, typed: Option<&str>) -> bool {
	match risk {
		Risk::Read | Risk::Medium => true,
		Risk::High => typed.is_some_and(|typed| typed.trim() == phrase),
	}
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Badge {
	pub text: Text,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub tone: Option<String>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub icon: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
	pub label: Text,
	pub value: Text,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub tone: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
	pub title: Text,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub subtitle: Option<Text>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub status: Option<Badge>,
	#[serde(default)]
	pub fields: Vec<Field>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub body: Option<Text>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListItem {
	pub id: String,
	pub title: Text,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub subtitle: Option<Text>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub meta: Option<Text>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub icon: Option<String>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub tone: Option<String>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub group: Option<Text>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub detail: Option<Detail>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
	pub id: String,
	pub title: Text,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub align: Option<String>,
	#[serde(default = "default_width")]
	pub width: u8,
}

fn default_width() -> u8 {
	1
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
enum CellInput {
	Full {
		text: Text,
		#[serde(default)]
		tone: Option<String>,
		#[serde(default)]
		icon: Option<String>,
	},
	Bare(Text),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "CellInput")]
pub struct Cell {
	pub text: Text,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub tone: Option<String>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub icon: Option<String>,
}

impl From<CellInput> for Cell {
	fn from(input: CellInput) -> Cell {
		match input {
			CellInput::Full { text, tone, icon } => Cell { text, tone, icon },
			CellInput::Bare(text) => Cell { text, tone: None, icon: None },
		}
	}
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableRow {
	pub id: String,
	#[serde(default)]
	pub cells: BTreeMap<String, Cell>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
	pub text: String,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub at: Option<i64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub icon: Option<String>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub tone: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormField {
	#[serde(flatten)]
	pub param: Param,
	#[serde(default)]
	pub value: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewAction {
	pub id: String,
	pub title: Text,
	#[serde(default)]
	pub risk: Risk,
	#[serde(default)]
	pub row: bool,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub summary: Option<Text>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub effect: Option<String>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub confirm: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct View {
	#[serde(skip_serializing_if = "Option::is_none")]
	pub status: Option<Badge>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub empty: Option<Text>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub updated_at: Option<i64>,
	pub busy: bool,
	pub items: Vec<ListItem>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub detail: Option<Detail>,
	pub columns: Vec<Column>,
	pub rows: Vec<TableRow>,
	pub fields: Vec<FormField>,
	pub lines: Vec<LogLine>,
	pub actions: Vec<ViewAction>,
}

fn clip_badge(badge: Badge) -> Option<Badge> {
	Some(Badge { text: badge.text.clipped(MAX_TEXT)?, tone: known(badge.tone, &TONES), icon: known(badge.icon, &ICONS) })
}

fn clip_detail(detail: Detail) -> Option<Detail> {
	Some(Detail {
		title: detail.title.clipped(MAX_TEXT)?,
		subtitle: detail.subtitle.and_then(|text| text.clipped(MAX_TEXT)),
		status: detail.status.and_then(clip_badge),
		fields: detail.fields.into_iter().take(MAX_FIELDS).filter_map(|field| Some(Field { label: field.label.clipped(48)?, value: field.value.clipped(MAX_TEXT * 2)?, tone: known(field.tone, &TONES) })).collect(),
		body: detail.body.and_then(|text| text.clipped(MAX_TEXT * 12)),
	})
}

fn unique<T>(list: Vec<T>, max: usize, id: impl Fn(&T) -> &str) -> Vec<T> {
	let mut seen: Vec<String> = Vec::new();
	list.into_iter()
		.filter(|entry| {
			let key = id(entry);
			let fresh = (1..=256).contains(&key.len()) && !seen.iter().any(|known| known == key);
			seen.push(key.to_owned());
			fresh
		})
		.take(max)
		.collect()
}

fn clip_line(line: LogLine) -> LogLine {
	LogLine { text: crate::question::ellipsis(&line.text.replace(['\r', '\n'], " "), MAX_TEXT * 3), at: line.at, icon: known(line.icon, &ICONS), tone: known(line.tone, &TONES) }
}

pub fn sanitize_view(template: Template, view: View) -> View {
	let mut clean = View {
		status: view.status.and_then(clip_badge),
		empty: view.empty.and_then(|text| text.clipped(MAX_TEXT)),
		updated_at: view.updated_at,
		busy: view.busy,
		actions: unique(view.actions, MAX_VIEW_ACTIONS, |action| &action.id)
			.into_iter()
			.filter(|action| is_name(&action.id, 32))
			.filter_map(|action| {
				Some(ViewAction {
					title: action.title.clipped(32)?,
					row: action.row && matches!(template, Template::List | Template::Table),
					summary: action.summary.and_then(|text| text.clipped(MAX_TEXT * 3)),
					effect: action.effect.map(|effect| crate::question::ellipsis(&effect, 400)).filter(|effect| !effect.is_empty()),
					confirm: action.confirm.map(|phrase| phrase.trim().to_owned()).filter(|phrase| (1..=40).contains(&phrase.chars().count()) && !phrase.contains('\n')),
					..action
				})
			})
			.collect(),
		..View::default()
	};
	match template {
		Template::List => {
			clean.items = unique(view.items, MAX_VIEW_ROWS, |item| &item.id)
				.into_iter()
				.filter_map(|item| {
					Some(ListItem {
						title: item.title.clipped(MAX_TEXT)?,
						subtitle: item.subtitle.and_then(|text| text.clipped(MAX_TEXT)),
						meta: item.meta.and_then(|text| text.clipped(48)),
						icon: known(item.icon, &ICONS),
						tone: known(item.tone, &TONES),
						group: item.group.and_then(|text| text.clipped(48)),
						detail: item.detail.and_then(clip_detail),
						id: item.id,
					})
				})
				.collect();
		}
		Template::Detail => clean.detail = view.detail.and_then(clip_detail),
		Template::Table => {
			clean.columns = unique(view.columns, MAX_COLUMNS, |column| &column.id)
				.into_iter()
				.filter_map(|column| Some(Column { title: column.title.clipped(48)?, align: column.align.filter(|align| ["start", "end"].contains(&align.as_str())), width: column.width.clamp(1, 4), id: column.id }))
				.collect();
			let columns: Vec<String> = clean.columns.iter().map(|column| column.id.clone()).collect();
			clean.rows = unique(view.rows, MAX_VIEW_ROWS, |row| &row.id)
				.into_iter()
				.map(|row| TableRow {
					id: row.id,
					cells: row.cells.into_iter().filter(|(column, _)| columns.contains(column)).filter_map(|(column, cell)| Some((column, Cell { text: cell.text.clipped(MAX_TEXT)?, tone: known(cell.tone, &TONES), icon: known(cell.icon, &ICONS) }))).collect(),
				})
				.collect();
		}
		Template::Form => {
			let params = sanitize_params(view.fields.iter().map(|field| field.param.clone()).collect(), MAX_FIELDS);
			clean.fields = params
				.into_iter()
				.map(|param| {
					let value = view.fields.iter().find(|field| field.param.name == param.name).map(|field| field.value.clone()).unwrap_or(Value::Null);
					let value = match (&param.kind, value) {
						(ParamKind::Toggle, Value::Bool(flag)) => Value::Bool(flag),
						(ParamKind::Toggle, _) => Value::Bool(false),
						(ParamKind::Choice, Value::String(text)) if param.choices.iter().any(|choice| choice.value == text) => Value::String(text),
						(ParamKind::Choice, _) => Value::String(param.choices[0].value.clone()),
						(_, Value::String(text)) => Value::String(crate::question::ellipsis(&text, MAX_VALUE)),
						(ParamKind::Number, Value::Number(number)) => Value::String(number.to_string()),
						_ => Value::String(String::new()),
					};
					FormField { param, value }
				})
				.collect();
		}
		Template::Log => {
			let skip = view.lines.len().saturating_sub(MAX_LOG_LINES);
			clean.lines = view.lines.into_iter().skip(skip).map(clip_line).collect();
		}
	}
	clean
}

pub fn patch_view(template: Template, view: &View, patch: &Value) -> Option<View> {
	let Value::Object(changes) = patch else {
		return None;
	};
	let Ok(Value::Object(mut current)) = serde_json::to_value(view) else {
		return None;
	};
	for (key, value) in changes {
		current.insert(key.clone(), value.clone());
	}
	let merged: View = serde_json::from_value(Value::Object(current)).ok()?;
	Some(sanitize_view(template, merged))
}

pub fn append_lines(view: &mut View, lines: Vec<LogLine>) {
	view.lines.extend(lines.into_iter().map(clip_line));
	let skip = view.lines.len().saturating_sub(MAX_LOG_LINES);
	view.lines.drain(..skip);
}

impl View {
	pub fn action(&self, id: &str) -> Option<&ViewAction> {
		self.actions.iter().find(|action| action.id == id)
	}

	pub fn has_row(&self, id: &str) -> bool {
		self.items.iter().any(|item| item.id == id) || self.rows.iter().any(|row| row.id == id)
	}

	pub fn params(&self) -> Vec<Param> {
		self.fields.iter().map(|field| field.param.clone()).collect()
	}
}

pub fn action_preview(action: &ViewAction) -> Option<Preview> {
	sanitize_preview(Preview { summary: action.summary.clone().unwrap_or_else(|| action.title.clone()), effect: action.effect.clone(), confirm: action.confirm.clone() }, &action.id)
}

pub fn tool_result(answer: &Value) -> Value {
	let mut text: String = answer.get("content").and_then(Value::as_array).map(|parts| parts.iter().filter(|part| part.get("type").and_then(Value::as_str) == Some("text")).filter_map(|part| part.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("
")).unwrap_or_default();
	if text.len() > MAX_TOOL_OUTPUT {
		let mut end = MAX_TOOL_OUTPUT;
		while !text.is_char_boundary(end) {
			end -= 1;
		}
		text.truncate(end);
	}
	json!({ "content": [{ "type": "text", "text": text }], "isError": answer.get("isError").and_then(Value::as_bool).unwrap_or(false) })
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
	use super::{
		confirmation_matches, exec_allowed, glob_match, host_allowed, params_valid, read_allowed, sanitize, sanitize_all, sanitize_commands, sanitize_preview, sanitize_results, sanitize_suggestions, Activation, CommandDetail, Contributes, Item, Manifest, ManifestError, Permissions, Preview, Risk,
		SourceResult, Suggestion, MAX_ITEMS, MAX_TOOL_OUTPUT, tool_result, action_preview, append_lines, patch_view, sanitize_view, LogLine, Template, View, MAX_LOG_LINES,
	};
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
		assert_eq!(base(json!({ "api": 3 })), Err(ManifestError::UnsupportedApi(3)));
		assert!(matches!(base(json!({ "contributes": { "commands": [{ "id": "run", "title": "Run" }] } })), Err(ManifestError::InvalidContribution(_))));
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

	const V2: &str = r#"{
		"api": 2,
		"id": "dev.example.deploy",
		"name": "Deploy",
		"version": "2.0.0",
		"entry": { "command": "deploy.exe" },
		"contributes": {
			"commands": [{ "id": "restart", "title": { "key": "command.restart" }, "risk": "high" }, { "id": "status", "title": "Status", "risk": "read" }, { "id": "scale", "title": "Scale" }],
			"sources": [{ "id": "docs", "title": "Docs", "keyword": "doc" }]
		}
	}"#;

	fn v2() -> Manifest {
		Manifest::parse(V2).unwrap()
	}

	#[test]
	fn api_two_declares_commands_and_sources() {
		let manifest = v2();
		assert_eq!(manifest.activation(), Activation::OnDemand);
		assert_eq!(manifest.command("restart").unwrap().risk, Risk::High);
		assert_eq!(manifest.command("scale").unwrap().risk, Risk::Medium);
		assert_eq!(manifest.source("docs").unwrap().keyword, "doc");
		assert_eq!(Manifest::parse(MANIFEST).unwrap().activation(), Activation::Startup);
	}

	#[test]
	fn invalid_contributions_are_rejected() {
		let with = |contributes: serde_json::Value| {
			let mut value: serde_json::Value = serde_json::from_str(V2).unwrap();
			value["contributes"] = contributes;
			Manifest::parse(&value.to_string())
		};
		assert!(matches!(with(json!({ "commands": [{ "id": "a b", "title": "A" }] })), Err(ManifestError::InvalidContribution(_))));
		assert!(matches!(with(json!({ "commands": [{ "id": "a", "title": "A" }, { "id": "a", "title": "B" }] })), Err(ManifestError::InvalidContribution(_))));
		assert!(matches!(with(json!({ "sources": [{ "id": "s", "title": "S", "keyword": "Doc" }] })), Err(ManifestError::InvalidContribution(_))));
		assert!(matches!(with(json!({ "sources": [{ "id": "s", "title": "S", "keyword": "d" }, { "id": "t", "title": "T", "keyword": "d" }] })), Err(ManifestError::InvalidContribution(_))));
		assert!(matches!(with(json!({ "tools": [{ "name": "wipe", "description": "Wipes", "risk": "high" }] })), Err(ManifestError::InvalidContribution(_))));
		assert!(matches!(with(json!({ "tools": [{ "name": "status", "description": "" }] })), Err(ManifestError::InvalidContribution(_))));
		assert!(matches!(with(json!({ "tools": [{ "name": "status", "description": "State", "inputSchema": { "type": "string" } }] })), Err(ManifestError::InvalidContribution(_))));
		let tools = with(json!({ "tools": [{ "name": "status", "description": "State of the services", "risk": "read" }] })).unwrap();
		assert_eq!(tools.tool("status").unwrap().input_schema["type"], "object");
	}

	#[test]
	fn tool_results_keep_only_clipped_text() {
		let answer = json!({ "content": [{ "type": "text", "text": "a" }, { "type": "image", "data": "x" }, { "type": "text", "text": "b" }], "isError": true });
		assert_eq!(tool_result(&answer), json!({ "content": [{ "type": "text", "text": "a
b" }], "isError": true }));
		let long = tool_result(&json!({ "content": [{ "type": "text", "text": "é".repeat(MAX_TOOL_OUTPUT) }] }));
		assert!(long["content"][0]["text"].as_str().unwrap().len() <= MAX_TOOL_OUTPUT);
		assert_eq!(tool_result(&json!(null))["isError"], false);
	}

	#[test]
	fn new_or_riskier_tools_need_a_new_consent() {
		let mut value: serde_json::Value = serde_json::from_str(V2).unwrap();
		value["contributes"] = json!({ "tools": [{ "name": "status", "description": "State", "risk": "medium" }] });
		let manifest = Manifest::parse(&value.to_string()).unwrap();
		assert!(manifest.contributes_more(&Contributes::default()));
		let mut before = manifest.contributes.clone();
		assert!(!manifest.contributes_more(&before));
		before.tools[0].risk = Risk::Read;
		assert!(manifest.contributes_more(&before));
	}

	#[test]
	fn new_or_riskier_contributions_need_a_new_consent() {
		let manifest = v2();
		assert!(!manifest.contributes_more(&manifest.contributes));
		let mut before = manifest.contributes.clone();
		before.commands[2].risk = Risk::Read;
		assert!(manifest.contributes_more(&before));
		before = manifest.contributes.clone();
		before.sources.clear();
		assert!(manifest.contributes_more(&before));
		before = manifest.contributes.clone();
		before.commands.push(serde_json::from_value(json!({ "id": "gone", "title": "Gone" })).unwrap());
		assert!(!manifest.contributes_more(&before));
	}

	#[test]
	fn command_details_keep_only_declared_commands_and_clean_params() {
		let details: Vec<CommandDetail> = serde_json::from_value(json!([
			{ "id": "unknown", "params": [] },
			{ "id": "scale", "params": [
				{ "name": "service", "title": "Service", "required": true, "complete": true },
				{ "name": "service", "title": "Twice" },
				{ "name": "size", "title": "Size", "type": "choice", "choices": [{ "value": "s", "title": "Small" }] },
				{ "name": "empty", "title": "Empty", "type": "choice" },
				{ "name": "count", "title": "Count", "type": "number", "complete": true }
			] }
		]))
		.unwrap();
		let clean = sanitize_commands(&v2(), details);
		assert_eq!(clean.len(), 1);
		let names: Vec<&str> = clean[0].params.iter().map(|param| param.name.as_str()).collect();
		assert_eq!(names, ["service", "size", "count"]);
		assert!(!clean[0].params[2].complete);
		let values = |value: serde_json::Value| value.as_object().unwrap().clone();
		assert!(params_valid(&clean[0].params, &values(json!({ "service": "api", "size": "s", "count": "3" }))));
		assert!(!params_valid(&clean[0].params, &values(json!({ "size": "s" }))));
		assert!(!params_valid(&clean[0].params, &values(json!({ "service": "api", "size": "xl" }))));
		assert!(!params_valid(&clean[0].params, &values(json!({ "service": "api", "count": "many" }))));
		assert!(!params_valid(&clean[0].params, &values(json!({ "service": "api", "other": "x" }))));
	}

	#[test]
	fn suggestions_results_and_previews_are_clamped() {
		let suggestions: Vec<Suggestion> = (0..40).map(|index| serde_json::from_value(json!({ "value": format!("v{index}"), "title": "x".repeat(400), "icon": "rocket" })).unwrap()).collect();
		let clean = sanitize_suggestions(suggestions);
		assert_eq!(clean.len(), 20);
		assert_eq!(clean[0].icon, None);
		let results: Vec<SourceResult> = (0..10).map(|index| serde_json::from_value(json!({ "id": format!("r{}", index % 5), "title": "T", "icon": "check" })).unwrap()).collect();
		assert_eq!(sanitize_results(results, 3).len(), 3);
		let preview: Preview = serde_json::from_value(json!({ "summary": "Restart api", "effect": "systemctl restart api", "confirm": "  api  " })).unwrap();
		assert_eq!(sanitize_preview(preview, "restart").unwrap().confirm.as_deref(), Some("api"));
		let bare: Preview = serde_json::from_value(json!({ "summary": "Restart" })).unwrap();
		assert_eq!(sanitize_preview(bare, "restart").unwrap().confirm.as_deref(), Some("restart"));
	}

	#[test]
	fn high_risk_needs_the_typed_phrase() {
		assert!(confirmation_matches(Risk::Medium, "api", None));
		assert!(confirmation_matches(Risk::High, "api", Some(" api ")));
		assert!(!confirmation_matches(Risk::High, "api", Some("API")));
		assert!(!confirmation_matches(Risk::High, "api", None));
	}
	#[test]
	fn network_is_all_or_nothing_in_api_two() {
		let full = Manifest::parse(r#"{ "api": 2, "id": "dev.example.net", "name": "Net", "version": "1.0.0", "entry": { "command": "net.exe" }, "permissions": { "network": true } }"#).unwrap();
		assert!(full.permissions.network.full());
		assert!(host_allowed(&full.permissions, "https://anything.example.net/path"));
		assert!(!host_allowed(&full.permissions, "http://anything.example.net/"));
		assert!(!host_allowed(&full.permissions, "https://user@anything.example.net/"));
		assert!(full.widens(&manifest().permissions, full.max_urgency));
		let mut granted = manifest().permissions;
		granted.network = full.permissions.network.clone();
		assert!(!manifest().widens(&granted, manifest().max_urgency));
		let none = Manifest::parse(r#"{ "api": 2, "id": "dev.example.net", "name": "Net", "version": "1.0.0", "entry": { "command": "net.exe" }, "permissions": { "network": false } }"#).unwrap();
		assert!(none.permissions.network.is_empty());
		assert!(!host_allowed(&none.permissions, "https://example.com/"));
		let old = Manifest::parse(r#"{ "api": 1, "id": "dev.example.net", "name": "Net", "version": "1.0.0", "entry": { "command": "net.exe" }, "permissions": { "network": true } }"#);
		assert!(matches!(old, Err(ManifestError::InvalidHost(_))));
	}

	#[test]
	fn api_two_declares_views() {
		let with = |views: serde_json::Value| {
			let mut value: serde_json::Value = serde_json::from_str(V2).unwrap();
			value["contributes"]["views"] = views;
			Manifest::parse(&value.to_string())
		};
		let manifest = with(json!([{ "id": "services", "title": "Services", "template": "table" }])).unwrap();
		assert_eq!(manifest.view("services").unwrap().template, Template::Table);
		assert!(manifest.contributes_more(&v2().contributes));
		assert!(with(json!([{ "id": "x", "title": "X", "template": "html" }])).is_err());
		assert!(matches!(with(json!([{ "id": "x", "title": "X", "template": "log" }, { "id": "x", "title": "Y", "template": "list" }])), Err(ManifestError::InvalidContribution(_))));
	}

	#[test]
	fn views_keep_only_their_template_data() {
		let raw: View = serde_json::from_value(json!({
			"status": { "text": "Running", "tone": "success", "icon": "rocket" },
			"columns": [{ "id": "name", "title": "Name", "width": 9 }, { "id": "load", "title": "Load", "align": "end" }, { "id": "name", "title": "Twice" }],
			"rows": [{ "id": "a", "cells": { "name": "app-01", "load": { "text": "31 %", "tone": "success" }, "other": "x" } }, { "id": "a", "cells": {} }],
			"items": [{ "id": "i", "title": "Ignored" }],
			"lines": [{ "text": "ignored" }],
			"actions": [{ "id": "restart", "title": "Restart", "risk": "high", "row": true, "confirm": "  app  " }, { "id": "bad id", "title": "Bad" }]
		}))
		.unwrap();
		let clean = sanitize_view(Template::Table, raw);
		assert_eq!(clean.status.as_ref().unwrap().icon, None);
		assert_eq!(clean.columns.len(), 2);
		assert_eq!(clean.columns[0].width, 4);
		assert_eq!(clean.rows.len(), 1);
		assert_eq!(clean.rows[0].cells.len(), 2);
		assert_eq!(clean.rows[0].cells["load"].tone.as_deref(), Some("success"));
		assert!(clean.items.is_empty() && clean.lines.is_empty());
		assert_eq!(clean.actions.len(), 1);
		assert!(clean.actions[0].row);
		assert!(clean.has_row("a"));
		let preview = action_preview(clean.action("restart").unwrap()).unwrap();
		assert_eq!(preview.confirm.as_deref(), Some("app"));
		let detail = sanitize_view(Template::Detail, serde_json::from_value(json!({ "actions": [{ "id": "open", "title": "Open", "row": true }] })).unwrap());
		assert!(!detail.actions[0].row);
	}

	#[test]
	fn views_are_patched_and_logs_appended() {
		let view = sanitize_view(Template::Log, serde_json::from_value(json!({ "lines": [{ "text": "one" }] })).unwrap());
		let patched = patch_view(Template::Log, &view, &json!({ "busy": true, "status": { "text": "Step 2" } })).unwrap();
		assert!(patched.busy);
		assert_eq!(patched.lines.len(), 1);
		assert!(patch_view(Template::Log, &view, &json!([1])).is_none());
		let mut log = patched;
		append_lines(&mut log, (0..600).map(|index| LogLine { text: format!("line\n{index}"), at: None, icon: None, tone: None }).collect());
		assert_eq!(log.lines.len(), MAX_LOG_LINES);
		assert_eq!(log.lines.last().unwrap().text, "line 599");
	}

	#[test]
	fn form_views_get_valid_starting_values() {
		let raw: View = serde_json::from_value(json!({
			"fields": [
				{ "name": "service", "title": "Service", "required": true, "value": "api" },
				{ "name": "when", "title": "When", "type": "choice", "choices": [{ "value": "now", "title": "Now" }, { "value": "night", "title": "Tonight" }], "value": "never" },
				{ "name": "notify", "title": "Notify", "type": "toggle", "value": "yes" },
				{ "name": "count", "title": "Count", "type": "number", "value": 3 }
			],
			"actions": [{ "id": "submit", "title": "Create" }]
		}))
		.unwrap();
		let clean = sanitize_view(Template::Form, raw);
		let values: Vec<serde_json::Value> = clean.fields.iter().map(|field| field.value.clone()).collect();
		assert_eq!(values, [json!("api"), json!("now"), json!(false), json!("3")]);
		assert!(params_valid(&clean.params(), &json!({ "service": "web", "when": "night" }).as_object().unwrap().clone()));
		assert!(!params_valid(&clean.params(), &json!({ "when": "night" }).as_object().unwrap().clone()));
	}
}