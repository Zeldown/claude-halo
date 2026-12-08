use std::collections::hash_map::RandomState;
use std::fs::{self, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::thread;

use interprocess::local_socket::{prelude::*, GenericNamespaced, ListenerOptions, Stream};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROTOCOL_VERSION: u32 = 1;
pub const SPOOL_LIMIT_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvelopeKind {
	Hook,
	Statusline,
	Control,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Envelope {
	pub v: u32,
	pub kind: EnvelopeKind,
	pub at: i64,
	pub config_dir: String,
	pub claude_pid: Option<u32>,
	pub wait: bool,
	pub payload: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reply {
	pub token: String,
	pub output: Option<Value>,
}

pub struct Responder {
	reader: BufReader<Stream>,
}

impl Responder {
	pub fn reply(mut self, reply: &Reply) -> io::Result<()> {
		let mut line = serde_json::to_vec(reply)?;
		line.push(b'\n');
		self.reader.get_mut().write_all(&line)?;
		self.reader.get_mut().flush()
	}
}

pub fn pipe_name() -> String {
	let user = std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_else(|_| "user".to_owned());
	let clean: String = user.chars().map(|character| if character.is_ascii_alphanumeric() { character.to_ascii_lowercase() } else { '_' }).collect();
	format!("claude-halo-{clean}")
}

pub fn data_dir() -> PathBuf {
	if let Ok(local) = std::env::var("LOCALAPPDATA") {
		return PathBuf::from(local).join("ClaudeHalo");
	}
	let home = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".to_owned()));
	if cfg!(target_os = "macos") {
		return home.join("Library").join("Application Support").join("ClaudeHalo");
	}
	home.join(".local").join("state").join("claude-halo")
}

pub fn default_config_dir() -> PathBuf {
	if let Ok(directory) = std::env::var("CLAUDE_CONFIG_DIR") {
		if !directory.trim().is_empty() {
			return PathBuf::from(directory);
		}
	}
	home_dir().join(".claude")
}

pub fn home_dir() -> PathBuf {
	std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("."))
}

pub fn new_token() -> String {
	let mut output = String::new();
	for round in 0..2u64 {
		let mut hasher = RandomState::new().build_hasher();
		hasher.write_u64(round);
		hasher.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|duration| duration.as_nanos()).unwrap_or(0));
		hasher.write_u32(std::process::id());
		output.push_str(&format!("{:016x}", hasher.finish()));
	}
	output
}

pub fn read_token(directory: &Path) -> Option<String> {
	fs::read_to_string(directory.join("token")).ok().map(|text| text.trim().to_owned()).filter(|text| !text.is_empty())
}

pub fn write_token(directory: &Path, token: &str) -> io::Result<()> {
	fs::create_dir_all(directory)?;
	fs::write(directory.join("token"), token)
}

pub fn deliver(name: &str, envelope: &Envelope) -> io::Result<Option<Reply>> {
	let stream = Stream::connect(name.to_ns_name::<GenericNamespaced>()?)?;
	let mut reader = BufReader::new(stream);
	let mut line = serde_json::to_vec(envelope)?;
	line.push(b'\n');
	reader.get_mut().write_all(&line)?;
	reader.get_mut().flush()?;
	if !envelope.wait {
		return Ok(None);
	}
	let mut answer = String::new();
	reader.read_line(&mut answer)?;
	Ok(serde_json::from_str(answer.trim()).ok())
}

pub fn listen(name: &str, handler: impl Fn(Envelope, Option<Responder>) + Send + Sync + Clone + 'static) -> io::Result<thread::JoinHandle<()>> {
	let listener = ListenerOptions::new().name(name.to_ns_name::<GenericNamespaced>()?).create_sync()?;
	thread::Builder::new().name("halo-pipe".to_owned()).spawn(move || {
		for stream in listener.incoming().flatten() {
			let handler = handler.clone();
			let _ = thread::Builder::new().name("halo-client".to_owned()).spawn(move || {
				let mut reader = BufReader::new(stream);
				let mut line = String::new();
				if reader.read_line(&mut line).is_err() {
					return;
				}
				let Ok(envelope) = serde_json::from_str::<Envelope>(line.trim()) else {
					return;
				};
				let responder = if envelope.wait { Some(Responder { reader }) } else { None };
				handler(envelope, responder);
			});
		}
	})
}

