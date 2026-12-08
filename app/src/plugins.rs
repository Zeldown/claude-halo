use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use halo_core::model::Urgency;
use halo_core::plugin::{
	self, error, exec_allowed, host_allowed, notification, read_allowed, request, result, sanitize_all, Item, Manifest, Permissions, ERROR_DENIED, ERROR_FAILED, ERROR_INVALID,
	ERROR_UNKNOWN_METHOD, MANIFEST_FILE,
};
use halo_core::wire::{data_dir, home_dir};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::engine::Input;
use crate::sandbox::{self, Limits};

const MAX_LINE: usize = 256 * 1024;
const MAX_PAYLOAD: usize = 1024 * 1024;
const MAX_RATE: usize = 20;
const PING_EVERY: Duration = Duration::from_secs(30);
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
const BACKOFF: [u64; 3] = [1, 5, 30];
const CRASH_WINDOW: Duration = Duration::from_secs(600);
const CPU_PERCENT: u32 = 10;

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
			run_command(&command, &arguments, timeout)
		}
		"host.http" => {
			let url = text("url").ok_or_else(invalid)?;
			if !host_allowed(&manifest.permissions, &url) {
				return Err(denied());
			}
			http(params, &url)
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

fn run_command(command: &str, arguments: &[String], timeout: Duration) -> Result<Value, (i64, String)> {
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

pub struct Handle {
	writer: Arc<Mutex<Option<File>>>,
	sessions: bool,
	stopped: std::sync::atomic::AtomicBool,
}

impl Handle {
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

#[derive(Default, Clone)]
pub struct Plugins {
	handles: Arc<Mutex<HashMap<String, Arc<Handle>>>>,
	sessions_sent: Arc<Mutex<Option<(Instant, Value)>>>,
}

impl Plugins {
	pub fn start(&self, engine: Sender<Input>, language: String) {
		let registry = Registry::load();
		for record in registry.plugins.iter().filter(|record| record.enabled && !record.crashed) {
			let Ok(manifest) = load_manifest(&plugin_dir(&record.id)) else {
				continue;
			};
			let handle = Arc::new(Handle { writer: Arc::new(Mutex::new(None)), sessions: manifest.reads_sessions() && record.granted.sessions.as_deref() == Some("read"), stopped: std::sync::atomic::AtomicBool::new(false) });
			if let Ok(mut handles) = self.handles.lock() {
				handles.insert(record.id.clone(), handle.clone());
			}
			let engine = engine.clone();
			let language = language.clone();
			let granted = record.clone();
			let _ = thread::Builder::new().name(format!("halo-plugin-{}", record.id)).spawn(move || supervise(manifest, granted, handle, engine, language));
		}
	}

	pub fn stop(&self) {
		let Ok(mut handles) = self.handles.lock() else {
			return;
		};
		for handle in handles.values() {
			handle.stopped.store(true, std::sync::atomic::Ordering::SeqCst);
			handle.send(&notification("shutdown", json!({})));
		}
		handles.clear();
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
			handle.send(&notification("action.invoke", json!({ "itemId": item, "actionId": action })));
		}
	}
}

enum Event {
	Line(String),
	Closed,
}

fn granted_manifest(manifest: &Manifest, record: &Record) -> Manifest {
	let keep = |asked: &[String], allowed: &[String]| asked.iter().filter(|value| allowed.contains(value)).cloned().collect::<Vec<_>>();
	let mut effective = manifest.clone();
	effective.permissions.network = keep(&manifest.permissions.network, &record.granted.network);
	effective.permissions.read = keep(&manifest.permissions.read, &record.granted.read);
	effective.permissions.exec = keep(&manifest.permissions.exec, &record.granted.exec);
	if record.granted.sessions.as_deref() != Some("read") {
		effective.permissions.sessions = None;
	}
	effective.permissions.memory_mb = Some(manifest.memory_mb().min(record.granted.memory_mb.unwrap_or(plugin::DEFAULT_MEMORY_MB)));
	effective.max_urgency = manifest.max_urgency.max(record.granted_urgency);
	effective
}

fn supervise(manifest: Manifest, record: Record, handle: Arc<Handle>, engine: Sender<Input>, language: String) {
	let manifest = granted_manifest(&manifest, &record);
	let mut crashes: VecDeque<Instant> = VecDeque::new();
	loop {
		let started = Instant::now();
		run_once(&manifest, &handle, &engine, &language);
		let _ = engine.send(Input::PluginItems { plugin: manifest.id.clone(), name: manifest.name.clone(), priority: manifest.priority, items: Vec::new() });
		if handle.stopped.load(std::sync::atomic::Ordering::SeqCst) {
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

fn run_once(manifest: &Manifest, handle: &Handle, engine: &Sender<Input>, language: &str) {
	let directory = plugin_dir(&manifest.id);
	let data = plugin_data_dir(&manifest.id);
	if fs::create_dir_all(&data).is_err() {
		return;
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
		&Limits { memory_mb: manifest.memory_mb(), cpu_percent: CPU_PERCENT },
	) {
		Ok(child) => child,
		Err(error) => {
			log_line(&manifest.id, &format!("spawn {error}"));
			return;
		}
	};
	let Ok(stdin) = child.stdin.try_clone() else {
		child.kill();
		return;
	};
	if let Ok(mut writer) = handle.writer.lock() {
		*writer = Some(stdin);
	}
	let (sender, receiver) = mpsc::channel();
	let Ok(stdout) = child.stdout.try_clone() else {
		child.kill();
		return;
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
	let mut next_id = 1u64;
	let mut pending: HashMap<u64, Instant> = HashMap::new();
	handle.send(&request(next_id, "initialize", json!({ "api": plugin::API_VERSION, "haloVersion": env!("CARGO_PKG_VERSION"), "language": language, "granted": manifest.permissions })));
	pending.insert(next_id, Instant::now());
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
			next_id += 1;
			handle.send(&request(next_id, "ping", json!({})));
			pending.insert(next_id, Instant::now());
			last_ping = Instant::now();
		}
		if handle.stopped.load(std::sync::atomic::Ordering::SeqCst) {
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
				if let Some(id) = id.as_u64() {
					pending.remove(&id);
				}
			}
			("items.set", _) => {
				let list: Vec<Item> = params.get("items").and_then(Value::as_array).map(|list| list.iter().filter_map(|value| serde_json::from_value(value.clone()).ok()).collect()).unwrap_or_default();
				items = sanitize_all(manifest, list);
				publish(&items);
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
	if let Ok(mut writer) = handle.writer.lock() {
		*writer = None;
	}
	child.kill();
	child.wait();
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
	Ok(Prepared { directory, manifest, staging })
}

pub fn commit(prepared: &Prepared, source: &str) -> io::Result<()> {
	let target = plugin_dir(&prepared.manifest.id);
	if target.exists() {
		fs::remove_dir_all(&target)?;
	}
	copy_tree(&prepared.directory, &target)?;
	let mut registry = Registry::load();
	registry.upsert(Record {
		id: prepared.manifest.id.clone(),
		version: prepared.manifest.version.clone(),
		enabled: true,
		source: source.to_owned(),
		granted: prepared.manifest.permissions.clone(),
		granted_urgency: prepared.manifest.max_urgency,
		crashed: false,
	});
	registry.save()
}

pub fn remove(id: &str) -> io::Result<bool> {
	let mut registry = Registry::load();
	if registry.get(id).is_none() {
		return Ok(false);
	}
	registry.plugins.retain(|record| record.id != id);
	registry.save()?;
	for directory in [plugin_dir(id), plugin_data_dir(id)] {
		if directory.exists() {
			fs::remove_dir_all(directory)?;
		}
	}
	sandbox::delete_profile(&format!("ClaudeHalo.Plugin.{id}"));
	Ok(true)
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


#[cfg(all(test, windows))]
mod tests {
	use std::fs;
	use std::path::{Path, PathBuf};
	use std::process::Command;
	use std::sync::mpsc;
	use std::time::Duration;

	use halo_core::plugin::{Manifest, ERROR_DENIED};
	use serde_json::json;

	use super::{commit, host_call, plugin_dir, prepare, remove, Plugins, Registry};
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
		commit(&prepared, "test").unwrap();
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
		plugins.broadcast("shutdown", json!({}));
		std::thread::sleep(Duration::from_millis(500));
		assert!(remove("dev.claudehalo.hello").unwrap());
		assert!(!plugin_dir("dev.claudehalo.hello").exists());
	}
}