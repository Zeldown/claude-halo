use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use serde::Serialize;
use similar::{ChangeTag, TextDiff};

use crate::hook::HookEvent;

pub const EXE_NAME: &str = "claude-halo";

#[derive(Debug, Clone, PartialEq)]
pub struct Change {
	pub path: PathBuf,
	pub before: String,
	pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
	pub kind: &'static str,
	pub number: Option<usize>,
	pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallError {
	Unreadable(String),
	NotAnObject,
}

impl Change {
	pub fn is_empty(&self) -> bool {
		self.before == self.after
	}

	pub fn diff(&self, before: &str, after: &str) -> String {
		let label = self.path.display().to_string();
		TextDiff::from_lines(&self.before.replace("\r\n", "\n"), &self.after.replace("\r\n", "\n"))
			.unified_diff()
			.context_radius(3)
			.header(&format!("{label} ({before})"), &format!("{label} ({after})"))
			.to_string()
	}

	pub fn counts(&self) -> (usize, usize) {
		let before = self.before.replace("\r\n", "\n");
		let after = self.after.replace("\r\n", "\n");
		let diff = TextDiff::from_lines(&before, &after);
		diff.iter_all_changes().fold((0, 0), |(added, removed), change| match change.tag() {
			ChangeTag::Insert => (added + 1, removed),
			ChangeTag::Delete => (added, removed + 1),
			ChangeTag::Equal => (added, removed),
		})
	}

	pub fn lines(&self, context: usize) -> Vec<DiffLine> {
		let before = self.before.replace("\r\n", "\n");
		let after = self.after.replace("\r\n", "\n");
		let diff = TextDiff::from_lines(&before, &after);
		let mut lines = Vec::new();
		for (index, group) in diff.grouped_ops(context).iter().enumerate() {
			if index > 0 {
				lines.push(DiffLine { kind: "gap", number: None, text: String::new() });
			}
			for operation in group {
				for change in diff.iter_changes(operation) {
					let kind = match change.tag() {
						ChangeTag::Insert => "add",
						ChangeTag::Delete => "del",
						ChangeTag::Equal => "ctx",
					};
					let number = change.new_index().or(change.old_index()).map(|index| index + 1);
					lines.push(DiffLine { kind, number, text: change.value().trim_end_matches('\n').to_owned() });
				}
			}
		}
		lines
	}