pub fn spool_append(directory: &Path, envelope: &Envelope) -> io::Result<()> {
	fs::create_dir_all(directory)?;
	let path = directory.join("spool.jsonl");
	if fs::metadata(&path).map(|metadata| metadata.len()).unwrap_or(0) > SPOOL_LIMIT_BYTES {
		let _ = fs::rename(&path, directory.join("spool.1.jsonl"));
	}
	let mut line = serde_json::to_vec(envelope)?;
	line.push(b'\n');
	OpenOptions::new().create(true).append(true).open(&path)?.write_all(&line)
}

pub fn spool_drain(directory: &Path) -> Vec<Envelope> {
	let mut envelopes = Vec::new();
	for name in ["spool.1.jsonl", "spool.jsonl"] {
		let path = directory.join(name);
		let Ok(text) = fs::read_to_string(&path) else {
			continue;
		};
		let _ = fs::remove_file(&path);
		envelopes.extend(text.lines().filter_map(|line| serde_json::from_str::<Envelope>(line).ok()));
	}
	envelopes.sort_by_key(|envelope| envelope.at);
	envelopes
}

#[cfg(test)]
mod tests {
	use super::{deliver, listen, new_token, spool_append, spool_drain, Envelope, EnvelopeKind, Reply, PROTOCOL_VERSION};
	use serde_json::json;
	use std::sync::mpsc;
	use std::time::Duration;

	fn envelope(at: i64, wait: bool) -> Envelope {
		Envelope {
			v: PROTOCOL_VERSION,
			kind: EnvelopeKind::Hook,
			at,
			config_dir: "C:\\cfg".to_owned(),
			claude_pid: Some(42),
			wait,
			payload: json!({ "hook_event_name": "Stop", "session_id": "s" }),
		}
	}

	#[test]
	fn spool_keeps_order_and_empties() {
		let directory = tempfile::tempdir().unwrap();
		spool_append(directory.path(), &envelope(2, false)).unwrap();
		spool_append(directory.path(), &envelope(1, false)).unwrap();
		let drained = spool_drain(directory.path());
		assert_eq!(drained.iter().map(|envelope| envelope.at).collect::<Vec<_>>(), [1, 2]);
		assert!(spool_drain(directory.path()).is_empty());
	}

	#[test]
	fn tokens_are_unique() {
		assert_ne!(new_token(), new_token());
		assert_eq!(new_token().len(), 32);
	}

	#[test]
	fn pipe_round_trip_with_reply() {
		let name = format!("claude-halo-test-{}", std::process::id());
		let (sender, receiver) = mpsc::channel();
		let sender = std::sync::Arc::new(std::sync::Mutex::new(sender));
		listen(&name, move |envelope, responder| {
			if let Some(responder) = responder {
				responder.reply(&Reply { token: "t".to_owned(), output: Some(json!({ "ok": envelope.at })) }).unwrap();
			}
			sender.lock().unwrap().send(envelope.at).unwrap();
		})
		.unwrap();
		assert_eq!(deliver(&name, &envelope(7, false)).unwrap(), None);
		let reply = deliver(&name, &envelope(9, true)).unwrap().unwrap();
		assert_eq!(reply.output, Some(json!({ "ok": 9 })));
		let mut seen = vec![receiver.recv_timeout(Duration::from_secs(5)).unwrap(), receiver.recv_timeout(Duration::from_secs(5)).unwrap()];
		seen.sort();
		assert_eq!(seen, [7, 9]);
	}

	#[test]
	fn deliver_fails_fast_without_server() {
		assert!(deliver("claude-halo-nobody-listens", &envelope(1, false)).is_err());
	}
}