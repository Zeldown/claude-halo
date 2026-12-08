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
			let rule = Rule::parse(blocking.always.as_deref()?)?;
			Some(permission(json!({ "behavior": "allow", "updatedPermissions": [{ "type": "addRules", "rules": [rule.entry()], "behavior": "allow", "destination": "localSettings" }] })))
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
	pub tool: String,
	pub content: Option<String>,
}

impl Rule {
	pub fn parse(label: &str) -> Option<Rule> {
		match label.split_once('(') {
			Some((tool, rest)) => Some(Rule { tool: tool.to_owned(), content: Some(rest.strip_suffix(')')?.to_owned()) }),
			None => (!label.is_empty()).then(|| Rule { tool: label.to_owned(), content: None }),
		}
	}

	pub fn label(&self) -> String {
		match &self.content {
			Some(content) => format!("{}({content})", self.tool),
			None => self.tool.clone(),
		}
	}

	fn entry(&self) -> Value {
		match &self.content {
			Some(content) => json!({ "toolName": self.tool, "ruleContent": content }),
			None => json!({ "toolName": self.tool }),
		}
	}
}

const SUBCOMMANDS: [&str; 16] = ["git", "npm", "pnpm", "yarn", "npx", "cargo", "docker", "gh", "kubectl", "dotnet", "go", "pip", "uv", "make", "gradle", "mvn"];
const OPEN_ENDED: [&str; 22] = ["rm", "del", "rmdir", "sudo", "runas", "sh", "bash", "zsh", "cmd", "powershell", "pwsh", "python", "python3", "node", "deno", "bun", "eval", "exec", "env", "xargs", "curl", "wget"];

pub fn always_rule(tool_name: &str, input: Option<&Value>, cwd: Option<&str>) -> Option<Rule> {
	let text = |key: &str| input.and_then(|input| input.get(key)).and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty());
	match tool_name {
		"Bash" => {
			let command = text("command")?;
			if command.contains(['&', '|', ';', '\n', '`', '>', '<', '$', '(', ')']) {
				return None;
			}
			let words: Vec<&str> = command.split_whitespace().collect();
			let first = *words.first()?;
			if OPEN_ENDED.contains(&first.to_ascii_lowercase().as_str()) || first.contains(['*', '?', '"', '\'']) {
				return None;
			}
			let prefix = match words.get(1) {
				Some(second) if SUBCOMMANDS.contains(&first) && !second.starts_with('-') && second.chars().all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | ':')) => format!("{first} {second}"),
				_ => first.to_owned(),
			};
			let content = if words.len() == prefix.split_whitespace().count() { prefix } else { format!("{prefix} *") };
			Some(Rule { tool: "Bash".to_owned(), content: Some(content) })
		}
		"Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
			let path = text("file_path").or_else(|| text("notebook_path"))?.replace('\\', "/");
			let root = cwd?.replace('\\', "/");
			let root = root.trim_end_matches('/');
			if root.is_empty() || path.len() <= root.len() + 1 || !path[..root.len()].eq_ignore_ascii_case(root) || path.as_bytes()[root.len()] != b'/' {
				return None;
			}
			let relative = &path[root.len() + 1..];
			if relative.split('/').any(|part| part.is_empty() || part == "..") || relative.contains(['*', '?', '[', '(', ')']) {
				return None;
			}
			let content = match relative.rsplit_once('/') {
				Some((folder, _)) => format!("/{folder}/**"),
				None => format!("/{relative}"),
			};
			Some(Rule { tool: "Edit".to_owned(), content: Some(content) })
		}
		"WebFetch" => {
			let url = text("url")?;
			let host = url.split("://").nth(1)?.split(['/', '?', '#']).next()?.split('@').next_back()?.split(':').next()?.to_ascii_lowercase();
			(!host.is_empty()).then(|| Rule { tool: "WebFetch".to_owned(), content: Some(format!("domain:{host}")) })
		}
		name if name.starts_with("mcp__") && !name.ends_with("__") => Some(Rule { tool: name.to_owned(), content: None }),
		"AskUserQuestion" | "ExitPlanMode" | "Agent" | "Task" | "" => None,
		name => Some(Rule { tool: name.to_owned(), content: None }),
	}
}