	pub fn apply(&self, stamp: &str) -> io::Result<Option<PathBuf>> {
		if self.is_empty() {
			return Ok(None);
		}
		let mut backup = None;
		if self.path.exists() {
			let file_name = self.path.file_name().and_then(|name| name.to_str()).unwrap_or("settings.json");
			let target = self.path.with_file_name(format!("{file_name}.bkp-{stamp}"));
			fs::copy(&self.path, &target)?;
			backup = Some(target);
		}
		let temporary = self.path.with_extension("json.claude-halo.tmp");
		fs::write(&temporary, &self.after)?;
		fs::rename(&temporary, &self.path)?;
		Ok(backup)
	}
}

pub fn exe_reference(exe: &Path) -> String {
	format!("\"{}\"", exe.display().to_string().replace('\\', "/"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launcher {
	reference: String,
	suffix: String,
}

impl Launcher {
	pub fn windows(exe: &Path) -> Launcher {
		Launcher { reference: exe_reference(exe), suffix: String::new() }
	}

	pub fn wsl(exe: &Path, distro: &str, config: &str) -> Launcher {
		Launcher { reference: format!("\"{}\"", wsl_path(exe)), suffix: format!(" --wsl {distro} --config {config}") }
	}

	fn command(&self, verb: &str) -> String {
		format!("{} {verb}{}", self.reference, self.suffix)
	}
}

pub fn wsl_path(exe: &Path) -> String {
	let text = exe.display().to_string().replace('\\', "/");
	match text.split_once(":/") {
		Some((drive, rest)) if drive.len() == 1 => format!("/mnt/{}/{rest}", drive.to_ascii_lowercase()),
		_ => text,
	}
}

pub fn wsl_config_dir(distro: &str, config: &str) -> String {
	format!(r"\\wsl.localhost\{distro}{}", config.replace('/', r"\"))
}

pub fn wsl_distro(config_dir: &str) -> Option<&str> {
	let rest = config_dir.strip_prefix(r"\\wsl.localhost\").or_else(|| config_dir.strip_prefix(r"\\wsl$\"))?;
	rest.split('\\').next().filter(|distro| !distro.is_empty())
}

pub fn is_ours(command: &str) -> bool {
	command.contains(&format!("{EXE_NAME}.exe\" hook")) || command.contains(&format!("{EXE_NAME}\" hook"))
}

fn is_tap(command: &str) -> bool {
	let trimmed = command.trim_start();
	trimmed.starts_with('"') && trimmed.split('"').nth(1).is_some_and(|path| path.ends_with(&format!("{EXE_NAME}.exe")) || path.ends_with(EXE_NAME)) && {
		let after = trimmed.splitn(3, '"').nth(2).unwrap_or("");
		after.trim_start().starts_with("tap")
	}
}

fn hook_entries(launcher: &Launcher, answers: bool) -> Vec<(HookEvent, Option<&'static str>, Value)> {
	let quiet = json!({ "type": "command", "command": launcher.command("hook"), "timeout": 5, "async": true });
	let waiting = json!({ "type": "command", "command": launcher.command("hook --wait"), "timeout": 86_400 });
	let mut entries = Vec::new();
	for event in HookEvent::INSTALLED {
		match event {
			HookEvent::PermissionRequest if answers => entries.push((event, None, waiting.clone())),
			HookEvent::PreToolUse if answers => {
				entries.push((event, None, quiet.clone()));
				entries.push((event, Some("AskUserQuestion"), waiting.clone()));
			}
			_ => entries.push((event, None, quiet.clone())),
		}
	}
	entries
}

fn parse(text: &str) -> Result<Map<String, Value>, InstallError> {
	if text.trim().is_empty() {
		return Ok(Map::new());
	}
	match serde_json::from_str::<Value>(text) {
		Ok(Value::Object(map)) => Ok(map),
		Ok(_) => Err(InstallError::NotAnObject),
		Err(error) => Err(InstallError::Unreadable(error.to_string())),
	}
}

fn render(map: &Map<String, Value>, original: &str) -> String {
	let mut text = serde_json::to_string_pretty(&Value::Object(map.clone())).unwrap_or_default();
	if original.contains("\r\n") || original.is_empty() && cfg!(windows) {
		text = text.replace('\n', "\r\n");
	}
	if original.ends_with('\n') || original.is_empty() {
		text.push_str(if text.contains("\r\n") { "\r\n" } else { "\n" });
	}
	text
}

fn strip_hooks(map: &mut Map<String, Value>) {
	let Some(Value::Object(hooks)) = map.get_mut("hooks") else {
		return;
	};
	for groups in hooks.values_mut() {
		let Value::Array(list) = groups else {
			continue;
		};
		for group in list.iter_mut() {
			if let Some(Value::Array(commands)) = group.get_mut("hooks") {
				commands.retain(|command| !command.get("command").and_then(Value::as_str).is_some_and(is_ours));
			}
		}
		list.retain(|group| group.get("hooks").and_then(Value::as_array).is_none_or(|commands| !commands.is_empty()));
	}
	hooks.retain(|_, groups| groups.as_array().is_none_or(|list| !list.is_empty()));
	if hooks.is_empty() {
		map.remove("hooks");
	}
}

fn strip_statusline(map: &mut Map<String, Value>) {
	let Some(command) = map.get("statusLine").and_then(|line| line.get("command")).and_then(Value::as_str).map(str::to_owned) else {
		return;
	};
	if !is_tap(&command) {
		return;
	}
	match command.split_once('|') {
		Some((_, rest)) if !rest.trim().is_empty() => {
			if let Some(Value::Object(line)) = map.get_mut("statusLine") {
				line.insert("command".to_owned(), Value::String(rest.trim_start().to_owned()));
			}
		}
		_ => {
			map.remove("statusLine");
		}
	}
}

pub fn plan_install(path: &Path, text: &str, launcher: &Launcher, answers: bool) -> Result<Change, InstallError> {
	let mut map = parse(text)?;
	strip_hooks(&mut map);
	strip_statusline(&mut map);
	let hooks = map.entry("hooks").or_insert_with(|| Value::Object(Map::new()));
	if !hooks.is_object() {
		*hooks = Value::Object(Map::new());
	}
	let hooks = hooks.as_object_mut().expect("hooks is an object");
	for (event, matcher, command) in hook_entries(launcher, answers) {
		let groups = hooks.entry(event.name()).or_insert_with(|| Value::Array(Vec::new()));
		if !groups.is_array() {
			*groups = Value::Array(Vec::new());
		}
		let mut group = Map::new();
		if let Some(matcher) = matcher {
			group.insert("matcher".to_owned(), Value::String(matcher.to_owned()));
		}
		group.insert("hooks".to_owned(), Value::Array(vec![command]));
		groups.as_array_mut().expect("groups is an array").push(Value::Object(group));
	}
	let prefix = launcher.command("tap");
	match map.get_mut("statusLine") {
		Some(Value::Object(line)) if line.get("command").and_then(Value::as_str).is_some() => {
			let original = line.get("command").and_then(Value::as_str).unwrap_or("").to_owned();
			line.insert("command".to_owned(), Value::String(format!("{prefix} | {original}")));
		}
		_ => {
			map.insert("statusLine".to_owned(), json!({ "type": "command", "command": prefix }));
		}
	}
	Ok(Change { path: path.to_path_buf(), before: text.to_owned(), after: render(&map, text) })
}

pub fn plan_uninstall(path: &Path, text: &str) -> Result<Change, InstallError> {
	let mut map = parse(text)?;
	strip_hooks(&mut map);
	strip_statusline(&mut map);
	let after = if text.trim().is_empty() && map.is_empty() { text.to_owned() } else { render(&map, text) };
	Ok(Change { path: path.to_path_buf(), before: text.to_owned(), after })
}

pub fn hooks_disabled(text: &str) -> bool {
	parse(text).ok().and_then(|map| map.get("disableAllHooks").and_then(Value::as_bool)).unwrap_or(false)
}

pub fn is_installed(text: &str) -> bool {
	let Ok(map) = parse(text) else {
		return false;
	};
	let Some(Value::Object(hooks)) = map.get("hooks") else {
		return false;
	};
	HookEvent::INSTALLED.iter().all(|event| {
		hooks.get(event.name()).and_then(Value::as_array).is_some_and(|groups| {
			groups.iter().any(|group| {
				group.get("hooks").and_then(Value::as_array).is_some_and(|commands| {
					commands.iter().any(|command| command.get("command").and_then(Value::as_str).is_some_and(is_ours))
				})
			})
		})
	})
}

#[cfg(test)]
mod tests {
	use super::{hooks_disabled, Change, is_installed, plan_install, plan_uninstall, wsl_config_dir, wsl_distro, wsl_path, Launcher};
	use serde_json::Value;
	use std::path::Path;

	const EXE: &str = "C:\\Users\\dev\\AppData\\Local\\Programs\\Claude Halo\\claude-halo.exe";

	const EXISTING: &str = "{\r\n  \"hooks\": {\r\n    \"Stop\": [\r\n      {\r\n        \"hooks\": [\r\n          {\r\n            \"type\": \"command\",\r\n            \"command\": \"my-hook stop\",\r\n            \"async\": true\r\n          }\r\n        ]\r\n      }\r\n    ]\r\n  },\r\n  \"model\": \"opus\",\r\n  \"statusLine\": {\r\n    \"type\": \"command\",\r\n    \"command\": \"C:/Users/dev/bin/mystatus\"\r\n  }\r\n}\r\n";

	fn settings(text: &str) -> Value {
		serde_json::from_str(text).unwrap()
	}

	#[test]
	fn install_keeps_foreign_hooks_and_wraps_statusline() {
		let change = plan_install(Path::new("settings.json"), EXISTING, &Launcher::windows(Path::new(EXE)), true).unwrap();
		let after = settings(&change.after);
		assert_eq!(after["hooks"]["Stop"][0]["hooks"][0]["command"], "my-hook stop");
		assert!(after["hooks"]["Stop"][1]["hooks"][0]["command"].as_str().unwrap().ends_with("claude-halo.exe\" hook"));
		assert!(after["hooks"]["PermissionRequest"][0]["hooks"][0]["command"].as_str().unwrap().ends_with("hook --wait"));
		assert_eq!(after["hooks"]["PreToolUse"][1]["matcher"], "AskUserQuestion");
		assert_eq!(
			after["statusLine"]["command"],
			"\"C:/Users/dev/AppData/Local/Programs/Claude Halo/claude-halo.exe\" tap | C:/Users/dev/bin/mystatus"
		);
		assert_eq!(after["model"], "opus");
		assert!(change.after.contains("\r\n"));
		assert!(is_installed(&change.after));
		assert!(!is_installed(EXISTING));
	}

	#[test]
	fn follow_only_install_never_holds_a_decision() {
		let change = plan_install(Path::new("settings.json"), EXISTING, &Launcher::windows(Path::new(EXE)), false).unwrap();
		assert!(!change.after.contains("hook --wait"));
		let after = settings(&change.after);
		assert!(after["hooks"]["PermissionRequest"][0]["hooks"][0]["async"].as_bool().unwrap());
		assert_eq!(after["hooks"]["PreToolUse"].as_array().unwrap().len(), 1);
		assert!(is_installed(&change.after));
		assert_eq!(plan_uninstall(Path::new("s"), &change.after).unwrap().after, EXISTING);
	}

	#[test]
	fn wsl_installs_call_the_windows_exe_through_interop() {
		let launcher = Launcher::wsl(Path::new(EXE), "Ubuntu", "/home/dev/.claude");
		let linux = "{\n  \"statusLine\": {\n    \"type\": \"command\",\n    \"command\": \"~/bin/status.sh\"\n  }\n}\n";
		let change = plan_install(Path::new("settings.json"), linux, &launcher, false).unwrap();
		let after = settings(&change.after);
		assert_eq!(after["hooks"]["Stop"][0]["hooks"][0]["command"], "\"/mnt/c/Users/dev/AppData/Local/Programs/Claude Halo/claude-halo.exe\" hook --wsl Ubuntu --config /home/dev/.claude");
		assert_eq!(after["statusLine"]["command"], "\"/mnt/c/Users/dev/AppData/Local/Programs/Claude Halo/claude-halo.exe\" tap --wsl Ubuntu --config /home/dev/.claude | ~/bin/status.sh");
		assert!(!change.after.contains("\r\n"));
		assert_eq!(plan_uninstall(Path::new("s"), &change.after).unwrap().after, linux);
	}

	#[test]
	fn wsl_paths_map_between_windows_and_linux() {
		assert_eq!(wsl_path(Path::new(r"D:\Tools\claude-halo.exe")), "/mnt/d/Tools/claude-halo.exe");
		assert_eq!(wsl_config_dir("Ubuntu", "/home/dev/.claude"), r"\\wsl.localhost\Ubuntu\home\dev\.claude");
		assert_eq!(wsl_distro(r"\\wsl.localhost\Ubuntu\home\dev\.claude"), Some("Ubuntu"));
		assert_eq!(wsl_distro(r"C:\Users\dev\.claude"), None);
	}

	#[test]
	fn install_is_idempotent() {
		let first = plan_install(Path::new("s"), EXISTING, &Launcher::windows(Path::new(EXE)), true).unwrap();
		let second = plan_install(Path::new("s"), &first.after, &Launcher::windows(Path::new(EXE)), true).unwrap();
		assert!(second.is_empty());
	}

	#[test]
	fn reinstall_from_another_path_replaces_entries() {
		let first = plan_install(Path::new("s"), EXISTING, &Launcher::windows(Path::new(EXE)), true).unwrap();
		let moved = plan_install(Path::new("s"), &first.after, &Launcher::windows(Path::new("D:\\Tools\\claude-halo.exe")), true).unwrap();
		let after = settings(&moved.after);
		assert_eq!(after["hooks"]["Stop"].as_array().unwrap().len(), 2);
		assert_eq!(after["statusLine"]["command"], "\"D:/Tools/claude-halo.exe\" tap | C:/Users/dev/bin/mystatus");
	}

	#[test]
	fn uninstall_restores_the_original_exactly() {
		let installed = plan_install(Path::new("s"), EXISTING, &Launcher::windows(Path::new(EXE)), true).unwrap();
		let removed = plan_uninstall(Path::new("s"), &installed.after).unwrap();
		assert_eq!(removed.after, EXISTING);
	}

	#[test]
	fn install_on_empty_settings_and_uninstall() {
		let installed = plan_install(Path::new("s"), "", &Launcher::windows(Path::new(EXE)), true).unwrap();
		assert_eq!(settings(&installed.after)["statusLine"]["command"], "\"C:/Users/dev/AppData/Local/Programs/Claude Halo/claude-halo.exe\" tap");
		let removed = plan_uninstall(Path::new("s"), &installed.after).unwrap();
		assert_eq!(settings(&removed.after), settings("{}"));
	}

	#[test]
	fn refuses_broken_json() {
		assert!(plan_install(Path::new("s"), "{ broken", &Launcher::windows(Path::new(EXE)), true).is_err());
		assert!(plan_install(Path::new("s"), "[]", &Launcher::windows(Path::new(EXE)), true).is_err());
	}

	#[test]
	fn diff_shows_only_additions() {
		let change = plan_install(Path::new("settings.json"), EXISTING, &Launcher::windows(Path::new(EXE)), true).unwrap();
		let diff = change.diff("before", "after");
		assert!(diff.contains("+            \"command\": \"\\\"C:/Users/dev/AppData/Local/Programs/Claude Halo/claude-halo.exe\\\" hook\""));
		assert!(!diff.lines().any(|line| line.starts_with('-') && line.contains("my-hook stop")));
	}

	#[test]
	fn detects_disabled_hooks() {
		assert!(hooks_disabled("{\"disableAllHooks\": true}"));
		assert!(!hooks_disabled(EXISTING));
	}

	#[test]
	fn real_settings_round_trip_is_lossless() {
		let path = crate::wire::home_dir().join(".claude").join("settings.json");
		let Ok(text) = std::fs::read_to_string(&path) else {
			return;
		};
		let baseline = plan_uninstall(&path, &text).unwrap().after;
		let installed = plan_install(&path, &baseline, &Launcher::windows(Path::new(EXE)), true).unwrap();
		let removed = plan_uninstall(&path, &installed.after).unwrap();
		assert_eq!(removed.after, baseline);
	}
	#[test]
	fn a_planned_change_counts_and_numbers_its_lines() {
		let change = plan_install(Path::new("settings.json"), EXISTING, &Launcher::windows(Path::new(EXE)), true).unwrap();
		let (added, removed) = change.counts();
		assert!(added > 10);
		assert_eq!(removed, change.lines(2).iter().filter(|line| line.kind == "del").count());
		assert!(change.lines(2).iter().filter(|line| line.kind == "add").all(|line| line.number.is_some()));
		let same = Change { path: "settings.json".into(), before: "{}".into(), after: "{}".into() };
		assert_eq!(same.counts(), (0, 0));
		assert!(same.lines(2).is_empty());
	}
}