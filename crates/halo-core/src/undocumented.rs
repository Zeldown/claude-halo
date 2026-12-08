use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prompt {
	Empty,
	Draft,
	Unknown,
}

fn is_rule(line: &str) -> bool {
	let trimmed = line.trim();
	trimmed.chars().count() >= 10 && trimmed.chars().all(|character| character == '\u{2500}')
}

fn is_placeholder(text: &str) -> bool {
	text.starts_with("Try \"") && text.ends_with('"') && text.matches('"').count() == 2
}

pub fn prompt(screen: &str) -> Prompt {
	let lines: Vec<&str> = screen.lines().collect();
	let Some(index) = lines.iter().rposition(|line| line.trim_start().starts_with('\u{276F}')) else {
		return Prompt::Unknown;
	};
	let above = index.checked_sub(1).map(|above| lines[above]).unwrap_or_default();
	let below = lines.get(index + 1).copied().unwrap_or_default();
	if !is_rule(above) || !is_rule(below) {
		return Prompt::Unknown;
	}
	let text = lines[index].trim_start().trim_start_matches('\u{276F}').trim();
	if text.is_empty() || is_placeholder(text) {
		Prompt::Empty
	} else {
		Prompt::Draft
	}
}

pub fn remote_panel_choice(screen: &str) -> Option<String> {
	if !screen.contains("Disconnect this session") {
		return None;
	}
	screen.lines().rev().map(str::trim).find(|line| line.starts_with('\u{276F}')).map(|line| line.trim_start_matches('\u{276F}').trim().to_owned())
}

pub fn registry_bridge(entry: &Value) -> Option<bool> {
	let object = entry.as_object()?;
	if !object.contains_key("sessionId") || !object.contains_key("status") {
		return None;
	}
	Some(object.get("bridgeSessionId").and_then(Value::as_str).is_some_and(|value| !value.is_empty()))
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::{prompt, registry_bridge, remote_panel_choice, Prompt};

	#[test]
	fn the_remote_control_panel_is_read_with_its_selected_choice() {
		let panel = "  Remote Control\n    Disconnect this session\n    Show QR code\n  ❯ Continue\n  ↑/↓ to navigate";
		assert_eq!(remote_panel_choice(panel).as_deref(), Some("Continue"));
		let moved = "  Remote Control\n  ❯ Disconnect this session\n    Show QR code\n    Continue";
		assert_eq!(remote_panel_choice(moved).as_deref(), Some("Disconnect this session"));
		assert_eq!(remote_panel_choice("❯ hello"), None);
	}

	const RULE: &str = "────────────────────────────────────────";

	fn screen(line: &str) -> String {
		format!("● Done.\n{RULE}\n{line}\n{RULE}\n  ⏸ manual mode on")
	}

	#[test]
	fn the_prompt_is_empty_only_when_read_without_ambiguity() {
		assert_eq!(prompt(&screen("❯ ")), Prompt::Empty);
		assert_eq!(prompt(&screen("❯ Try \"create a util logging.py that…\"")), Prompt::Empty);
		assert_eq!(prompt(&screen("❯ hello draft")), Prompt::Draft);
		assert_eq!(prompt(&screen("❯ Try \"this\" and that")), Prompt::Draft);
		assert_eq!(prompt("❯ \nno rules around"), Prompt::Unknown);
		assert_eq!(prompt("nothing that looks like a prompt"), Prompt::Unknown);
	}

	#[test]
	fn the_registry_bridge_is_read_only_from_a_recognised_entry() {
		assert_eq!(registry_bridge(&json!({ "sessionId": "s", "status": "idle", "bridgeSessionId": "session_01" })), Some(true));
		assert_eq!(registry_bridge(&json!({ "sessionId": "s", "status": "idle" })), Some(false));
		assert_eq!(registry_bridge(&json!({ "pid": 1 })), None);
	}
}