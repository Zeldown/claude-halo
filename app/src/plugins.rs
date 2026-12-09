use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use halo_core::model::Urgency;
use halo_core::plugin::{
	self, action_preview, append_lines, confirmation_matches, error, exec_allowed, host_allowed, notification, params_valid, patch_view, read_allowed, request, result, sanitize_all, sanitize_commands, sanitize_preview, sanitize_results,
	sanitize_suggestions, sanitize_view, tool_result, Activation, CommandDetail, Contributes, Item, LogLine, Manifest, Network, Permissions, Preview, Risk, SourceResult, Suggestion, Template, Text, View, ERROR_DENIED, ERROR_FAILED, ERROR_INVALID, ERROR_UNKNOWN_METHOD,
	MANIFEST_FILE, MIXED_RESULTS,
};
use halo_core::wire::{data_dir, home_dir};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engine::Input;
use crate::package;
use crate::sandbox::{self, Limits};
use crate::secrets;

const MAX_LINE: usize = 256 * 1024;
const MAX_PAYLOAD: usize = 1024 * 1024;
const MAX_RATE: usize = 20;
const PING_EVERY: Duration = Duration::from_secs(30);
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
const BACKOFF: [u64; 3] = [1, 5, 30];
const CRASH_WINDOW: Duration = Duration::from_secs(600);
const CPU_PERCENT: u32 = 10;
const IDLE_STOP: Duration = Duration::from_secs(300);
const READY_WITHIN: Duration = Duration::from_secs(3);
const COMPLETE_WITHIN: Duration = Duration::from_millis(300);
const QUERY_WITHIN: Duration = Duration::from_millis(500);
const PREVIEW_WITHIN: Duration = Duration::from_secs(5);
const TOKEN_LIFETIME: Duration = Duration::from_secs(600);
const VIEW_WITHIN: Duration = Duration::from_secs(5);
const TOOL_WITHIN: Duration = Duration::from_secs(60);
const MAX_SECRET: usize = 4096;
const MAX_CALLS: usize = 4;
const GESTURE_WITHIN: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
	pub id: String,
	pub version: String,
	pub enabled: bool,
	pub source: String,
	pub granted: Permissions,
	pub granted_urgency: Urgency,
	#[serde(default)]
	pub crashed: bool,
	#[serde(default)]
	pub granted_contributes: Contributes,
	#[serde(default)]
	pub key: Option<String>,
	#[serde(default)]
	pub registry: Option<String>,
	#[serde(default)]
	pub pending: Option<Pending>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
	pub version: String,
	pub url: String,
	pub sha256: String,
	pub permissions: Permissions,
	pub max_urgency: Urgency,
	pub contributes: Contributes,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeTool {
	pub name: String,
	pub plugin: String,
	pub tool: String,
	pub description: String,
	pub input_schema: Value,
	pub risk: Risk,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checked {
	Updated(String, String),
	Waiting(String, String),
	Failed(String, String),
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Registry {
	pub plugins: Vec<Record>,
}

pub fn root() -> PathBuf {
	plugin::plugins_dir(&data_dir())
}

pub fn plugin_dir(id: &str) -> PathBuf {
	root().join(id)
}

pub fn plugin_data_dir(id: &str) -> PathBuf {
	data_dir().join("plugin-data").join(id)
}

fn registry_path() -> PathBuf {
	data_dir().join("plugins.json")
}

impl Registry {
	pub fn load() -> Registry {
		fs::read_to_string(registry_path()).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
	}

	pub fn save(&self) -> io::Result<()> {
		fs::create_dir_all(data_dir())?;
		fs::write(registry_path(), serde_json::to_string_pretty(self)?)
	}

	pub fn get(&self, id: &str) -> Option<&Record> {
		self.plugins.iter().find(|record| record.id == id)
	}

	pub fn upsert(&mut self, record: Record) {
		self.plugins.retain(|existing| existing.id != record.id);
		self.plugins.push(record);
		self.plugins.sort_by(|left, right| left.id.cmp(&right.id));
	}
}

pub fn load_manifest(directory: &Path) -> Result<Manifest, String> {
	let text = fs::read_to_string(directory.join(MANIFEST_FILE)).map_err(|error| error.to_string())?;
	Manifest::parse(&text).map_err(|error| format!("{error:?}"))
}

pub fn host_call(manifest: &Manifest, method: &str, params: &Value, home: &Path, store: &Path) -> Result<Value, (i64, String)> {
	let text = |key: &str| params.get(key).and_then(Value::as_str).map(str::to_owned);
	let denied = || (ERROR_DENIED, "permission denied".to_owned());
	let invalid = || (ERROR_INVALID, "invalid params".to_owned());
	match method {
		"host.read" => {
			let path = PathBuf::from(text("path").ok_or_else(invalid)?);
			if !path.is_absolute() || !read_allowed(&manifest.permissions, &path, home) {
				return Err(denied());
			}
			let file = File::open(&path).map_err(|error| (ERROR_FAILED, error.to_string()))?;
			let mut bytes = Vec::new();
			file.take(MAX_PAYLOAD as u64 + 1).read_to_end(&mut bytes).map_err(|error| (ERROR_FAILED, error.to_string()))?;
			if bytes.len() > MAX_PAYLOAD {
				return Err((ERROR_FAILED, "file too large".to_owned()));
			}
			Ok(json!({ "text": String::from_utf8_lossy(&bytes) }))
		}
		"host.exec" => {
			let command = text("command").ok_or_else(invalid)?;
			if !exec_allowed(&manifest.permissions, &command) {
				return Err(denied());
			}
			let arguments: Vec<String> = params.get("args").and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default();
			let timeout = Duration::from_millis(params.get("timeoutMs").and_then(Value::as_u64).unwrap_or(30_000).min(120_000));
			run_command(&executable(&command), &arguments, timeout)
		}
		"host.http" => {
			let url = text("url").ok_or_else(invalid)?;
			if !host_allowed(&manifest.permissions, &url) {
				return Err(denied());
			}
			http(params, &url)
		}
		"host.secret.get" | "host.secret.set" | "host.secret.delete" => {
			let key = text("key").filter(|key| (1..=64).contains(&key.len()) && key.chars().all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.'))).ok_or_else(invalid)?;
			match method {
				"host.secret.get" => Ok(json!({ "value": secrets::get(&manifest.id, &key) })),
				"host.secret.set" => {
					let value = text("value").filter(|value| value.len() <= MAX_SECRET).ok_or_else(invalid)?;
					secrets::set(&manifest.id, &key, &value, store).map(|_| json!({})).map_err(|error| (ERROR_FAILED, error))
				}
				_ => secrets::delete(&manifest.id, &key, store).map(|_| json!({})).map_err(|error| (ERROR_FAILED, error)),
			}
		}
		"host.store.get" => {
			let key = text("key").ok_or_else(invalid)?;
			let values = read_store(store);
			Ok(json!({ "value": values.get(&key).cloned().unwrap_or(Value::Null) }))
		}
		"host.store.set" => {
			let key = text("key").ok_or_else(invalid)?;
			let mut values = read_store(store);
			values.insert(key, params.get("value").cloned().unwrap_or(Value::Null));
			let encoded = serde_json::to_string(&values).map_err(|error| (ERROR_FAILED, error.to_string()))?;
			if encoded.len() > MAX_PAYLOAD {
				return Err((ERROR_FAILED, "store too large".to_owned()));
			}
			fs::create_dir_all(store.parent().unwrap_or(store)).and_then(|_| fs::write(store, encoded)).map_err(|error| (ERROR_FAILED, error.to_string()))?;
			Ok(json!({}))
		}
		_ => Err((ERROR_UNKNOWN_METHOD, "unknown method".to_owned())),
	}
}

fn read_store(path: &Path) -> BTreeMap<String, Value> {
	fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn web_url(url: &str) -> bool {
	(url.starts_with("https://") || url.starts_with("http://")) && url.len() <= 2048 && !url.chars().any(|character| character.is_whitespace() || character.is_control())
}

fn executable(command: &str) -> PathBuf {
	let directories = std::env::var_os("PATH").map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>()).unwrap_or_default();
	find_executable(command, &directories).unwrap_or_else(|| PathBuf::from(command))
}

fn find_executable(command: &str, directories: &[PathBuf]) -> Option<PathBuf> {
	if !cfg!(windows) || Path::new(command).extension().is_some() {
		return None;
	}
	directories.iter().flat_map(|directory| ["com", "exe", "bat", "cmd"].map(|extension| directory.join(format!("{command}.{extension}")))).find(|candidate| candidate.is_file())
}

fn run_command(command: &Path, arguments: &[String], timeout: Duration) -> Result<Value, (i64, String)> {
	let mut process = Command::new(command);
	process.args(arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
	#[cfg(windows)]
	{
		use std::os::windows::process::CommandExt;
		process.creation_flags(0x0800_0000);
	}
	let mut child = process.spawn().map_err(|error| (ERROR_FAILED, error.to_string()))?;
	let mut stdout = child.stdout.take();
	let mut stderr = child.stderr.take();
	let out = thread::spawn(move || {
		let mut buffer = Vec::new();
		if let Some(stream) = stdout.as_mut() {
			let _ = stream.take(MAX_PAYLOAD as u64).read_to_end(&mut buffer);
		}
		buffer
	});
	let err = thread::spawn(move || {
		let mut buffer = Vec::new();
		if let Some(stream) = stderr.as_mut() {
			let _ = stream.take(MAX_PAYLOAD as u64).read_to_end(&mut buffer);
		}
		buffer
	});
	let started = Instant::now();
	let status = loop {
		match child.try_wait() {
			Ok(Some(status)) => break status,
			Ok(None) if started.elapsed() > timeout => {
				let _ = child.kill();
				return Err((ERROR_FAILED, "timeout".to_owned()));
			}
			Ok(None) => thread::sleep(Duration::from_millis(20)),
			Err(error) => return Err((ERROR_FAILED, error.to_string())),
		}
	};
	let stdout = out.join().unwrap_or_default();
	let stderr = err.join().unwrap_or_default();
	Ok(json!({ "code": status.code(), "stdout": String::from_utf8_lossy(&stdout), "stderr": String::from_utf8_lossy(&stderr) }))
}

fn http(params: &Value, url: &str) -> Result<Value, (i64, String)> {
	let method = params.get("method").and_then(Value::as_str).unwrap_or("GET").to_uppercase();
	if !["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD"].contains(&method.as_str()) {
		return Err((ERROR_INVALID, "invalid method".to_owned()));
	}
	let timeout = Duration::from_millis(params.get("timeoutMs").and_then(Value::as_u64).unwrap_or(15_000).min(60_000));
	let agent = ureq::AgentBuilder::new().timeout(timeout).redirects(0).build();
	let mut call = agent.request(&method, url);
	if let Some(headers) = params.get("headers").and_then(Value::as_object) {
		for (name, value) in headers {
			if let Some(value) = value.as_str() {
				call = call.set(name, value);
			}
		}
	}
	let response = match params.get("body").and_then(Value::as_str) {
		Some(body) => call.send_string(body),
		None => call.call(),
	};
	let response = match response {
		Ok(response) => response,
		Err(ureq::Error::Status(_, response)) => response,
		Err(error) => return Err((ERROR_FAILED, error.to_string())),
	};
	let status = response.status();
	let headers: BTreeMap<String, String> = response.headers_names().into_iter().filter_map(|name| response.header(&name).map(|value| (name.clone(), value.to_owned()))).collect();
	let mut body = Vec::new();
	response.into_reader().take(MAX_PAYLOAD as u64).read_to_end(&mut body).map_err(|error| (ERROR_FAILED, error.to_string()))?;
	Ok(json!({ "status": status, "headers": headers, "body": String::from_utf8_lossy(&body) }))
}

type Viewer = Arc<Mutex<Option<Arc<dyn Fn(Value) + Send + Sync>>>>;

pub struct Handle {
	writer: Arc<Mutex<Option<File>>>,
	sessions: bool,
	stopped: AtomicBool,
	next_id: AtomicU64,
	replies: Mutex<HashMap<u64, Sender<Result<Value, String>>>>,
	ready: (Mutex<bool>, Condvar),
	commands: Mutex<Vec<CommandDetail>>,
	used: Mutex<Instant>,
	views: Mutex<HashMap<String, (Template, View)>>,
	viewer: Viewer,
	ended: AtomicBool,
	calls: AtomicUsize,
	gesture: Mutex<Option<Instant>>,
}

impl Handle {
	fn new(sessions: bool, viewer: Viewer) -> Handle {
		Handle {
			writer: Arc::new(Mutex::new(None)),
			sessions,
			stopped: AtomicBool::new(false),
			next_id: AtomicU64::new(1),
			replies: Mutex::new(HashMap::new()),
			ready: (Mutex::new(false), Condvar::new()),
			commands: Mutex::new(Vec::new()),
			used: Mutex::new(Instant::now()),
			views: Mutex::new(HashMap::new()),
			viewer,
			ended: AtomicBool::new(false),
			calls: AtomicUsize::new(0),
			gesture: Mutex::new(None),
		}
	}

	fn id(&self) -> u64 {
		self.next_id.fetch_add(1, Ordering::SeqCst)
	}

	fn touch(&self) {
		if let Ok(mut used) = self.used.lock() {
			*used = Instant::now();
		}
	}

	fn gesture(&self) {
		if let Ok(mut gesture) = self.gesture.lock() {
			*gesture = Some(Instant::now());
		}
	}

	fn gestured(&self) -> bool {
		self.gesture.lock().ok().and_then(|mut gesture| gesture.take()).is_some_and(|at| at.elapsed() <= GESTURE_WITHIN)
	}

	fn idle(&self) -> bool {
		self.views.lock().map(|views| views.is_empty()).unwrap_or(true) && self.used.lock().map(|used| used.elapsed() > IDLE_STOP).unwrap_or(false)
	}

	fn show(&self, plugin: &str, view: &str, content: Option<&View>) {
		let viewer = self.viewer.lock().ok().and_then(|viewer| viewer.clone());
		if let Some(viewer) = viewer {
			viewer(json!({ "plugin": plugin, "view": view, "content": content, "closed": content.is_none() }));
		}
	}

	fn change_view(&self, plugin: &str, view: &str, change: impl FnOnce(Template, &mut View) -> bool) {
		let updated = self.views.lock().ok().and_then(|mut views| {
			let (template, current) = views.get_mut(view)?;
			change(*template, current).then(|| current.clone())
		});
		if let Some(content) = updated {
			self.show(plugin, view, Some(&content));
		}
	}

	fn set_ready(&self, ready: bool) {
		if let Ok(mut flag) = self.ready.0.lock() {
			*flag = ready;
			self.ready.1.notify_all();
		}
	}

	fn wait_ready(&self) -> bool {
		let Ok(flag) = self.ready.0.lock() else {
			return false;
		};
		self.ready.1.wait_timeout_while(flag, READY_WITHIN, |ready| !*ready).map(|(ready, _)| *ready).unwrap_or(false)
	}

	pub fn call(&self, method: &str, params: Value, within: Duration) -> Result<Value, String> {
		self.touch();
		if !self.wait_ready() {
			return Err("not ready".to_owned());
		}
		let id = self.id();
		let (sender, receiver) = mpsc::channel();
		if let Ok(mut replies) = self.replies.lock() {
			replies.insert(id, sender);
		}
		self.send(&request(id, method, params));
		let answer = receiver.recv_timeout(within).unwrap_or_else(|_| Err("timeout".to_owned()));
		if let Ok(mut replies) = self.replies.lock() {
			replies.remove(&id);
		}
		answer
	}

	fn command(&self, id: &str) -> Option<CommandDetail> {
		self.commands.lock().ok().and_then(|commands| commands.iter().find(|detail| detail.id == id).cloned())
	}

	pub fn send(&self, message: &Value) {
		if let Ok(mut writer) = self.writer.lock() {
			if let Some(stream) = writer.as_mut() {
				let mut line = message.to_string();
				line.push('\n');
				if stream.write_all(line.as_bytes()).and_then(|_| stream.flush()).is_err() {
					*writer = None;
				}
			}
		}
	}
}

type Context = (Sender<Input>, String);

struct Invocation {
	plugin: String,
	method: &'static str,
	params: Value,
	risk: Risk,
	confirm: String,
	at: Instant,
}

#[derive(Default, Clone)]
pub struct Plugins {
	handles: Arc<Mutex<HashMap<String, Arc<Handle>>>>,
	context: Arc<Mutex<Option<Context>>>,
	sessions_sent: Arc<Mutex<Option<(Instant, Value)>>>,
	invocations: Arc<Mutex<HashMap<String, Invocation>>>,
	viewer: Viewer,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogCommand {
	id: String,
	title: Text,
	subtitle: Option<Text>,
	risk: Risk,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSource {
	id: String,
	title: Text,
	keyword: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogView {
	id: String,
	title: Text,
	subtitle: Option<Text>,
	template: Template,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPlugin {
	id: String,
	name: String,
	commands: Vec<CatalogCommand>,
	sources: Vec<CatalogSource>,
	views: Vec<CatalogView>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedView {
	template: Template,
	content: View,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceResults {
	plugin: String,
	source: String,
	results: Vec<SourceResult>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedInvocation {
	token: String,
	risk: Risk,
	preview: Option<Preview>,
}

fn enabled_plugins() -> Vec<(Record, Manifest)> {
	Registry::load().plugins.into_iter().filter(|record| record.enabled && !record.crashed).filter_map(|record| load_manifest(&plugin_dir(&record.id)).ok().map(|manifest| (granted_manifest(&manifest, &record), record))).map(|(manifest, record)| (record, manifest)).collect()
}

pub fn tool_name(plugin: &str, tool: &str) -> String {
	let prefix = plugin.rsplit('.').next().unwrap_or(plugin);
	format!("{prefix}_{tool}").chars().map(|character| if character.is_ascii_alphanumeric() || character == '_' { character } else { '_' }).take(64).collect()
}

pub fn claude_tools(read_only: bool) -> Vec<ClaudeTool> {
	let mut tools: Vec<ClaudeTool> = Vec::new();
	for (record, manifest) in enabled_plugins() {
		for tool in manifest.contributes.tools.iter().filter(|tool| !read_only || tool.risk == Risk::Read) {
			let name = tool_name(&record.id, &tool.name);
			if tools.iter().any(|existing| existing.name == name) {
				continue;
			}
			tools.push(ClaudeTool { name, plugin: record.id.clone(), tool: tool.name.clone(), description: tool.description.clone(), input_schema: tool.input_schema.clone(), risk: tool.risk });
		}
	}
	tools
}

impl Plugins {
	pub fn start(&self, engine: Sender<Input>, language: String) {
		if let Ok(mut context) = self.context.lock() {
			*context = Some((engine, language));
		}
		for (record, manifest) in enabled_plugins().into_iter().filter(|(_, manifest)| manifest.activation() == Activation::Startup) {
			self.launch(record, manifest);
		}
	}

	fn launch(&self, record: Record, manifest: Manifest) -> Option<Arc<Handle>> {
		let (engine, language) = self.context.lock().ok()?.clone()?;
		let handle = Arc::new(Handle::new(manifest.reads_sessions() && record.granted.sessions.as_deref() == Some("read"), self.viewer.clone()));
		self.handles.lock().ok()?.insert(record.id.clone(), handle.clone());
		let plugins = self.clone();
		let running = handle.clone();
		thread::Builder::new().name(format!("halo-plugin-{}", record.id)).spawn(move || supervise(manifest, running, engine, language, plugins)).ok()?;
		Some(handle)
	}

	fn handle(&self, id: &str) -> Option<Arc<Handle>> {
		if let Some(handle) = self.handles.lock().ok()?.get(id).cloned() {
			return Some(handle);
		}
		let (record, manifest) = enabled_plugins().into_iter().find(|(record, _)| record.id == id)?;
		self.launch(record, manifest)
	}

	fn forget(&self, id: &str, handle: &Arc<Handle>) {
		if let Ok(mut handles) = self.handles.lock() {
			if handles.get(id).is_some_and(|current| Arc::ptr_eq(current, handle)) {
				handles.remove(id);
			}
		}
	}

	pub fn on_view(&self, viewer: impl Fn(Value) + Send + Sync + 'static) {
		if let Ok(mut slot) = self.viewer.lock() {
			*slot = Some(Arc::new(viewer));
		}
	}

	pub fn stop(&self) {
		let Ok(mut handles) = self.handles.lock() else {
			return;
		};
		for handle in handles.values() {
			handle.stopped.store(true, Ordering::SeqCst);
			handle.send(&notification("shutdown", json!({})));
		}
		handles.clear();
	}

	pub fn stop_plugin(&self, id: &str) {
		let Some(handle) = self.handles.lock().ok().and_then(|mut handles| handles.remove(id)) else {
			return;
		};
		handle.stopped.store(true, Ordering::SeqCst);
		handle.send(&notification("shutdown", json!({})));
		let deadline = Instant::now() + Duration::from_secs(5);
		while !handle.ended.load(Ordering::SeqCst) && Instant::now() < deadline {
			thread::sleep(Duration::from_millis(50));
		}
	}

	pub fn reload(&self, engine: Sender<Input>, language: String) {
		self.stop();
		self.start(engine, language);
	}

	pub fn broadcast(&self, method: &str, params: Value) {
		if let Ok(handles) = self.handles.lock() {
			for handle in handles.values() {
				handle.send(&notification(method, params.clone()));
			}
		}
	}

	pub fn sessions_changed(&self, snapshot: &halo_core::view::Snapshot) {
		let sessions: Vec<Value> = snapshot
			.sessions
			.iter()
			.map(|session| json!({ "id": session.id, "title": session.title, "project": session.project, "urgency": session.urgency, "tool": session.tool, "activeAgents": session.active_agents }))
			.collect();
		let payload = json!({ "sessions": sessions });
		let Ok(mut sent) = self.sessions_sent.lock() else {
			return;
		};
		if sent.as_ref().is_some_and(|(at, previous)| *previous == payload || at.elapsed() < Duration::from_secs(1)) {
			return;
		}
		*sent = Some((Instant::now(), payload.clone()));
		if let Ok(handles) = self.handles.lock() {
			for handle in handles.values().filter(|handle| handle.sessions) {
				handle.send(&notification("sessions.changed", payload.clone()));
			}
		}
	}

	pub fn invoke(&self, plugin: &str, item: &str, action: &str) {
		if let Some(handle) = self.handles.lock().ok().and_then(|handles| handles.get(plugin).cloned()) {
			handle.gesture();
			handle.send(&notification("action.invoke", json!({ "itemId": item, "actionId": action })));
		}
	}

	pub fn catalog(&self) -> Vec<CatalogPlugin> {
		enabled_plugins()
			.into_iter()
			.filter(|(_, manifest)| !manifest.contributes.is_empty())
			.map(|(record, manifest)| CatalogPlugin {
				id: record.id,
				name: manifest.name.clone(),
				commands: manifest.contributes.commands.iter().map(|command| CatalogCommand { id: command.id.clone(), title: command.title.clone(), subtitle: command.subtitle.clone(), risk: command.risk }).collect(),
				sources: manifest.contributes.sources.iter().map(|source| CatalogSource { id: source.id.clone(), title: source.title.clone(), keyword: source.keyword.clone() }).collect(),
				views: manifest.contributes.views.iter().map(|view| CatalogView { id: view.id.clone(), title: view.title.clone(), subtitle: view.subtitle.clone(), template: view.template }).collect(),
			})
			.collect()
	}

	pub fn command_detail(&self, plugin: &str, command: &str) -> Result<CommandDetail, String> {
		let handle = self.handle(plugin).ok_or("plugin")?;
		handle.touch();
		if !handle.wait_ready() {
			return Err("not ready".to_owned());
		}
		Ok(handle.command(command).unwrap_or(CommandDetail { id: command.to_owned(), params: Vec::new() }))
	}

	pub fn complete(&self, plugin: &str, command: &str, param: &str, value: &str, params: Value) -> Result<Vec<Suggestion>, String> {
		let handle = self.handle(plugin).ok_or("plugin")?;
		let detail = handle.command(command).ok_or("command")?;
		if !detail.params.iter().any(|entry| entry.name == param && entry.complete) {
			return Err("param".to_owned());
		}
		let answer = handle.call("command.complete", json!({ "commandId": command, "param": param, "value": value, "params": params }), COMPLETE_WITHIN)?;
		let list: Vec<Suggestion> = answer.get("suggestions").and_then(Value::as_array).map(|list| list.iter().filter_map(|entry| serde_json::from_value(entry.clone()).ok()).collect()).unwrap_or_default();
		Ok(sanitize_suggestions(list))
	}

	pub fn prepare(&self, plugin: &str, command: &str, params: Value) -> Result<PreparedInvocation, String> {
		let (_, manifest) = enabled_plugins().into_iter().find(|(record, _)| record.id == plugin).ok_or("plugin")?;
		let spec = manifest.command(command).ok_or("command")?.clone();
		let handle = self.handle(plugin).ok_or("plugin")?;
		handle.touch();
		if !handle.wait_ready() {
			return Err("not ready".to_owned());
		}
		let detail = handle.command(command).unwrap_or(CommandDetail { id: command.to_owned(), params: Vec::new() });
		let values = params.as_object().cloned().unwrap_or_default();
		if !params_valid(&detail.params, &values) {
			return Err("params".to_owned());
		}
		let preview = if spec.risk == Risk::Read {
			None
		} else {
			let answer = handle.call("command.preview", json!({ "commandId": command, "params": values }), PREVIEW_WITHIN)?;
			let preview: Preview = serde_json::from_value(answer).map_err(|error| error.to_string())?;
			Some(sanitize_preview(preview, command).ok_or("preview")?)
		};
		Ok(self.remember(plugin, "command.invoke", json!({ "commandId": command, "params": values }), spec.risk, preview))
	}

	fn remember(&self, plugin: &str, method: &'static str, params: Value, risk: Risk, preview: Option<Preview>) -> PreparedInvocation {
		let token = halo_core::wire::new_token();
		let confirm = preview.as_ref().and_then(|preview| preview.confirm.clone()).unwrap_or_default();
		if let Ok(mut invocations) = self.invocations.lock() {
			invocations.retain(|_, invocation| invocation.at.elapsed() < TOKEN_LIFETIME);
			invocations.insert(token.clone(), Invocation { plugin: plugin.to_owned(), method, params, risk, confirm, at: Instant::now() });
		}
		PreparedInvocation { token, risk, preview }
	}

	pub fn run(&self, token: &str, typed: Option<&str>) -> Result<(), String> {
		let invocation = self.invocations.lock().map_err(|error| error.to_string())?.remove(token).ok_or("token")?;
		if invocation.at.elapsed() > TOKEN_LIFETIME || !confirmation_matches(invocation.risk, &invocation.confirm, typed) {
			return Err("confirmation".to_owned());
		}
		let handle = self.handle(&invocation.plugin).ok_or("plugin")?;
		handle.touch();
		let confirmation = match invocation.risk {
			Risk::Read => Value::Null,
			Risk::Medium => json!("enter"),
			Risk::High => json!("phrase"),
		};
		let mut params = invocation.params;
		params["confirmation"] = confirmation;
		handle.gesture();
		handle.send(&notification(invocation.method, params));
		Ok(())
	}

	pub fn open_view(&self, plugin: &str, view: &str) -> Result<OpenedView, String> {
		let (_, manifest) = enabled_plugins().into_iter().find(|(record, _)| record.id == plugin).ok_or("plugin")?;
		let template = manifest.view(view).ok_or("view")?.template;
		let handle = self.handle(plugin).ok_or("plugin")?;
		let answer = handle.call("view.open", json!({ "viewId": view, "params": {} }), VIEW_WITHIN)?;
		let raw: View = serde_json::from_value(answer.get("view").cloned().unwrap_or(answer)).map_err(|error| error.to_string())?;
		let content = sanitize_view(template, raw);
		handle.views.lock().map_err(|error| error.to_string())?.insert(view.to_owned(), (template, content.clone()));
		Ok(OpenedView { template, content })
	}

	pub fn close_view(&self, plugin: &str, view: &str) -> bool {
		let Some(handle) = self.handles.lock().ok().and_then(|handles| handles.get(plugin).cloned()) else {
			return false;
		};
		let open = handle.views.lock().ok().and_then(|mut views| views.remove(view)).is_some();
		if open {
			handle.touch();
			handle.send(&notification("view.closed", json!({ "viewId": view })));
		}
		open
	}

	pub fn prepare_action(&self, plugin: &str, view: &str, action: &str, row: Option<&str>, values: Value) -> Result<PreparedInvocation, String> {
		let handle = self.handles.lock().map_err(|error| error.to_string())?.get(plugin).cloned().ok_or("plugin")?;
		let (template, content) = handle.views.lock().map_err(|error| error.to_string())?.get(view).cloned().ok_or("view")?;
		let spec = content.action(action).ok_or("action")?.clone();
		if spec.row && !row.is_some_and(|row| content.has_row(row)) {
			return Err("row".to_owned());
		}
		let values = values.as_object().cloned().unwrap_or_default();
		if template == Template::Form && !params_valid(&content.params(), &values) {
			return Err("values".to_owned());
		}
		let preview = if spec.risk == Risk::Read { None } else { Some(action_preview(&spec).ok_or("preview")?) };
		let params = json!({ "viewId": view, "actionId": action, "rowId": if spec.row { row } else { None }, "values": if template == Template::Form { Value::Object(values) } else { Value::Null } });
		Ok(self.remember(plugin, "view.action", params, spec.risk, preview))
	}

	pub fn query(&self, text: &str, only: Option<(&str, &str)>) -> Vec<SourceResults> {
		if text.trim().is_empty() && only.is_none() {
			return Vec::new();
		}
		let limit = if only.is_some() { halo_core::plugin::MAX_RESULTS } else { MIXED_RESULTS };
		let targets: Vec<(String, String)> = enabled_plugins()
			.into_iter()
			.flat_map(|(record, manifest)| manifest.contributes.sources.iter().map(|source| (record.id.clone(), source.id.clone())).collect::<Vec<_>>())
			.filter(|(plugin, source)| only.is_none_or(|(wanted, wanted_source)| wanted == plugin && wanted_source == source))
			.collect();
		let workers: Vec<_> = targets
			.into_iter()
			.filter_map(|(plugin, source)| {
				let handle = self.handle(&plugin)?;
				let query = text.to_owned();
				Some(thread::spawn(move || {
					let answer = handle.call("source.query", json!({ "sourceId": source, "query": query, "limit": limit }), QUERY_WITHIN).ok()?;
					let list: Vec<SourceResult> = answer.get("results").and_then(Value::as_array).map(|list| list.iter().filter_map(|entry| serde_json::from_value(entry.clone()).ok()).collect()).unwrap_or_default();
					let results = sanitize_results(list, limit);
					(!results.is_empty()).then_some(SourceResults { plugin, source, results })
				}))
			})
			.collect();
		workers.into_iter().filter_map(|worker| worker.join().ok().flatten()).collect()
	}

	pub fn call_tool(&self, plugin: &str, tool: &str, input: Value, origin: Value) -> Result<Value, String> {
		let (_, manifest) = enabled_plugins().into_iter().find(|(record, _)| record.id == plugin).ok_or("plugin")?;
		manifest.tool(tool).ok_or("tool")?;
		let handle = self.handle(plugin).ok_or("plugin")?;
		let answer = handle.call("tools.call", json!({ "tool": tool, "input": input, "callId": halo_core::wire::new_token(), "origin": origin }), TOOL_WITHIN)?;
		Ok(tool_result(&answer))
	}

	pub fn open(&self, plugin: &str, source: &str, result: &str) -> bool {
		let Some(handle) = self.handle(plugin) else {
			return false;
		};
		handle.touch();
		handle.gesture();
		handle.send(&notification("source.open", json!({ "sourceId": source, "resultId": result })));
		true
	}
}

enum Event {
	Line(String),
	Closed,
}

pub fn granted_manifest(manifest: &Manifest, record: &Record) -> Manifest {
	let keep = |asked: &[String], allowed: &[String]| asked.iter().filter(|value| allowed.contains(value)).cloned().collect::<Vec<_>>();
	let mut effective = manifest.clone();
	effective.permissions.network = if manifest.permissions.network.full() && record.granted.network.full() { Network::All(true) } else { Network::Hosts(keep(manifest.permissions.network.hosts(), record.granted.network.hosts())) };
	effective.permissions.read = keep(&manifest.permissions.read, &record.granted.read);
	effective.permissions.exec = keep(&manifest.permissions.exec, &record.granted.exec);
	if record.granted.sessions.as_deref() != Some("read") {
		effective.permissions.sessions = None;
	}
	effective.permissions.memory_mb = Some(manifest.memory_mb().min(record.granted.memory_mb.unwrap_or(plugin::DEFAULT_MEMORY_MB)));
	effective.max_urgency = manifest.max_urgency.max(record.granted_urgency);
	effective.contributes.commands.retain(|command| record.granted_contributes.commands.iter().any(|granted| granted.id == command.id && granted.risk >= command.risk));
	effective.contributes.sources.retain(|source| record.granted_contributes.sources.iter().any(|granted| granted.id == source.id));
	effective.contributes.views.retain(|view| record.granted_contributes.views.iter().any(|granted| granted.id == view.id));
	effective.contributes.tools.retain(|tool| record.granted_contributes.tools.iter().any(|granted| granted.name == tool.name && granted.risk >= tool.risk));
	effective
}

fn supervise(manifest: Manifest, handle: Arc<Handle>, engine: Sender<Input>, language: String, plugins: Plugins) {
	let mut crashes: VecDeque<Instant> = VecDeque::new();
	loop {
		let started = Instant::now();
		let idle = run_once(&manifest, &handle, &engine, &language);
		let _ = engine.send(Input::PluginItems { plugin: manifest.id.clone(), name: manifest.name.clone(), priority: manifest.priority, items: Vec::new() });
		if idle || handle.stopped.load(Ordering::SeqCst) {
			plugins.forget(&manifest.id, &handle);
			return;
		}
		crashes.push_back(Instant::now());
		while crashes.front().is_some_and(|at| at.elapsed() > CRASH_WINDOW) {
			crashes.pop_front();
		}
		if crashes.len() >= BACKOFF.len() {
			let mut registry = Registry::load();
			if let Some(mut stored) = registry.get(&manifest.id).cloned() {
				stored.crashed = true;
				registry.upsert(stored);
				let _ = registry.save();
			}
			plugins.forget(&manifest.id, &handle);
			return;
		}
		let wait = if started.elapsed() > CRASH_WINDOW { BACKOFF[0] } else { BACKOFF[crashes.len() - 1] };
		thread::sleep(Duration::from_secs(wait));
	}
}

fn log_line(id: &str, text: &str) {
	let directory = data_dir().join("logs");
	if fs::create_dir_all(&directory).is_err() {
		return;
	}
	let path = directory.join(format!("{id}.log"));
	if fs::metadata(&path).map(|metadata| metadata.len()).unwrap_or(0) > 1024 * 1024 {
		let _ = fs::rename(&path, directory.join(format!("{id}.1.log")));
	}
	if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
		let _ = writeln!(file, "{} {}", halo_core::time::now_ms(), text);
	}
}

fn run_once(manifest: &Manifest, handle: &Arc<Handle>, engine: &Sender<Input>, language: &str) -> bool {
	let directory = plugin_dir(&manifest.id);
	let data = plugin_data_dir(&manifest.id);
	if fs::create_dir_all(&data).is_err() {
		return false;
	}
	let environment = vec![
		("HALO_API".to_owned(), plugin::API_VERSION.to_string()),
		("HALO_LANGUAGE".to_owned(), language.to_owned()),
		("HALO_PLUGIN_DATA".to_owned(), data.display().to_string()),
	];
	let child = match sandbox::spawn(
		&format!("ClaudeHalo.Plugin.{}", manifest.id),
		&directory.join(&manifest.entry.command),
		&manifest.entry.args,
		&directory,
		&data,
		&environment,
		&Limits { memory_mb: manifest.memory_mb(), cpu_percent: CPU_PERCENT, internet: manifest.permissions.network.full() },
	) {
		Ok(child) => child,
		Err(error) => {
			log_line(&manifest.id, &format!("spawn {error}"));
			return false;
		}
	};
	let Ok(stdin) = child.stdin.try_clone() else {
		child.kill();
		return false;
	};
	if let Ok(mut writer) = handle.writer.lock() {
		*writer = Some(stdin);
	}
	let (sender, receiver) = mpsc::channel();
	let Ok(stdout) = child.stdout.try_clone() else {
		child.kill();
		return false;
	};
	thread::spawn(move || {
		let mut reader = BufReader::new(stdout);
		loop {
			let mut line = Vec::new();
			match reader.by_ref().take(MAX_LINE as u64 + 1).read_until(b'\n', &mut line) {
				Ok(0) | Err(_) => break,
				Ok(_) if line.len() > MAX_LINE => break,
				Ok(_) => {
					if sender.send(Event::Line(String::from_utf8_lossy(&line).trim().to_owned())).is_err() {
						break;
					}
				}
			}
		}
		let _ = sender.send(Event::Closed);
	});
	if let Ok(stderr) = child.stderr.try_clone() {
		let id = manifest.id.clone();
		thread::spawn(move || {
			for line in BufReader::new(stderr).lines().map_while(Result::ok) {
				log_line(&id, &line);
			}
		});
	}
	let store = data.join("store.json");
	let home = home_dir();
	let mut pending: HashMap<u64, Instant> = HashMap::new();
	let initialize = handle.id();
	handle.send(&request(initialize, "initialize", json!({ "api": plugin::API_VERSION, "supported": plugin::SUPPORTED_APIS, "haloVersion": env!("CARGO_PKG_VERSION"), "language": language, "granted": manifest.permissions })));
	pending.insert(initialize, Instant::now());
	let mut idle = false;
	let mut last_ping = Instant::now();
	let mut window = Instant::now();
	let mut count = 0usize;
	let mut flooding = 0u32;
	let mut items: Vec<Item> = Vec::new();
	let publish = |items: &[Item]| {
		let _ = engine.send(Input::PluginItems { plugin: manifest.id.clone(), name: manifest.name.clone(), priority: manifest.priority, items: items.to_vec() });
	};
	loop {
		if pending.values().any(|sent| sent.elapsed() > ANSWER_WITHIN) {
			log_line(&manifest.id, "unresponsive");
			break;
		}
		if last_ping.elapsed() >= PING_EVERY {
			let ping = handle.id();
			handle.send(&request(ping, "ping", json!({})));
			pending.insert(ping, Instant::now());
			last_ping = Instant::now();
		}
		if manifest.activation() == Activation::OnDemand && handle.idle() {
			idle = true;
			handle.send(&notification("shutdown", json!({})));
			thread::sleep(Duration::from_millis(500));
			break;
		}
		if handle.stopped.load(Ordering::SeqCst) {
			thread::sleep(Duration::from_millis(500));
			break;
		}
		let line = match receiver.recv_timeout(Duration::from_secs(1)) {
			Ok(Event::Line(line)) => line,
			Ok(Event::Closed) | Err(RecvTimeoutError::Disconnected) => break,
			Err(RecvTimeoutError::Timeout) => continue,
		};
		if window.elapsed() >= Duration::from_secs(1) {
			flooding = if count > MAX_RATE { flooding + 1 } else { 0 };
			if flooding >= 5 {
				log_line(&manifest.id, "flooding");
				break;
			}
			count = 0;
			window = Instant::now();
		}
		count += 1;
		if count > MAX_RATE || line.is_empty() {
			continue;
		}
		let Ok(message) = serde_json::from_str::<Value>(&line) else {
			continue;
		};
		let method = message.get("method").and_then(Value::as_str).unwrap_or("");
		let params = message.get("params").cloned().unwrap_or(Value::Null);
		match (method, message.get("id")) {
			("", Some(id)) => {
				let Some(id) = id.as_u64() else {
					continue;
				};
				if pending.remove(&id).is_some() && id == initialize {
					handle.set_ready(true);
				}
				if let Some(sender) = handle.replies.lock().ok().and_then(|mut replies| replies.remove(&id)) {
					let answer = match message.get("error") {
						Some(failure) => Err(failure.get("message").and_then(Value::as_str).unwrap_or("error").chars().take(200).collect()),
						None => Ok(message.get("result").cloned().unwrap_or(Value::Null)),
					};
					let _ = sender.send(answer);
				}
			}
			("commands.set", _) => {
				let list: Vec<CommandDetail> = params.get("commands").and_then(Value::as_array).map(|list| list.iter().filter_map(|value| serde_json::from_value(value.clone()).ok()).collect()).unwrap_or_default();
				if let Ok(mut commands) = handle.commands.lock() {
					*commands = sanitize_commands(manifest, list);
				}
			}
			("items.set", _) => {
				let list: Vec<Item> = params.get("items").and_then(Value::as_array).map(|list| list.iter().filter_map(|value| serde_json::from_value(value.clone()).ok()).collect()).unwrap_or_default();
				items = sanitize_all(manifest, list);
				publish(&items);
			}
			("view.update", _) => {
				let view = params.get("viewId").and_then(Value::as_str).unwrap_or("");
				let patch = params.get("patch").cloned().unwrap_or(Value::Null);
				handle.change_view(&manifest.id, view, |template, current| match patch_view(template, current, &patch) {
					Some(next) => {
						*current = next;
						true
					}
					None => false,
				});
			}
			("view.append", _) => {
				let view = params.get("viewId").and_then(Value::as_str).unwrap_or("");
				let lines: Vec<LogLine> = params.get("lines").and_then(Value::as_array).map(|list| list.iter().filter_map(|value| serde_json::from_value(value.clone()).ok()).collect()).unwrap_or_default();
				handle.change_view(&manifest.id, view, |template, current| {
					let fits = template == Template::Log && !lines.is_empty();
					if fits {
						append_lines(current, lines);
					}
					fits
				});
			}
			("items.remove", _) => {
				let ids: Vec<&str> = params.get("ids").and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
				items.retain(|item| !ids.contains(&item.id.as_str()));
				publish(&items);
			}
			("notify", _) => {
				let _ = engine.send(Input::PluginNotice { plugin: manifest.id.clone(), name: manifest.name.clone(), notice: params });
			}
			("log", _) => log_line(&manifest.id, &params.get("message").and_then(Value::as_str).unwrap_or("").chars().take(2000).collect::<String>()),
			("host.open", Some(id)) => {
				let url = params.get("url").and_then(Value::as_str).unwrap_or("");
				let reply = if !web_url(url) {
					error(id, ERROR_INVALID, "invalid params")
				} else if !handle.gestured() {
					error(id, ERROR_DENIED, "permission denied")
				} else {
					crate::native::open_url(url);
					result(id, json!({}))
				};
				handle.send(&reply);
			}
			(method @ ("host.exec" | "host.http"), Some(id)) => {
				if handle.calls.fetch_add(1, Ordering::SeqCst) >= MAX_CALLS {
					handle.calls.fetch_sub(1, Ordering::SeqCst);
					handle.send(&error(id, ERROR_FAILED, "busy"));
					continue;
				}
				let (manifest, method, id, handle, home, store) = (manifest.clone(), method.to_owned(), id.clone(), Arc::clone(handle), home.clone(), store.clone());
				thread::spawn(move || {
					let reply = match host_call(&manifest, &method, &params, &home, &store) {
						Ok(value) => result(&id, value),
						Err((code, text)) => error(&id, code, &text),
					};
					handle.calls.fetch_sub(1, Ordering::SeqCst);
					handle.send(&reply);
				});
			}
			(method, Some(id)) if method.starts_with("host.") => {
				let reply = match host_call(manifest, method, &params, &home, &store) {
					Ok(value) => result(id, value),
					Err((code, text)) => error(id, code, &text),
				};
				handle.send(&reply);
			}
			(_, Some(id)) => handle.send(&error(id, ERROR_UNKNOWN_METHOD, "unknown method")),
			_ => {}
		}
	}
	handle.set_ready(false);
	if let Ok(mut replies) = handle.replies.lock() {
		replies.clear();
	}
	let closed: Vec<String> = handle.views.lock().map(|mut views| views.drain().map(|(view, _)| view).collect()).unwrap_or_default();
	for view in closed {
		handle.show(&manifest.id, &view, None);
	}
	if let Ok(mut writer) = handle.writer.lock() {
		*writer = None;
	}
	child.kill();
	child.wait();
	handle.ended.store(true, Ordering::SeqCst);
	idle
}

pub fn locales() -> Value {
	let mut all = serde_json::Map::new();
	for record in Registry::load().plugins.iter().filter(|record| record.enabled) {
		let directory = plugin_dir(&record.id);
		let Ok(manifest) = load_manifest(&directory) else {
			continue;
		};
		let mut catalogs = serde_json::Map::new();
		for (language, path) in &manifest.locales {
			if let Some(messages) = fs::read_to_string(directory.join(path)).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok()) {
				catalogs.insert(language.clone(), messages);
			}
		}
		all.insert(record.id.clone(), Value::Object(catalogs));
	}
	Value::Object(all)
}

fn temporary_dir() -> io::Result<PathBuf> {
	let directory = data_dir().join("staging").join(halo_core::wire::new_token());
	fs::create_dir_all(&directory)?;
	Ok(directory)
}

fn extract(archive: &Path, target: &Path) -> Result<(), String> {
	let file = File::open(archive).map_err(|error| error.to_string())?;
	let mut zip = zip::ZipArchive::new(file).map_err(|error| error.to_string())?;
	for index in 0..zip.len() {
		let mut entry = zip.by_index(index).map_err(|error| error.to_string())?;
		let Some(relative) = entry.enclosed_name() else {
			return Err(entry.name().map_err(|error| error.to_string())?.into_owned());
		};
		let path = target.join(relative);
		if entry.is_dir() {
			fs::create_dir_all(&path).map_err(|error| error.to_string())?;
			continue;
		}
		if let Some(parent) = path.parent() {
			fs::create_dir_all(parent).map_err(|error| error.to_string())?;
		}
		let mut output = File::create(&path).map_err(|error| error.to_string())?;
		io::copy(&mut entry, &mut output).map_err(|error| error.to_string())?;
	}
	Ok(())
}

fn download(url: &str, target: &Path) -> Result<(), String> {
	if !url.starts_with("https://") {
		return Err(url.to_owned());
	}
	let response = ureq::get(url).timeout(Duration::from_secs(120)).call().map_err(|error| error.to_string())?;
	let mut bytes = Vec::new();
	response.into_reader().take(50 * 1024 * 1024).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
	fs::write(target, bytes).map_err(|error| error.to_string())
}

fn sha256(path: &Path) -> Result<String, String> {
	use sha2::{Digest, Sha256};
	let bytes = fs::read(path).map_err(|error| error.to_string())?;
	Ok(Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect())
}

fn locate(staging: &Path) -> Option<PathBuf> {
	if staging.join(MANIFEST_FILE).is_file() {
		return Some(staging.to_path_buf());
	}
	let children: Vec<PathBuf> = fs::read_dir(staging).ok()?.flatten().map(|entry| entry.path()).filter(|path| path.is_dir()).collect();
	match children.as_slice() {
		[single] if single.join(MANIFEST_FILE).is_file() => Some(single.clone()),
		_ => None,
	}
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
	fs::create_dir_all(to)?;
	for entry in fs::read_dir(from)?.flatten() {
		let path = entry.path();
		let target = to.join(entry.file_name());
		if path.is_dir() {
			copy_tree(&path, &target)?;
		} else {
			fs::copy(&path, &target)?;
		}
	}
	Ok(())
}

pub struct Prepared {
	pub directory: PathBuf,
	pub manifest: Manifest,
	pub signer: Option<package::Signer>,
	staging: Option<PathBuf>,
}

impl Drop for Prepared {
	fn drop(&mut self) {
		if let Some(staging) = &self.staging {
			let _ = fs::remove_dir_all(staging);
		}
	}
}

pub fn prepare(source: &str, expected: Option<&str>) -> Result<Prepared, String> {
	let local = Path::new(source);
	let (archive, staging) = if source.starts_with("https://") {
		let staging = temporary_dir().map_err(|error| error.to_string())?;
		let archive = staging.join("plugin.zip");
		download(source, &archive)?;
		(Some(archive), Some(staging))
	} else if local.is_file() {
		(Some(local.to_path_buf()), Some(temporary_dir().map_err(|error| error.to_string())?))
	} else if local.is_dir() {
		(None, None)
	} else {
		return Err(source.to_owned());
	};
	if let (Some(expected), Some(archive)) = (expected, &archive) {
		if !sha256(archive)?.eq_ignore_ascii_case(expected) {
			if let Some(staging) = &staging {
				let _ = fs::remove_dir_all(staging);
			}
			return Err("sha256".to_owned());
		}
	}
	let root = match (&archive, &staging) {
		(Some(archive), Some(staging)) => {
			let unpacked = staging.join("unpacked");
			extract(archive, &unpacked)?;
			unpacked
		}
		_ => local.to_path_buf(),
	};
	let directory = locate(&root).ok_or_else(|| MANIFEST_FILE.to_owned())?;
	let manifest = load_manifest(&directory)?;
	if !directory.join(&manifest.entry.command).is_file() {
		return Err(manifest.entry.command.clone());
	}
	let signer = package::verify(&directory)?;
	if archive.is_some() && signer.is_none() {
		return Err("unsigned".to_owned());
	}
	Ok(Prepared { directory, manifest, signer, staging })
}

pub fn commit(prepared: &Prepared, source: &str, origin: Option<&str>) -> Result<(), String> {
	let mut registry = Registry::load();
	let previous = registry.get(&prepared.manifest.id).cloned();
	package::trust(previous.as_ref().and_then(|record| record.key.as_deref()), prepared.signer.as_ref())?;
	let target = plugin_dir(&prepared.manifest.id);
	if target.exists() {
		fs::remove_dir_all(&target).map_err(|error| error.to_string())?;
	}
	copy_tree(&prepared.directory, &target).map_err(|error| error.to_string())?;
	registry.upsert(Record {
		id: prepared.manifest.id.clone(),
		version: prepared.manifest.version.clone(),
		enabled: previous.as_ref().is_none_or(|record| record.enabled),
		source: source.to_owned(),
		granted: prepared.manifest.permissions.clone(),
		granted_urgency: prepared.manifest.max_urgency,
		crashed: false,
		granted_contributes: prepared.manifest.contributes.clone(),
		key: prepared.signer.as_ref().map(|signer| signer.key.to_file()),
		registry: origin.map(str::to_owned).or_else(|| previous.and_then(|record| record.registry)),
		pending: None,
	});
	registry.save().map_err(|error| error.to_string())
}

pub fn consent_needed(manifest: &Manifest, previous: Option<&Record>) -> bool {
	previous.is_none_or(|record| manifest.widens(&record.granted, record.granted_urgency) || manifest.contributes_more(&record.granted_contributes))
}

pub fn install_listing(registry: &str, id: &str) -> Result<String, String> {
	let listing = crate::registry::catalog().into_iter().find(|listing| listing.registry == registry && listing.id == id).ok_or("plugin")?;
	let prepared = prepare(&listing.version.url, Some(&listing.version.sha256))?;
	if prepared.manifest.id != listing.id || prepared.signer.as_ref().map(|signer| signer.key.encoded()) != halo_core::signing::PublicKey::parse(&listing.version.key).map(|key| key.encoded()) {
		return Err("index".to_owned());
	}
	commit(&prepared, &listing.version.url, Some(registry))?;
	Ok(prepared.manifest.version.clone())
}

pub fn apply_pending(id: &str) -> Result<String, String> {
	let pending = Registry::load().get(id).and_then(|record| record.pending.clone()).ok_or("pending")?;
	let prepared = prepare(&pending.url, Some(&pending.sha256))?;
	if prepared.manifest.id != id {
		return Err("index".to_owned());
	}
	commit(&prepared, &pending.url, None)?;
	Ok(prepared.manifest.version.clone())
}

pub fn check_updates(before_install: &dyn Fn(&str)) -> Vec<Checked> {
	let catalog = crate::registry::catalog();
	let mut outcomes = Vec::new();
	for record in Registry::load().plugins {
		let Some(listing) = catalog.iter().find(|listing| Some(&listing.registry) == record.registry.as_ref() && listing.id == record.id) else {
			continue;
		};
		let offered = &listing.version;
		if !halo_core::update::is_newer(&offered.version, &record.version) || record.pending.as_ref().is_some_and(|pending| pending.version == offered.version) {
			continue;
		}
		let outcome = match prepare(&offered.url, Some(&offered.sha256)) {
			Ok(prepared) if prepared.manifest.id == record.id => {
				let same_key = package::trust(record.key.as_deref(), prepared.signer.as_ref()).is_ok();
				if same_key && !consent_needed(&prepared.manifest, Some(&record)) {
					before_install(&record.id);
					match commit(&prepared, &offered.url, None) {
						Ok(()) => Checked::Updated(record.id.clone(), offered.version.clone()),
						Err(error) => Checked::Failed(record.id.clone(), error),
					}
				} else if same_key {
					let mut registry = Registry::load();
					let mut stored = record.clone();
					stored.pending = Some(Pending { version: offered.version.clone(), url: offered.url.clone(), sha256: offered.sha256.clone(), permissions: prepared.manifest.permissions.clone(), max_urgency: prepared.manifest.max_urgency, contributes: prepared.manifest.contributes.clone() });
					registry.upsert(stored);
					match registry.save() {
						Ok(()) => Checked::Waiting(record.id.clone(), offered.version.clone()),
						Err(error) => Checked::Failed(record.id.clone(), error.to_string()),
					}
				} else {
					Checked::Failed(record.id.clone(), "key".to_owned())
				}
			}
			Ok(_) => Checked::Failed(record.id.clone(), "index".to_owned()),
			Err(error) => Checked::Failed(record.id.clone(), error),
		};
		outcomes.push(outcome);
	}
	outcomes
}

pub fn log_tail(id: &str, count: usize) -> Vec<String> {
	let directory = data_dir().join("logs");
	let mut lines: Vec<String> = [directory.join(format!("{id}.1.log")), directory.join(format!("{id}.log"))].iter().filter_map(|path| fs::read_to_string(path).ok()).flat_map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>()).collect();
	let skip = lines.len().saturating_sub(count);
	lines.drain(..skip);
	lines
}

pub fn remove(id: &str) -> io::Result<bool> {
	let mut registry = Registry::load();
	if registry.get(id).is_none() {
		return Ok(false);
	}
	registry.plugins.retain(|record| record.id != id);
	registry.save()?;
	secrets::clear(id, &plugin_data_dir(id).join("store.json"));
	let logs = data_dir().join("logs");
	for path in [logs.join(format!("{id}.log")), logs.join(format!("{id}.1.log"))] {
		let _ = fs::remove_file(path);
	}
	for directory in [plugin_dir(id), plugin_data_dir(id)] {
		if directory.exists() {
			fs::remove_dir_all(directory)?;
		}
	}
	sandbox::delete_profile(&format!("ClaudeHalo.Plugin.{id}"));
	Ok(true)
}

pub fn teardown(dry_run: bool, keep_data: bool, removed: impl Fn(&str)) -> bool {
	if keep_data {
		return true;
	}
	let mut status = true;
	for record in Registry::load().plugins {
		removed(&record.id);
		if !dry_run && remove(&record.id).is_err() {
			status = false;
		}
	}
	status
}

pub fn set_enabled(id: &str, enabled: bool) -> io::Result<bool> {
	let mut registry = Registry::load();
	let Some(mut record) = registry.get(id).cloned() else {
		return Ok(false);
	};
	record.enabled = enabled;
	record.crashed = false;
	registry.upsert(record);
	registry.save()?;
	Ok(true)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
	tauri::async_runtime::spawn_blocking(work).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn plugin_catalog(shared: tauri::State<'_, Arc<crate::gui::Shared>>) -> Result<Vec<CatalogPlugin>, String> {
	let plugins = shared.plugins.clone();
	blocking(move || Ok(plugins.catalog())).await
}

#[tauri::command]
pub async fn plugin_command(shared: tauri::State<'_, Arc<crate::gui::Shared>>, plugin: String, command: String) -> Result<CommandDetail, String> {
	let plugins = shared.plugins.clone();
	blocking(move || plugins.command_detail(&plugin, &command)).await
}

#[tauri::command]
pub async fn plugin_complete(shared: tauri::State<'_, Arc<crate::gui::Shared>>, plugin: String, command: String, param: String, value: String, params: Value) -> Result<Vec<Suggestion>, String> {
	let plugins = shared.plugins.clone();
	blocking(move || plugins.complete(&plugin, &command, &param, &value, params)).await
}

#[tauri::command]
pub async fn plugin_prepare(shared: tauri::State<'_, Arc<crate::gui::Shared>>, plugin: String, command: String, params: Value) -> Result<PreparedInvocation, String> {
	let plugins = shared.plugins.clone();
	blocking(move || plugins.prepare(&plugin, &command, params)).await
}

#[tauri::command]
pub async fn plugin_run(shared: tauri::State<'_, Arc<crate::gui::Shared>>, token: String, confirmation: Option<String>) -> Result<bool, String> {
	let plugins = shared.plugins.clone();
	blocking(move || plugins.run(&token, confirmation.as_deref()).map(|_| true)).await
}

#[tauri::command]
pub async fn plugin_query(shared: tauri::State<'_, Arc<crate::gui::Shared>>, query: String, plugin: Option<String>, source: Option<String>) -> Result<Vec<SourceResults>, String> {
	let plugins = shared.plugins.clone();
	blocking(move || Ok(plugins.query(&query, plugin.as_deref().zip(source.as_deref())))).await
}

#[tauri::command]
pub async fn plugin_open(shared: tauri::State<'_, Arc<crate::gui::Shared>>, plugin: String, source: String, result: String) -> Result<bool, String> {
	let plugins = shared.plugins.clone();
	blocking(move || Ok(plugins.open(&plugin, &source, &result))).await
}

#[tauri::command]
pub async fn plugin_view_open(shared: tauri::State<'_, Arc<crate::gui::Shared>>, plugin: String, view: String) -> Result<OpenedView, String> {
	let plugins = shared.plugins.clone();
	blocking(move || plugins.open_view(&plugin, &view)).await
}

#[tauri::command]
pub async fn plugin_view_close(shared: tauri::State<'_, Arc<crate::gui::Shared>>, plugin: String, view: String) -> Result<bool, String> {
	let plugins = shared.plugins.clone();
	blocking(move || Ok(plugins.close_view(&plugin, &view))).await
}

#[tauri::command]
pub async fn plugin_view_prepare(shared: tauri::State<'_, Arc<crate::gui::Shared>>, plugin: String, view: String, action: String, row: Option<String>, values: Value) -> Result<PreparedInvocation, String> {
	let plugins = shared.plugins.clone();
	blocking(move || plugins.prepare_action(&plugin, &view, &action, row.as_deref(), values)).await
}

#[cfg(all(test, windows))]
mod tests {
	use std::fs;
	use std::path::{Path, PathBuf};
	use std::process::Command;
	use std::sync::mpsc;
	use std::time::Duration;

	use halo_core::plugin::{Manifest, Risk, ERROR_DENIED};
	use serde_json::json;

	use super::{commit, find_executable, host_call, plugin_dir, prepare, remove, run_command, web_url, Handle, Plugins, Registry};
	use crate::engine::Input;

	fn example() -> PathBuf {
		let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
		let status = Command::new(env!("CARGO")).args(["build", "-q", "-p", "hello-plugin"]).current_dir(&root).status().unwrap();
		assert!(status.success());
		let target = std::env::var("CARGO_TARGET_DIR").map(PathBuf::from).unwrap_or_else(|_| root.join("target"));
		target.join("debug").join("hello-plugin.exe")
	}

	#[test]
	fn host_calls_follow_the_granted_permissions() {
		let manifest = Manifest::parse(r#"{ "api": 1, "id": "dev.example.calls", "name": "Calls", "version": "1.0.0", "entry": { "command": "a.exe" }, "permissions": { "read": ["~/allowed/*.txt"] } }"#).unwrap();
		let home = tempfile::tempdir().unwrap();
		fs::create_dir_all(home.path().join("allowed")).unwrap();
		fs::write(home.path().join("allowed").join("a.txt"), "hello").unwrap();
		fs::write(home.path().join("secret.txt"), "no").unwrap();
		let store = home.path().join("store.json");
		let read = |path: PathBuf| host_call(&manifest, "host.read", &json!({ "path": path.display().to_string() }), home.path(), &store);
		assert_eq!(read(home.path().join("allowed").join("a.txt")).unwrap()["text"], "hello");
		assert_eq!(read(home.path().join("secret.txt")).unwrap_err().0, ERROR_DENIED);
		assert_eq!(host_call(&manifest, "host.exec", &json!({ "command": "cmd" }), home.path(), &store).unwrap_err().0, ERROR_DENIED);
		assert_eq!(host_call(&manifest, "host.http", &json!({ "url": "https://example.com" }), home.path(), &store).unwrap_err().0, ERROR_DENIED);
		host_call(&manifest, "host.store.set", &json!({ "key": "k", "value": 3 }), home.path(), &store).unwrap();
		assert_eq!(host_call(&manifest, "host.store.get", &json!({ "key": "k" }), home.path(), &store).unwrap()["value"], 3);
	}

	#[test]
	fn exec_finds_batch_commands_on_the_path() {
		let folder = tempfile::tempdir().unwrap();
		let directories = [folder.path().to_path_buf()];
		let batch = folder.path().join("tool").with_extension("cmd");
		fs::write(&batch, "@echo %*").unwrap();
		let found = find_executable("tool", &directories).unwrap();
		assert_eq!(found, batch);
		let output = run_command(&found, &["--json".to_owned(), "said=two words".to_owned()], Duration::from_secs(10)).unwrap();
		assert_eq!(output["code"], 0);
		assert!(output["stdout"].as_str().unwrap().contains("said=two words"));
		let program = folder.path().join("tool").with_extension("exe");
		fs::write(&program, "").unwrap();
		assert_eq!(find_executable("tool", &directories), Some(program));
		assert_eq!(find_executable("missing", &directories), None);
		assert_eq!(find_executable(&batch.display().to_string(), &directories), None);
	}

	#[test]
	fn a_page_opens_only_from_a_web_address_right_after_a_user_action() {
		assert!(web_url("http://10.0.0.1:9310/login#code=abc&next=%2F"));
		assert!(web_url("https://example.com/page"));
		assert!(!web_url("file:///C:/Windows/notepad.exe"));
		assert!(!web_url("https://example.com/a b"));
		let handle = Handle::new(false, Default::default());
		assert!(!handle.gestured());
		handle.gesture();
		assert!(handle.gestured());
		assert!(!handle.gestured());
	}

	#[test]
	fn the_example_plugin_runs_sandboxed_end_to_end() {
		let exe = example();
		let data = tempfile::tempdir().unwrap();
		unsafe {
			std::env::set_var("LOCALAPPDATA", data.path());
		}
		let source = tempfile::tempdir().unwrap();
		let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("examples").join("hello-plugin").join("plugin");
		fs::copy(folder.join("halo-plugin.json"), source.path().join("halo-plugin.json")).unwrap();
		fs::create_dir_all(source.path().join("locales")).unwrap();
		for name in ["en.json", "fr.json"] {
			fs::copy(folder.join("locales").join(name), source.path().join("locales").join(name)).unwrap();
		}
		fs::copy(&exe, source.path().join("hello-plugin.exe")).unwrap();
		let prepared = prepare(&source.path().display().to_string(), None).unwrap();
		commit(&prepared, "test", None).unwrap();
		assert!(super::teardown(false, true, |_| {}));
		assert!(plugin_dir("dev.claudehalo.hello").is_dir());
		assert!(Registry::load().get("dev.claudehalo.hello").is_some_and(|record| record.enabled));
		let (sender, receiver) = mpsc::channel();
		let plugins = Plugins::default();
		plugins.start(sender, "fr".to_owned());
		let first = receiver.recv_timeout(Duration::from_secs(20)).unwrap();
		let Input::PluginItems { plugin, items, .. } = first else { panic!("items expected") };
		assert_eq!(plugin, "dev.claudehalo.hello");
		assert_eq!(items[0].id, "hello");
		plugins.invoke("dev.claudehalo.hello", "hello", "wave");
		let mut noticed = false;
		let mut counted = false;
		for _ in 0..4 {
			match receiver.recv_timeout(Duration::from_secs(10)) {
				Ok(Input::PluginNotice { .. }) => noticed = true,
				Ok(Input::PluginItems { items, .. }) => counted |= serde_json::to_value(&items[0].meta).unwrap()["params"]["count"] == 1,
				_ => {}
			}
			if noticed && counted {
				break;
			}
		}
		assert!(noticed && counted);
		let catalog = plugins.catalog();
		assert_eq!(catalog[0].commands.len(), 3);
		assert_eq!(catalog[0].sources[0].keyword, "hello");
		assert_eq!(catalog[0].views[0].id, "languages");
		assert_eq!(plugins.command_detail("dev.claudehalo.hello", "greet").unwrap().params[0].name, "name");
		let suggestions = plugins.complete("dev.claudehalo.hello", "greet", "name", "gr", json!({})).unwrap();
		assert_eq!(suggestions[0].value, "Grace");
		assert!(plugins.prepare("dev.claudehalo.hello", "greet", json!({})).is_err());
		let greet = plugins.prepare("dev.claudehalo.hello", "greet", json!({ "name": "Ada" })).unwrap();
		assert_eq!(greet.risk, Risk::Medium);
		assert_eq!(serde_json::to_value(&greet.preview.as_ref().unwrap().summary).unwrap()["params"]["name"], "Ada");
		plugins.run(&greet.token, None).unwrap();
		assert!(plugins.run(&greet.token, None).is_err());
		let greeted = (0..4).any(|_| matches!(receiver.recv_timeout(Duration::from_secs(10)), Ok(Input::PluginNotice { notice, .. }) if notice["title"]["params"]["name"] == "Ada"));
		assert!(greeted);
		let forget = plugins.prepare("dev.claudehalo.hello", "forget", json!({})).unwrap();
		assert_eq!(forget.preview.as_ref().unwrap().confirm.as_deref(), Some("forget"));
		assert!(plugins.run(&forget.token, Some("yes")).is_err());
		let results = plugins.query("bon", None);
		assert_eq!(results[0].results[0].id, "bonjour");
		assert_eq!(plugins.query("o", Some(("dev.claudehalo.hello", "greetings")))[0].results.len(), 7);
		assert!(plugins.query("o", None)[0].results.len() <= 3);
		let (shown, views) = mpsc::channel();
		plugins.on_view(move |payload| {
			let _ = shown.send(payload);
		});
		let opened = plugins.open_view("dev.claudehalo.hello", "languages").unwrap();
		assert_eq!(opened.content.rows.len(), 8);
		assert!(plugins.prepare_action("dev.claudehalo.hello", "languages", "say", Some("nope"), json!({})).is_err());
		let say = plugins.prepare_action("dev.claudehalo.hello", "languages", "say", Some("hola"), json!({})).unwrap();
		assert_eq!(say.risk, Risk::Read);
		plugins.run(&say.token, None).unwrap();
		let update = views.recv_timeout(Duration::from_secs(10)).unwrap();
		assert_eq!(update["content"]["status"]["text"]["params"]["word"], "hola");
		assert!(plugins.close_view("dev.claudehalo.hello", "languages"));
		let tools = super::claude_tools(true);
		assert_eq!(tools.iter().map(|tool| tool.name.as_str()).collect::<Vec<_>>(), ["hello_translate"]);
		assert_eq!(super::claude_tools(false).len(), 2);
		let translated = plugins.call_tool("dev.claudehalo.hello", "translate", json!({ "language": "Español" }), json!({ "kind": "task", "id": 1 })).unwrap();
		assert_eq!(translated["content"][0]["text"], "In Español: hola");
		assert_eq!(translated["isError"], false);
		assert!(plugins.call_tool("dev.claudehalo.hello", "unknown", json!({}), json!(null)).is_err());
		assert!(plugins.prepare_action("dev.claudehalo.hello", "languages", "say", Some("hola"), json!({})).is_err());
		plugins.stop_plugin("dev.claudehalo.hello");
		assert!(remove("dev.claudehalo.hello").unwrap());
		assert!(!plugin_dir("dev.claudehalo.hello").exists());
	}
}