use std::fs;
use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryEntry {
	pub pid: u32,
	pub session_id: String,
	pub cwd: Option<String>,
	pub started_at: Option<i64>,
	pub proc_start: Option<String>,
	pub kind: Option<String>,
	pub entrypoint: Option<String>,
	pub name: Option<String>,
	pub name_source: Option<String>,
	pub status: Option<String>,
	pub status_updated_at: Option<i64>,
	pub updated_at: Option<i64>,
}

#[derive(Debug, Default)]
pub struct RegistryScan {
	pub available: bool,
	pub entries: Vec<RegistryEntry>,
	pub unreadable: usize,
}

impl RegistryEntry {
	pub fn parse(text: &str) -> Option<RegistryEntry> {
		let entry: RegistryEntry = serde_json::from_str(text).ok()?;
		if entry.session_id.is_empty() || entry.pid == 0 {
			return None;
		}
		Some(entry)
	}

	pub fn process_start_filetime(&self) -> Option<u64> {
		self.proc_start.as_deref()?.parse().ok()
	}
}

pub fn scan(config_dir: &Path) -> RegistryScan {
	let mut scan = RegistryScan::default();
	let Ok(directory) = fs::read_dir(config_dir.join("sessions")) else {
		return scan;
	};
	scan.available = true;
	for item in directory.flatten() {
		let path = item.path();
		if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
			continue;
		}
		match fs::read_to_string(&path).ok().as_deref().and_then(RegistryEntry::parse) {
			Some(entry) => scan.entries.push(entry),
			None => scan.unreadable += 1,
		}
	}
	scan.entries.sort_by_key(|entry| entry.started_at.unwrap_or(0));
	scan
}

#[cfg(test)]
mod tests {
	use super::{scan, RegistryEntry};
	use std::fs;

	const SAMPLE: &str = r#"{"pid":4242,"sessionId":"a1b2c3d4","cwd":"C:\\Users\\dev\\git\\demo","startedAt":1796400000000,"procStart":"134000000000000000","version":"2.1.333","kind":"interactive","entrypoint":"cli","name":"Demo","status":"busy","updatedAt":1796600000000,"statusUpdatedAt":1796600000000,"futureField":true}"#;

	#[test]
	fn parses_the_observed_format() {
		let entry = RegistryEntry::parse(SAMPLE).unwrap();
		assert_eq!(entry.pid, 4242);
		assert_eq!(entry.session_id, "a1b2c3d4");
		assert_eq!(entry.status.as_deref(), Some("busy"));
		assert_eq!(entry.process_start_filetime(), Some(134000000000000000));
	}

	#[test]
	fn scan_skips_keys_and_broken_files() {
		let directory = tempfile::tempdir().unwrap();
		let sessions = directory.path().join("sessions");
		fs::create_dir_all(&sessions).unwrap();
		fs::write(sessions.join("4242.json"), SAMPLE).unwrap();
		fs::write(sessions.join("4242.abc.key"), "{}").unwrap();
		fs::write(sessions.join("999.json"), "{\"pid\":").unwrap();
		let result = scan(directory.path());
		assert_eq!(result.entries.len(), 1);
		assert_eq!(result.unreadable, 1);
		assert!(result.available);
	}

	#[test]
	fn scan_of_missing_directory_is_empty() {
		let directory = tempfile::tempdir().unwrap();
		let result = scan(&directory.path().join("absent"));
		assert!(result.entries.is_empty());
		assert!(!result.available);
	}
}