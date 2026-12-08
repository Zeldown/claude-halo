use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::launcher;

const NO_WINDOW: u32 = 0x0800_0000;
const QUESTION_TOOLS: &str = "Read,Grep,Glob,WebSearch,WebFetch";
const IDLE_CLOSE: Duration = Duration::from_secs(120);
const STREAM_EVENT: &str = "launcher://stream";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
	pub value: String,
	pub display_name: String,
	pub resolved: Option<String>,
	pub description: Option<String>,
	pub efforts: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
	pub model: Option<String>,
	pub effort: Option<String>,
}

struct Conversation {
	child: Child,
	stdin: ChildStdin,
	session_id: Option<String>,
	choice: Choice,
	last_used: Instant,
}

#[derive(Default)]
pub struct Questions {
	next: AtomicU64,
	conversations: Mutex<HashMap<u64, Conversation>>,
	sessions: Mutex<HashMap<u64, (String, Choice)>>,
	models: Mutex<Vec<ModelInfo>>,
}

pub fn setup(app: &tauri::App) {
	app.manage(Arc::new(Questions::default()));
	let questions = app.state::<Arc<Questions>>().inner().clone();
	thread::spawn(move || {
		if let Some(models) = read_models() {
			if let Ok(mut known) = questions.models.lock() {
				*known = models;
			}
		}
	});
	let questions = app.state::<Arc<Questions>>().inner().clone();
	thread::spawn(move || loop {
		thread::sleep(Duration::from_secs(15));
		if let Ok(mut conversations) = questions.conversations.lock() {
			conversations.retain(|_, conversation| {
				if conversation.last_used.elapsed() < IDLE_CLOSE {
					return true;
				}
				let _ = conversation.child.kill();
				false
			});
		}
	});
}

pub fn models(questions: &Questions) -> Vec<ModelInfo> {
	let known = questions.models.lock().map(|models| models.clone()).unwrap_or_default();
	if known.is_empty() {
		fallback_models()
	} else {
		known
	}
}

fn fallback_models() -> Vec<ModelInfo> {
	let efforts: Vec<String> = ["low", "medium", "high", "xhigh", "max"].iter().map(|level| (*level).to_owned()).collect();
	["default", "opus", "sonnet", "haiku"].iter().map(|alias| ModelInfo { value: (*alias).to_owned(), display_name: (*alias).to_owned(), resolved: None, description: None, efforts: efforts.clone() }).collect()
}

fn base_command(arguments: &[String]) -> Option<Command> {
	let claude = launcher::claude_path()?;
	let directory = halo_core::wire::data_dir().join("questions");
	std::fs::create_dir_all(&directory).ok()?;
	let mut command = Command::new(claude);
	command.args(arguments).current_dir(directory).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(NO_WINDOW);
	for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("CLAUDE_CODE_") || name == "CLAUDECODE") {
		command.env_remove(name);
	}
	Some(command)
}

