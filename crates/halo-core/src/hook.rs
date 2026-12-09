use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HookInput {
	pub hook_event_name: String,
	pub session_id: String,
	pub transcript_path: Option<String>,
	pub cwd: Option<String>,
	pub permission_mode: Option<String>,
	#[serde(default, rename = "halo_remote")]
	pub remote: Option<bool>,
	pub agent_id: Option<String>,
	pub agent_type: Option<String>,
	pub agent_transcript_path: Option<String>,
	pub tool_name: Option<String>,
	pub tool_input: Option<Value>,
	pub tool_use_id: Option<String>,
	pub tool_response: Option<Value>,
	pub permission_suggestions: Option<Value>,
	pub error: Option<Value>,
	pub error_details: Option<Value>,
	pub is_interrupt: Option<bool>,
	pub reason: Option<String>,
	pub notification_type: Option<String>,
	pub message: Option<String>,
	pub title: Option<String>,
	pub source: Option<String>,
	pub prompt: Option<String>,
	pub session_title: Option<String>,
	pub last_assistant_message: Option<String>,
	pub stop_hook_active: Option<bool>,
	pub trigger: Option<String>,
	pub background_tasks: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunningAgent {
	pub id: String,
	pub kind: Option<String>,
	pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookEvent {
	SessionStart,
	SessionEnd,
	UserPromptSubmit,
	PreToolUse,
	PostToolUse,
	PostToolUseFailure,
	PermissionRequest,
	PermissionDenied,
	Notification,
	Stop,
	StopFailure,
	SubagentStart,
	SubagentStop,
	PreCompact,
	Unknown,
}

impl HookEvent {
	pub const INSTALLED: [HookEvent; 14] = [
		HookEvent::SessionStart,
		HookEvent::SessionEnd,
		HookEvent::UserPromptSubmit,
		HookEvent::PreToolUse,
		HookEvent::PostToolUse,
		HookEvent::PostToolUseFailure,
		HookEvent::PermissionRequest,
		HookEvent::PermissionDenied,
		HookEvent::Notification,
		HookEvent::Stop,
		HookEvent::StopFailure,
		HookEvent::SubagentStart,
		HookEvent::SubagentStop,
		HookEvent::PreCompact,
	];

	pub fn parse(name: &str) -> HookEvent {
		match name {
			"SessionStart" => HookEvent::SessionStart,
			"SessionEnd" => HookEvent::SessionEnd,
			"UserPromptSubmit" => HookEvent::UserPromptSubmit,
			"PreToolUse" => HookEvent::PreToolUse,
			"PostToolUse" => HookEvent::PostToolUse,
			"PostToolUseFailure" => HookEvent::PostToolUseFailure,
			"PermissionRequest" => HookEvent::PermissionRequest,
			"PermissionDenied" => HookEvent::PermissionDenied,
			"Notification" => HookEvent::Notification,
			"Stop" => HookEvent::Stop,
			"StopFailure" => HookEvent::StopFailure,
			"SubagentStart" => HookEvent::SubagentStart,
			"SubagentStop" => HookEvent::SubagentStop,
			"PreCompact" => HookEvent::PreCompact,
			_ => HookEvent::Unknown,
		}
	}

	pub fn name(self) -> &'static str {
		match self {
			HookEvent::SessionStart => "SessionStart",
			HookEvent::SessionEnd => "SessionEnd",
			HookEvent::UserPromptSubmit => "UserPromptSubmit",
			HookEvent::PreToolUse => "PreToolUse",
			HookEvent::PostToolUse => "PostToolUse",
			HookEvent::PostToolUseFailure => "PostToolUseFailure",
			HookEvent::PermissionRequest => "PermissionRequest",
			HookEvent::PermissionDenied => "PermissionDenied",
			HookEvent::Notification => "Notification",
			HookEvent::Stop => "Stop",
			HookEvent::StopFailure => "StopFailure",
			HookEvent::SubagentStart => "SubagentStart",
			HookEvent::SubagentStop => "SubagentStop",
			HookEvent::PreCompact => "PreCompact",
			HookEvent::Unknown => "Unknown",
		}
	}

	pub fn waits_for_decision(self, tool_name: Option<&str>) -> bool {
		match self {
			HookEvent::PermissionRequest => true,
			HookEvent::PreToolUse => matches!(tool_name, Some("AskUserQuestion")),
			_ => false,
		}
	}
}

impl HookInput {
	pub fn from_value(value: &Value) -> Option<HookInput> {
		serde_json::from_value(value.clone()).ok()
	}

	pub fn event(&self) -> HookEvent {
		HookEvent::parse(&self.hook_event_name)
	}

	pub fn running_agents(&self) -> Option<Vec<RunningAgent>> {
		let tasks = self.background_tasks.as_ref()?.as_array()?;
		let text = |task: &Value, key: &str| task.get(key).and_then(Value::as_str).filter(|value| !value.is_empty()).map(str::to_owned);
		Some(
			tasks
				.iter()
				.filter(|task| text(task, "type").as_deref() == Some("subagent") && text(task, "status").as_deref() == Some("running"))
				.filter_map(|task| Some(RunningAgent { id: text(task, "id")?, kind: text(task, "agent_type"), description: text(task, "description") }))
				.collect(),
		)
	}

	pub fn error_kind(&self) -> Option<String> {
		match &self.error {
			Some(Value::String(text)) => Some(text.clone()),
			Some(Value::Object(map)) => map.get("type").and_then(Value::as_str).map(str::to_owned),
			_ => None,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::{HookEvent, HookInput};
	use serde_json::json;

	#[test]
	fn tolerates_unknown_and_missing_fields() {
		let input = HookInput::from_value(&json!({
			"hook_event_name": "PreToolUse",
			"session_id": "s1",
			"tool_name": "Bash",
			"tool_input": { "command": "ls" },
			"effort": { "level": "high" },
			"brand_new_field": [1, 2, 3]
		}))
		.unwrap();
		assert_eq!(input.event(), HookEvent::PreToolUse);
		assert_eq!(input.tool_name.as_deref(), Some("Bash"));
		assert_eq!(input.cwd, None);
	}

	#[test]
	fn reads_error_as_string_or_object() {
		let text = HookInput::from_value(&json!({ "hook_event_name": "StopFailure", "session_id": "s", "error": "rate_limit" })).unwrap();
		let object = HookInput::from_value(&json!({ "hook_event_name": "StopFailure", "session_id": "s", "error": { "type": "billing_error" } })).unwrap();
		assert_eq!(text.error_kind().as_deref(), Some("rate_limit"));
		assert_eq!(object.error_kind().as_deref(), Some("billing_error"));
	}

	#[test]
	fn only_permission_and_questions_wait() {
		assert!(HookEvent::PermissionRequest.waits_for_decision(None));
		assert!(HookEvent::PreToolUse.waits_for_decision(Some("AskUserQuestion")));
		assert!(!HookEvent::PreToolUse.waits_for_decision(Some("Bash")));
		assert!(!HookEvent::Stop.waits_for_decision(None));
	}
}