pub fn prompt_result(output: Option<&Value>, input: &Value, unanswered: &str) -> Value {
	let verdict = output.and_then(|output| output.pointer("/hookSpecificOutput/decision"));
	match verdict.and_then(|verdict| verdict.get("behavior")).and_then(Value::as_str) {
		Some("allow") => {
			let mut result = json!({ "behavior": "allow", "updatedInput": input });
			if let Some(permissions) = verdict.and_then(|verdict| verdict.get("updatedPermissions")) {
				result["updatedPermissions"] = permissions.clone();
			}
			result
		}
		Some("deny") => json!({ "behavior": "deny", "message": verdict.and_then(|verdict| verdict.get("message")).cloned().unwrap_or_else(|| json!(unanswered)) }),
		_ => json!({ "behavior": "deny", "message": unanswered }),
	}
}

fn permission(verdict: Value) -> Value {
	json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": verdict } })
}

#[cfg(test)]
mod tests {
	use super::{always_rule, hook_output, prompt_result, Decision};

	#[test]
	fn a_permission_answer_becomes_a_prompt_tool_result() {
		let input = json!({ "command": "npm test" });
		let allow = json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": { "behavior": "allow", "updatedPermissions": [{ "type": "addRules" }] } } });
		assert_eq!(prompt_result(Some(&allow), &input, "x"), json!({ "behavior": "allow", "updatedInput": input, "updatedPermissions": [{ "type": "addRules" }] }));
		let deny = json!({ "hookSpecificOutput": { "decision": { "behavior": "deny", "message": "no" } } });
		assert_eq!(prompt_result(Some(&deny), &input, "x"), json!({ "behavior": "deny", "message": "no" }));
		assert_eq!(prompt_result(None, &input, "unanswered"), json!({ "behavior": "deny", "message": "unanswered" }));
	}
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
			always: None,
			handback: None,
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
	fn always_writes_a_narrow_project_rule() {
		let permission = blocking(BlockingKind::Permission, Some(json!({ "command": "echo always-1 > a1.txt" })), None);
		assert_eq!(hook_output(&permission, Decision::Always, None, "refused"), None);
		let mut permission = blocking(BlockingKind::Permission, Some(json!({ "command": "npm run test -- --watch" })), None);
		permission.always = always_rule("Bash", permission.tool_input.as_ref(), None).map(|rule| rule.label());
		let output = hook_output(&permission, Decision::Always, None, "refused").unwrap();
		assert_eq!(
			output["hookSpecificOutput"]["decision"],
			json!({ "behavior": "allow", "updatedPermissions": [{ "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "npm run *" }], "behavior": "allow", "destination": "localSettings" }] })
		);
	}

	#[test]
	fn always_rules_stay_narrow() {
		let rule = |tool: &str, input: Value| always_rule(tool, Some(&input), Some(r"C:\repo")).map(|rule| rule.label());
		assert_eq!(rule("Bash", json!({ "command": "echo hello" })).as_deref(), Some("Bash(echo *)"));
		assert_eq!(rule("Bash", json!({ "command": "git status" })).as_deref(), Some("Bash(git status)"));
		assert_eq!(rule("Bash", json!({ "command": "git log --oneline -5" })).as_deref(), Some("Bash(git log *)"));
		assert_eq!(rule("Bash", json!({ "command": "cargo test -q" })).as_deref(), Some("Bash(cargo test *)"));
		for refused in ["rm -rf build", "python script.py", "echo a && rm b", "ls | grep x", "echo $(whoami)", "powershell -c x", "", "   "] {
			assert_eq!(rule("Bash", json!({ "command": refused })), None, "{refused}");
		}
		assert_eq!(rule("Write", json!({ "file_path": r"C:\repo\src\foo\bar.rs" })).as_deref(), Some("Edit(/src/foo/**)"));
		assert_eq!(rule("Edit", json!({ "file_path": "c:/Repo/notes.md" })).as_deref(), Some("Edit(/notes.md)"));
		for outside in [r"C:\other\x.rs", r"C:\repository\x.rs", r"C:\repo", r"C:\repo\..\x.rs", "notes.md"] {
			assert_eq!(rule("Edit", json!({ "file_path": outside })), None, "{outside}");
		}
		assert_eq!(rule("WebFetch", json!({ "url": "https://docs.example.com/page?x=1" })).as_deref(), Some("WebFetch(domain:docs.example.com)"));
		assert_eq!(rule("mcp__github__create_issue", json!({})).as_deref(), Some("mcp__github__create_issue"));
		assert_eq!(rule("AskUserQuestion", json!({})), None);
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