use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::model::{Blocking, BlockingKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Decision {
	Allow,
	Always,
	Deny,
	Answer,
	Terminal,
}

pub fn hook_output(blocking: &Blocking, decision: Decision, answers: Option<&Map<String, Value>>, deny_message: &str) -> Option<Value> {
	match (blocking.kind, decision) {
		(_, Decision::Terminal) => None,
		(BlockingKind::Permission, Decision::Allow) => Some(permission(json!({ "behavior": "allow" }))),
		(BlockingKind::Permission, Decision::Always) => {
			let suggestions = blocking.suggestions.clone().filter(|value| value.as_array().is_some_and(|list| !list.is_empty()));
			let mut verdict = json!({ "behavior": "allow" });
			if let Some(suggestions) = suggestions {
				verdict["updatedPermissions"] = suggestions;
			}
			Some(permission(verdict))
		}
		(BlockingKind::Permission, Decision::Deny) => Some(permission(json!({ "behavior": "deny", "message": deny_message }))),
		(BlockingKind::Question, Decision::Answer) => {
			let answers = answers.filter(|answers| !answers.is_empty())?;
			let mut input = blocking.tool_input.clone().filter(Value::is_object)?;
			let questions = input.get("questions").and_then(Value::as_array)?;
			let known: Vec<&str> = questions.iter().filter_map(|question| question.get("question").and_then(Value::as_str)).collect();
			if !answers.keys().all(|key| known.contains(&key.as_str())) {
				return None;
			}
			input["answers"] = Value::Object(answers.clone());
			Some(json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "allow", "updatedInput": input } }))
		}
		_ => None,
	}
}

fn permission(verdict: Value) -> Value {
	json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": verdict } })
}

#[cfg(test)]
mod tests {
	use super::{hook_output, Decision};
	use crate::model::{Blocking, BlockingKind};
	use serde_json::{json, Map, Value};

	fn blocking(kind: BlockingKind, tool_input: Option<Value>, suggestions: Option<Value>) -> Blocking {
		Blocking {
			id: 1,
			kind,
			agent_id: None,
			tool_use_id: None,
			tool_name: Some("Bash".to_owned()),
			detail: None,
			message: None,
			tool_input,
			suggestions,
			at: 0,
			answerable: true,
		}
	}

	#[test]
	fn allow_and_deny_follow_the_documented_shape() {
		let permission = blocking(BlockingKind::Permission, None, None);
		assert_eq!(
			hook_output(&permission, Decision::Allow, None, "refused"),
			Some(json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": { "behavior": "allow" } } }))
		);
		assert_eq!(hook_output(&permission, Decision::Deny, None, "refused").unwrap()["hookSpecificOutput"]["decision"]["message"], "refused");
	}

	#[test]
	fn always_reuses_claude_suggestions() {
		let suggestions = json!([{ "type": "setMode", "mode": "acceptEdits", "destination": "session" }]);
		let permission = blocking(BlockingKind::Permission, None, Some(suggestions.clone()));
		let output = hook_output(&permission, Decision::Always, None, "refused").unwrap();
		assert_eq!(output["hookSpecificOutput"]["decision"]["updatedPermissions"], suggestions);
		let bare = blocking(BlockingKind::Permission, None, Some(json!([])));
		assert!(hook_output(&bare, Decision::Always, None, "refused").unwrap()["hookSpecificOutput"]["decision"].get("updatedPermissions").is_none());
	}

	#[test]
	fn answers_fill_the_ask_user_question_input() {
		let input = json!({ "questions": [{ "question": "Quelle position ?", "header": "Position", "multiSelect": false, "options": [{ "label": "En haut", "description": "" }] }] });
		let question = blocking(BlockingKind::Question, Some(input), None);
		let mut answers = Map::new();
		answers.insert("Quelle position ?".to_owned(), Value::String("En haut".to_owned()));
		let output = hook_output(&question, Decision::Answer, Some(&answers), "refused").unwrap();
		assert_eq!(output["hookSpecificOutput"]["permissionDecision"], "allow");
		assert_eq!(output["hookSpecificOutput"]["updatedInput"]["answers"]["Quelle position ?"], "En haut");
		assert_eq!(output["hookSpecificOutput"]["updatedInput"]["questions"][0]["header"], "Position");
	}

	#[test]
	fn invalid_answers_fall_back_to_the_terminal() {
		let input = json!({ "questions": [{ "question": "Q ?", "options": [] }] });
		let question = blocking(BlockingKind::Question, Some(input), None);
		let mut wrong = Map::new();
		wrong.insert("Autre ?".to_owned(), Value::String("x".to_owned()));
		assert_eq!(hook_output(&question, Decision::Answer, Some(&wrong), "refused"), None);
		assert_eq!(hook_output(&question, Decision::Answer, Some(&Map::new()), "refused"), None);
		assert_eq!(hook_output(&question, Decision::Terminal, None, "refused"), None);
		assert_eq!(hook_output(&blocking(BlockingKind::Plan, None, None), Decision::Allow, None, "refused"), None);
	}
}