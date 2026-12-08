use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use serde_json::Value;

use crate::model::{is_user_prompt, prompt_label};
use crate::transcript::TranscriptCursor;

pub const HISTORY_DAYS: i64 = 90;
const HEAD_LINES: usize = 40;
const TAIL_BYTES: u64 = 65_536;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
	pub session_id: String,
	pub title: String,
	pub cwd: Option<String>,
	pub modified: i64,
}

#[derive(Debug, Default)]
pub struct History {
	known: HashMap<PathBuf, (i64, HistoryEntry)>,
}

impl History {
	pub fn new() -> History {
		History::default()
	}

	pub fn refresh(&mut self, config_dir: &Path, now: i64) -> Vec<HistoryEntry> {
		let oldest = now - HISTORY_DAYS * 86_400_000;
		let mut seen = Vec::new();
		for project in fs::read_dir(config_dir.join("projects")).into_iter().flatten().flatten() {
			for item in fs::read_dir(project.path()).into_iter().flatten().flatten() {
				let path = item.path();
				if path.extension().and_then(|extension| extension.to_str()) != Some("jsonl") {
					continue;
				}
				let Some(modified) = item.metadata().ok().and_then(|metadata| metadata.modified().ok()).and_then(|time| time.duration_since(UNIX_EPOCH).ok()).map(|duration| duration.as_millis() as i64) else {
					continue;
				};
				if modified < oldest {
					continue;
				}
				seen.push(path.clone());
				if self.known.get(&path).is_some_and(|(stamp, _)| *stamp == modified) {
					continue;
				}
				if let Some(entry) = read_entry(&path, modified) {
					self.known.insert(path, (modified, entry));
				}
			}
		}
		self.known.retain(|path, _| seen.contains(path));
		let mut entries: Vec<HistoryEntry> = self.known.values().map(|(_, entry)| entry.clone()).collect();
		entries.sort_by_key(|entry| std::cmp::Reverse(entry.modified));
		entries
	}
}

fn read_entry(path: &Path, modified: i64) -> Option<HistoryEntry> {
	let session_id = path.file_stem()?.to_str()?.to_owned();
	let mut cwd = None;
	let mut first_prompt = None;
	let reader = BufReader::new(File::open(path).ok()?);
	for line in reader.lines().take(HEAD_LINES).map_while(Result::ok) {
		let Ok(record) = serde_json::from_str::<Value>(&line) else {
			continue;
		};
		if record.get("entrypoint").and_then(Value::as_str).is_some_and(|entrypoint| entrypoint.starts_with("sdk")) {
			return None;
		}
		if cwd.is_none() {
			cwd = record.get("cwd").and_then(Value::as_str).map(str::to_owned);
		}
		if first_prompt.is_none() && record.get("type").and_then(Value::as_str) == Some("user") && record.get("isMeta").and_then(Value::as_bool) != Some(true) {
			first_prompt = record.pointer("/message/content").and_then(Value::as_str).filter(|text| is_user_prompt(text)).map(prompt_label);
		}
	}
	let mut cursor = TranscriptCursor::from_tail(path, TAIL_BYTES);
	let records = cursor.read_new().unwrap_or_default();
	let mut custom = None;
	let mut generated = None;
	let mut last_prompt = None;
	for record in &records {
		match record.get("type").and_then(Value::as_str) {
			Some("custom-title") => custom = record.get("customTitle").and_then(Value::as_str).map(str::to_owned),
			Some("ai-title") => generated = record.get("aiTitle").and_then(Value::as_str).map(str::to_owned),
			Some("last-prompt") => last_prompt = record.get("lastPrompt").and_then(Value::as_str).filter(|text| is_user_prompt(text)).map(prompt_label),
			_ => {}
		}
		if cwd.is_none() {
			cwd = record.get("cwd").and_then(Value::as_str).map(str::to_owned);
		}
	}
	let title = custom.or(generated).or(last_prompt).or(first_prompt)?;
	Some(HistoryEntry { session_id, title, cwd, modified })
}

#[cfg(test)]
mod tests {
	use std::fs;

	use super::History;

	#[test]
	fn the_index_lists_recent_titled_sessions_and_follows_changes() {
		let directory = tempfile::tempdir().unwrap();
		let project = directory.path().join("projects").join("C--repo");
		fs::create_dir_all(&project).unwrap();
		let now = crate::time::now_ms();
		fs::write(project.join("a.jsonl"), "{\"type\":\"user\",\"cwd\":\"C:/repo\",\"message\":{\"content\":\"Fix the login form\"}}\n{\"type\":\"ai-title\",\"aiTitle\":\"Login form fix\"}\n").unwrap();
		fs::write(project.join("b.jsonl"), "{\"type\":\"user\",\"cwd\":\"C:/repo\",\"message\":{\"content\":\"<command-name>/clear</command-name>\"}}\n").unwrap();
		fs::write(project.join("c.jsonl"), "{\"type\":\"user\",\"entrypoint\":\"sdk-cli\",\"cwd\":\"C:/repo\",\"message\":{\"content\":\"Correct this transcription\"}}\n").unwrap();
		let mut history = History::new();
		let entries = history.refresh(directory.path(), now);
		assert_eq!(entries.len(), 1);
		assert_eq!(entries[0].title, "Login form fix");
		assert_eq!(entries[0].cwd.as_deref(), Some("C:/repo"));
		fs::write(project.join("a.jsonl"), "{\"type\":\"user\",\"cwd\":\"C:/repo\",\"message\":{\"content\":\"Fix the login form\"}}\n{\"type\":\"custom-title\",\"customTitle\":\"Mine\"}\n").unwrap();
		let later = now + 120_000;
		filetime_touch(&project.join("a.jsonl"), later);
		assert_eq!(history.refresh(directory.path(), later)[0].title, "Mine");
		assert!(history.refresh(directory.path(), now + 100 * 86_400_000).is_empty());
	}

	fn filetime_touch(path: &std::path::Path, at: i64) {
		let file = fs::File::options().write(true).open(path).unwrap();
		file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_millis(at as u64)).unwrap();
	}
}