pub fn parse_models(response: &Value) -> Vec<ModelInfo> {
	response
		.get("models")
		.and_then(Value::as_array)
		.map(|models| {
			models
				.iter()
				.filter_map(|model| {
					Some(ModelInfo {
						value: model.get("value")?.as_str()?.to_owned(),
						display_name: model.get("displayName").and_then(Value::as_str).unwrap_or_default().to_owned(),
						resolved: model.get("resolvedModel").and_then(Value::as_str).map(str::to_owned),
						description: model.get("description").and_then(Value::as_str).map(str::to_owned),
						efforts: model.get("supportedEffortLevels").and_then(Value::as_array).map(|levels| levels.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default(),
					})
				})
				.collect()
		})
		.unwrap_or_default()
}

fn read_models() -> Option<Vec<ModelInfo>> {
	let arguments: Vec<String> = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"].iter().map(|argument| (*argument).to_owned()).collect();
	let mut child = base_command(&arguments)?.spawn().ok()?;
	let mut stdin = child.stdin.take()?;
	let stdout = child.stdout.take()?;
	writeln!(stdin, "{}", json!({ "type": "control_request", "request_id": "halo-models", "request": { "subtype": "initialize" } })).ok()?;
	let mut models = None;
	for line in BufReader::new(stdout).lines().map_while(Result::ok).take(50) {
		let Ok(message) = serde_json::from_str::<Value>(&line) else {
			continue;
		};
		if message.get("type").and_then(Value::as_str) == Some("control_response") {
			models = message.pointer("/response/response").map(parse_models);
			break;
		}
	}
	drop(stdin);
	let _ = child.kill();
	models.filter(|models| !models.is_empty())
}

fn bridge(question: u64) -> Option<String> {
	let exe = std::env::current_exe().ok()?;
	Some(json!({ "mcpServers": { crate::mcp::SERVER: { "type": "stdio", "command": exe.display().to_string(), "args": ["mcp", "--question", question.to_string()] } } }).to_string())
}

fn arguments(choice: &Choice, resume: Option<&str>, question: u64) -> Vec<String> {
	let allowed = format!("{QUESTION_TOOLS},{}", crate::mcp::REQUEST_SESSION);
	let mut arguments: Vec<String> = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--tools", QUESTION_TOOLS].iter().map(|argument| (*argument).to_owned()).collect();
	arguments.extend(["--allowedTools".to_owned(), allowed]);
	if let Some(config) = bridge(question) {
		arguments.extend(["--mcp-config".to_owned(), config]);
	}
	if let Some(model) = choice.model.as_ref().filter(|model| valid_token(model)) {
		arguments.extend(["--model".to_owned(), model.clone()]);
	}
	if let Some(effort) = choice.effort.as_ref().filter(|effort| ["low", "medium", "high", "xhigh", "max"].contains(&effort.as_str())) {
		arguments.extend(["--effort".to_owned(), effort.clone()]);
	}
	if let Some(id) = resume.filter(|id| id.chars().all(|character| character.is_ascii_hexdigit() || character == '-')) {
		arguments.extend(["--resume".to_owned(), id.to_owned()]);
	}
	arguments
}

fn valid_token(text: &str) -> bool {
	!text.is_empty() && text.len() < 80 && text.chars().all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.' | '[' | ']'))
}

pub fn event_of(message: &Value) -> Option<Value> {
	match message.get("type").and_then(Value::as_str)? {
		"system" if message.get("subtype").and_then(Value::as_str) == Some("init") => Some(json!({ "kind": "init", "model": message.get("model"), "sessionId": message.get("session_id") })),
		"stream_event" => {
			let event = message.get("event")?;
			match event.get("type").and_then(Value::as_str)? {
				"content_block_delta" if event.pointer("/delta/type").and_then(Value::as_str) == Some("text_delta") => Some(json!({ "kind": "text", "text": event.pointer("/delta/text") })),
				_ => None,
			}
		}
		"assistant" => {
			let blocks = message.pointer("/message/content")?.as_array()?;
			let tools: Vec<Value> = blocks
				.iter()
				.filter(|block| block.get("type").and_then(Value::as_str) == Some("tool_use"))
				.map(|block| json!({ "name": block.get("name"), "detail": halo_core::model::tool_detail(block.get("name").and_then(Value::as_str).unwrap_or_default(), block.get("input")) }))
				.collect();
			(!tools.is_empty()).then(|| json!({ "kind": "tools", "tools": tools }))
		}
		"result" => Some(json!({ "kind": "result", "error": message.get("is_error").and_then(Value::as_bool).unwrap_or(false), "subtype": message.get("subtype"), "text": message.get("result") })),
		_ => None,
	}
}

fn start(app: &AppHandle, questions: &Arc<Questions>, id: u64, choice: Choice, resume: Option<String>) -> Option<()> {
	let mut child = base_command(&arguments(&choice, resume.as_deref(), id))?.spawn().ok()?;
	let stdin = child.stdin.take()?;
	let stdout = child.stdout.take()?;
	let reader_app = app.clone();
	let reader_questions = questions.clone();
	thread::spawn(move || {
		for line in BufReader::new(stdout).lines().map_while(Result::ok) {
			let Ok(message) = serde_json::from_str::<Value>(&line) else {
				continue;
			};
			let Some(event) = event_of(&message) else {
				continue;
			};
			if event.get("kind").and_then(Value::as_str) == Some("init") {
				if let (Some(session), Ok(mut conversations)) = (event.get("sessionId").and_then(Value::as_str), reader_questions.conversations.lock()) {
					if let Some(conversation) = conversations.get_mut(&id) {
						conversation.session_id = Some(session.to_owned());
						if let Ok(mut sessions) = reader_questions.sessions.lock() {
							sessions.insert(id, (session.to_owned(), conversation.choice.clone()));
						}
					}
				}
			}
			let _ = reader_app.emit_to(launcher::LABEL, STREAM_EVENT, json!({ "id": id, "event": event }));
		}
		let ended = reader_questions.conversations.lock().map(|mut conversations| conversations.remove(&id).is_some()).unwrap_or(false);
		if ended {
			let _ = reader_app.emit_to(launcher::LABEL, STREAM_EVENT, json!({ "id": id, "event": { "kind": "closed" } }));
		}
	});
	questions.conversations.lock().ok()?.insert(id, Conversation { child, stdin, session_id: resume, choice, last_used: Instant::now() });
	Some(())
}

fn send(questions: &Questions, id: u64, text: &str) -> bool {
	let Ok(mut conversations) = questions.conversations.lock() else {
		return false;
	};
	let Some(conversation) = conversations.get_mut(&id) else {
		return false;
	};
	conversation.last_used = Instant::now();
	writeln!(conversation.stdin, "{}", json!({ "type": "user", "message": { "role": "user", "content": text } })).is_ok() && conversation.stdin.flush().is_ok()
}

#[tauri::command]
pub fn ask_start(app: AppHandle, questions: State<'_, Arc<Questions>>, text: String, model: Option<String>, effort: Option<String>) -> Option<u64> {
	let id = questions.next.fetch_add(1, Ordering::SeqCst) + 1;
	start(&app, &questions, id, Choice { model, effort }, None)?;
	send(&questions, id, &text).then_some(id)
}

#[tauri::command]
pub fn ask_send(app: AppHandle, questions: State<'_, Arc<Questions>>, id: u64, text: String) -> bool {
	if send(&questions, id, &text) {
		return true;
	}
	let Some((session, choice)) = questions.sessions.lock().ok().and_then(|sessions| sessions.get(&id).cloned()) else {
		return false;
	};
	start(&app, &questions, id, choice, Some(session)).is_some() && send(&questions, id, &text)
}

const MODES: [&str; 4] = ["default", "acceptEdits", "plan", "auto"];

pub fn promote_arguments(session: &str, mode: &str, choice: &Choice, remote: bool) -> Option<Vec<String>> {
	if !MODES.contains(&mode) || session.is_empty() || !session.chars().all(|character| character.is_ascii_hexdigit() || character == '-') {
		return None;
	}
	let mut arguments = vec!["--resume".to_owned(), session.to_owned(), "--fork-session".to_owned(), "--permission-mode".to_owned(), mode.to_owned()];
	if remote {
		arguments.push("--remote-control".to_owned());
	}
	if let Some(model) = choice.model.as_ref().filter(|model| valid_token(model)) {
		arguments.extend(["--model".to_owned(), model.clone()]);
	}
	if let Some(effort) = choice.effort.as_ref().filter(|effort| ["low", "medium", "high", "xhigh", "max"].contains(&effort.as_str())) {
		arguments.extend(["--effort".to_owned(), effort.clone()]);
	}
	Some(arguments)
}

#[tauri::command]
pub fn ask_promote_command(questions: State<'_, Arc<Questions>>, id: u64, folder: String, mode: String, terminal: String, remote: bool) -> Option<String> {
	let (session, choice) = questions.sessions.lock().ok().and_then(|sessions| sessions.get(&id).cloned())?;
	let arguments = promote_arguments(&session, &mode, &choice, remote)?;
	let terminals = crate::terminals::detect();
	crate::terminals::copy_command(crate::terminals::chosen(&terminals, &terminal).as_ref(), &folder, &arguments)
}

#[tauri::command]
pub fn ask_promote(app: AppHandle, questions: State<'_, Arc<Questions>>, id: u64, folder: String, mode: String, terminal: String, remote: bool) -> bool {
	let Some((session, choice)) = questions.sessions.lock().ok().and_then(|sessions| sessions.get(&id).cloned()) else {
		return false;
	};
	if !std::path::Path::new(&folder).is_dir() && !matches!(halo_core::terminal::place_of(&folder), halo_core::terminal::Place::Wsl { .. }) {
		return false;
	}
	let Some(arguments) = promote_arguments(&session, &mode, &choice, remote) else {
		return false;
	};
	if let Some(mut conversation) = questions.conversations.lock().ok().and_then(|mut conversations| conversations.remove(&id)) {
		let _ = conversation.child.kill();
	}
	let opened = crate::terminals::open(&terminal, &folder, &arguments);
	if opened {
		let mut settings = crate::locale::settings();
		if settings.terminal != terminal {
			settings.terminal = terminal;
			let _ = crate::locale::save(&settings);
		}
		launcher::hide(&app, false);
	}
	opened
}

#[tauri::command]
pub fn ask_stop(questions: State<'_, Arc<Questions>>, id: u64) -> bool {
	let Some(mut conversation) = questions.conversations.lock().ok().and_then(|mut conversations| conversations.remove(&id)) else {
		return false;
	};
	let _ = Command::new("taskkill").args(["/PID", &conversation.child.id().to_string(), "/T", "/F"]).creation_flags(NO_WINDOW).status();
	let _ = conversation.child.wait();
	true
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::{arguments, event_of, parse_models, promote_arguments, Choice};

	#[test]
	fn a_promotion_forks_the_question_with_its_choice_and_a_safe_mode() {
		let choice = Choice { model: Some("opus".to_owned()), effort: Some("high".to_owned()) };
		assert_eq!(promote_arguments("9986c9e1-918a", "acceptEdits", &choice, false).unwrap(), ["--resume", "9986c9e1-918a", "--fork-session", "--permission-mode", "acceptEdits", "--model", "opus", "--effort", "high"]);
		assert!(promote_arguments("9986c9e1-918a", "default", &choice, true).unwrap().contains(&"--remote-control".to_owned()));
		assert!(promote_arguments("9986c9e1", "bypassPermissions", &choice, false).is_none());
		assert!(promote_arguments("x; rm", "default", &choice, false).is_none());
	}

	#[test]
	fn the_model_list_comes_from_the_initialize_response() {
		let response = json!({ "models": [{ "value": "opus", "displayName": "Opus 5.5", "description": "For complex work", "supportedEffortLevels": ["low", "high"] }, { "displayName": "broken" }] });
		let models = parse_models(&response);
		assert_eq!(models.len(), 1);
		assert_eq!(models[0].value, "opus");
		assert_eq!(models[0].efforts, ["low", "high"]);
	}

	#[test]
	fn the_stream_becomes_simple_events() {
		assert_eq!(event_of(&json!({ "type": "stream_event", "event": { "type": "content_block_delta", "delta": { "type": "text_delta", "text": "hi" } } })).unwrap()["text"], "hi");
		assert_eq!(event_of(&json!({ "type": "system", "subtype": "init", "model": "claude-opus-5-5", "session_id": "s" })).unwrap()["model"], "claude-opus-5-5");
		assert_eq!(event_of(&json!({ "type": "result", "subtype": "success", "is_error": false, "result": "done" })).unwrap()["kind"], "result");
		assert!(event_of(&json!({ "type": "rate_limit_event" })).is_none());
	}

	#[test]
	fn arguments_stay_read_only_and_reject_odd_values() {
		let safe = arguments(&Choice { model: Some("opus".to_owned()), effort: Some("high".to_owned()) }, Some("61f8ebc2-a5d7"), 3);
		assert!(safe.windows(2).any(|pair| pair == ["--tools", "Read,Grep,Glob,WebSearch,WebFetch"]));
		assert!(safe.windows(2).any(|pair| pair == ["--model", "opus"]));
		assert!(safe.windows(2).any(|pair| pair == ["--effort", "high"]));
		assert!(safe.windows(2).any(|pair| pair == ["--resume", "61f8ebc2-a5d7"]));
		let odd = arguments(&Choice { model: Some("opus --dangerously-skip-permissions".to_owned()), effort: Some("ultra".to_owned()) }, Some("x; rm"), 3);
		assert!(!odd.iter().any(|argument| argument.contains("dangerously") || argument == "--effort" || argument == "--resume"));
	}
}