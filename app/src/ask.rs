use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::images::{self, Image};
use crate::launcher;
use crate::platform;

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

#[derive(Debug, Clone, PartialEq)]
struct TaskSpec {
	folder: String,
	mode: String,
}

#[derive(Debug, Clone)]
struct Saved {
	session: String,
	choice: Choice,
	task: Option<TaskSpec>,
}

struct Conversation {
	child: Child,
	stdin: ChildStdin,
	saved: Saved,
	busy: bool,
	last_used: Instant,
}

#[derive(Default)]
pub struct Questions {
	next: AtomicU64,
	conversations: Mutex<HashMap<u64, Conversation>>,
	sessions: Mutex<HashMap<u64, Saved>>,
	models: Mutex<Vec<ModelInfo>>,
}

static TASKS: LazyLock<Mutex<HashMap<u64, (String, String)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn task_session(task: u64) -> Option<(String, String)> {
	TASKS.lock().ok()?.get(&task).cloned()
}

pub fn is_task_session(session: &str) -> bool {
	TASKS.lock().is_ok_and(|tasks| tasks.values().any(|(task_session, _)| task_session == session))
}

pub fn task_permissions(sessions: &[halo_core::view::SessionView]) -> Value {
	let tasks = TASKS.lock().map(|tasks| tasks.clone()).unwrap_or_default();
	let permissions: Vec<Value> = tasks
		.iter()
		.filter_map(|(task, (session_id, _))| {
			let blocking = sessions.iter().find(|session| &session.id == session_id)?.blocking.as_ref()?;
			blocking.answerable.then(|| json!({ "task": task, "blocking": blocking }))
		})
		.collect();
	Value::Array(permissions)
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
				if conversation.busy || conversation.last_used.elapsed() < IDLE_CLOSE {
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

pub(crate) fn base_command(arguments: &[String], folder: Option<&str>) -> Option<Command> {
	let claude = launcher::claude_path()?;
	let directory = match folder {
		Some(folder) => std::path::PathBuf::from(folder),
		None => halo_core::wire::data_dir().join("questions"),
	};
	std::fs::create_dir_all(&directory).ok()?;
	Some(internal_command(&claude, arguments, &directory))
}

fn internal_command(claude: &std::path::Path, arguments: &[String], directory: &std::path::Path) -> Command {
	let mut command = platform::command(claude);
	command.args(arguments).current_dir(directory).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
	#[cfg(not(windows))]
	std::os::unix::process::CommandExt::process_group(&mut command, 0);
	for (name, _) in std::env::vars().filter(|(name, _)| name.starts_with("CLAUDE_CODE_") || name == "CLAUDECODE") {
		command.env_remove(name);
	}
	command.env(crate::cli::INTERNAL, "1");
	command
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
	let mut child = base_command(&arguments, None)?.spawn().ok()?;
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

fn bridge(flag: &str, id: u64) -> Option<String> {
	let exe = std::env::current_exe().ok()?;
	Some(json!({ "mcpServers": { crate::mcp::SERVER: { "type": "stdio", "command": exe.display().to_string(), "args": ["mcp", flag, id.to_string()] } } }).to_string())
}

fn choice_arguments(choice: &Choice, arguments: &mut Vec<String>) {
	if let Some(model) = choice.model.as_ref().filter(|model| valid_token(model)) {
		arguments.extend(["--model".to_owned(), model.clone()]);
	}
	if let Some(effort) = choice.effort.as_ref().filter(|effort| ["low", "medium", "high", "xhigh", "max"].contains(&effort.as_str())) {
		arguments.extend(["--effort".to_owned(), effort.clone()]);
	}
}

fn valid_session(session: &str) -> bool {
	!session.is_empty() && session.chars().all(|character| character.is_ascii_hexdigit() || character == '-')
}

fn task_arguments(saved: &Saved, task: &TaskSpec, fork: bool, id: u64) -> Option<Vec<String>> {
	if !MODES.contains(&task.mode.as_str()) || !valid_session(&saved.session) {
		return None;
	}
	let mut arguments: Vec<String> = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--permission-mode", &task.mode, "--permission-prompt-tool", crate::mcp::APPROVE].iter().map(|argument| (*argument).to_owned()).collect();
	arguments.extend(["--mcp-config".to_owned(), bridge("--task", id)?]);
	arguments.extend(["--resume".to_owned(), saved.session.clone()]);
	if fork {
		arguments.push("--fork-session".to_owned());
	}
	choice_arguments(&saved.choice, &mut arguments);
	Some(arguments)
}

fn arguments(choice: &Choice, resume: Option<&str>, question: u64) -> Vec<String> {
	let plugin_tools: String = if cfg!(windows) { crate::plugins::claude_tools(true).iter().map(|tool| format!(",{}{}", crate::mcp::MCP_PREFIX, tool.name)).collect() } else { String::new() };
	let allowed = format!("{QUESTION_TOOLS},{}{plugin_tools}", crate::mcp::REQUEST_SESSION);
	let mut arguments: Vec<String> = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--tools", QUESTION_TOOLS].iter().map(|argument| (*argument).to_owned()).collect();
	arguments.extend(["--allowedTools".to_owned(), allowed]);
	if let Some(config) = bridge("--question", question) {
		arguments.extend(["--mcp-config".to_owned(), config]);
	}
	choice_arguments(choice, &mut arguments);
	if let Some(id) = resume.filter(|id| valid_session(id)) {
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

fn start(app: &AppHandle, questions: &Arc<Questions>, id: u64, saved: Saved, fork: bool) -> Option<()> {
	let (arguments, folder) = match &saved.task {
		Some(task) => (task_arguments(&saved, task, fork, id)?, Some(task.folder.as_str())),
		None => (arguments(&saved.choice, Some(saved.session.as_str()).filter(|session| !session.is_empty()), id), None),
	};
	let mut child = base_command(&arguments, folder)?.spawn().ok()?;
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
			let kind = event.get("kind").and_then(Value::as_str).unwrap_or_default();
			if let Ok(mut conversations) = reader_questions.conversations.lock() {
				if let Some(conversation) = conversations.get_mut(&id) {
					conversation.last_used = Instant::now();
					if kind == "result" {
						conversation.busy = false;
					}
					if let Some(session) = event.get("sessionId").and_then(Value::as_str).filter(|_| kind == "init") {
						conversation.saved.session = session.to_owned();
						if let Some(task) = &conversation.saved.task {
							if let Ok(mut tasks) = TASKS.lock() {
								tasks.insert(id, (session.to_owned(), task.folder.clone()));
							}
						}
						if let Ok(mut sessions) = reader_questions.sessions.lock() {
							sessions.insert(id, conversation.saved.clone());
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
	questions.conversations.lock().ok()?.insert(id, Conversation { child, stdin, saved, busy: false, last_used: Instant::now() });
	Some(())
}

fn send(questions: &Questions, id: u64, text: &str, images: &[Image]) -> bool {
	let Some(content) = images::content(text, images) else {
		return false;
	};
	let Ok(mut conversations) = questions.conversations.lock() else {
		return false;
	};
	let Some(conversation) = conversations.get_mut(&id) else {
		return false;
	};
	conversation.last_used = Instant::now();
	conversation.busy = true;
	writeln!(conversation.stdin, "{}", json!({ "type": "user", "message": { "role": "user", "content": content } })).is_ok() && conversation.stdin.flush().is_ok()
}

#[tauri::command]
pub fn ask_start(app: AppHandle, questions: State<'_, Arc<Questions>>, text: String, images: Vec<Image>, model: Option<String>, effort: Option<String>) -> Option<u64> {
	let id = questions.next.fetch_add(1, Ordering::SeqCst) + 1;
	start(&app, &questions, id, Saved { session: String::new(), choice: Choice { model, effort }, task: None }, false)?;
	send(&questions, id, &text, &images).then_some(id)
}

#[tauri::command]
pub fn ask_send(app: AppHandle, questions: State<'_, Arc<Questions>>, id: u64, text: String, images: Vec<Image>) -> bool {
	if send(&questions, id, &text, &images) {
		return true;
	}
	let Some(saved) = questions.sessions.lock().ok().and_then(|sessions| sessions.get(&id).cloned()) else {
		return false;
	};
	start(&app, &questions, id, saved, false).is_some() && send(&questions, id, &text, &images)
}

const MODES: [&str; 4] = ["default", "acceptEdits", "plan", "auto"];

pub fn promote_arguments(session: &str, mode: &str, choice: &Choice, remote: bool) -> Option<Vec<String>> {
	if !MODES.contains(&mode) || !valid_session(session) {
		return None;
	}
	let mut arguments = vec!["--resume".to_owned(), session.to_owned(), "--fork-session".to_owned(), "--permission-mode".to_owned(), mode.to_owned()];
	if remote {
		arguments.push("--remote-control".to_owned());
	}
	choice_arguments(choice, &mut arguments);
	Some(arguments)
}

#[tauri::command]
pub fn ask_promote_command(questions: State<'_, Arc<Questions>>, id: u64, folder: String, mode: String, terminal: String, remote: bool) -> Option<String> {
	let saved = questions.sessions.lock().ok().and_then(|sessions| sessions.get(&id).cloned())?;
	let arguments = promote_arguments(&saved.session, &mode, &saved.choice, remote)?;
	let terminals = crate::terminals::detect();
	crate::terminals::copy_command(crate::terminals::chosen(&terminals, &terminal).as_ref(), &folder, &arguments)
}

#[tauri::command]
pub fn ask_promote(app: AppHandle, questions: State<'_, Arc<Questions>>, id: u64, folder: String, mode: String, terminal: String, remote: bool) -> bool {
	let Some(Saved { session, choice, .. }) = questions.sessions.lock().ok().and_then(|sessions| sessions.get(&id).cloned()) else {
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

fn finish_conversation(questions: &Questions, id: u64) {
	if let Some(mut conversation) = questions.conversations.lock().ok().and_then(|mut conversations| conversations.remove(&id)) {
		platform::kill_tree(conversation.child.id());
		let _ = conversation.child.wait();
	}
}

#[tauri::command]
pub fn ask_task(app: AppHandle, questions: State<'_, Arc<Questions>>, id: u64, folder: String, mode: String, text: String, images: Vec<Image>) -> Option<u64> {
	if !std::path::Path::new(&folder).is_dir() || !matches!(halo_core::terminal::place_of(&folder), halo_core::terminal::Place::Windows(_)) {
		return None;
	}
	let mut saved = questions.sessions.lock().ok().and_then(|sessions| sessions.get(&id).cloned())?;
	saved.task = Some(TaskSpec { folder, mode });
	let task = questions.next.fetch_add(1, Ordering::SeqCst) + 1;
	start(&app, &questions, task, saved, true)?;
	finish_conversation(&questions, id);
	let prompt = if text.trim().is_empty() { "Go ahead in this folder: do what you proposed." } else { text.trim() };
	send(&questions, task, prompt, &images).then_some(task)
}

fn task_resume_arguments(saved: &Saved) -> Option<(String, Vec<String>)> {
	let task = saved.task.as_ref()?;
	if !valid_session(&saved.session) || !MODES.contains(&task.mode.as_str()) {
		return None;
	}
	let mut arguments = vec!["--resume".to_owned(), saved.session.clone(), "--permission-mode".to_owned(), task.mode.clone()];
	choice_arguments(&saved.choice, &mut arguments);
	Some((task.folder.clone(), arguments))
}

#[tauri::command]
pub fn ask_task_command(questions: State<'_, Arc<Questions>>, id: u64, terminal: String) -> Option<String> {
	let saved = questions.sessions.lock().ok().and_then(|sessions| sessions.get(&id).cloned())?;
	let (folder, arguments) = task_resume_arguments(&saved)?;
	let terminals = crate::terminals::detect();
	crate::terminals::copy_command(crate::terminals::chosen(&terminals, &terminal).as_ref(), &folder, &arguments)
}

#[tauri::command]
pub fn ask_task_terminal(app: AppHandle, questions: State<'_, Arc<Questions>>, id: u64, terminal: String) -> bool {
	let Some((folder, arguments)) = questions.sessions.lock().ok().and_then(|sessions| sessions.get(&id).cloned()).as_ref().and_then(task_resume_arguments) else {
		return false;
	};
	finish_conversation(&questions, id);
	let opened = crate::terminals::open(&terminal, &folder, &arguments);
	if opened {
		launcher::hide(&app, false);
	}
	opened
}

#[tauri::command]
pub fn ask_stop(questions: State<'_, Arc<Questions>>, id: u64) -> bool {
	let running = questions.conversations.lock().map(|conversations| conversations.contains_key(&id)).unwrap_or(false);
	finish_conversation(&questions, id);
	running
}

#[cfg(test)]
mod tests {
	use std::io::{BufRead, BufReader, Write};
	use std::path::PathBuf;

	use serde_json::{json, Value};

	use super::{arguments, event_of, internal_command, parse_models, promote_arguments, Choice};
	use crate::images::{self, Image};

	fn ask(claude: &std::path::Path, folder: &std::path::Path, resume: Option<&str>, text: &str, images: &[Image]) -> (String, String) {
		let mut arguments: Vec<String> = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--model", "haiku"].iter().map(|argument| (*argument).to_owned()).collect();
		if let Some(session) = resume {
			arguments.extend(["--resume".to_owned(), session.to_owned(), "--fork-session".to_owned()]);
		}
		let mut child = internal_command(claude, &arguments, folder).spawn().unwrap();
		let mut stdin = child.stdin.take().unwrap();
		writeln!(stdin, "{}", json!({ "type": "user", "message": { "role": "user", "content": images::content(text, images).unwrap() } })).unwrap();
		stdin.flush().unwrap();
		let mut session = String::new();
		let mut answer = String::new();
		for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
			let Ok(message) = serde_json::from_str::<Value>(&line) else {
				continue;
			};
			if let Some(id) = message.get("session_id").and_then(Value::as_str) {
				session = id.to_owned();
			}
			if message.get("type").and_then(Value::as_str) == Some("result") {
				answer = message.get("result").and_then(Value::as_str).unwrap_or_default().to_owned();
				break;
			}
		}
		drop(stdin);
		let _ = child.kill();
		let _ = child.wait();
		(session, answer)
	}

	#[test]
	#[ignore = "asks a real Claude Code about an image, set HALO_CLAUDE to claude.exe and HALO_TEST_DIR to an empty trusted folder"]
	fn an_image_reaches_claude_and_follows_the_resumed_session() {
		let claude = PathBuf::from(std::env::var("HALO_CLAUDE").expect("HALO_CLAUDE"));
		let folder = PathBuf::from(std::env::var("HALO_TEST_DIR").expect("HALO_TEST_DIR"));
		let red = Image { media_type: "image/png".to_owned(), data: "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAT0lEQVR42u3PQQkAAAgEsIty/dMYyQi+hcEKLNO+FgEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQGBywI6LQEAwyG+sAAAAABJRU5ErkJggg==".to_owned() };
		let (session, answer) = ask(&claude, &folder, None, "What is the main color of this image? Answer with one lowercase English word.", &[red]);
		assert!(answer.to_lowercase().contains("red"), "first answer: {answer}");
		let (_, answer) = ask(&claude, &folder, Some(&session), "What was the main color of the image I sent earlier? Answer with one lowercase English word.", &[]);
		assert!(answer.to_lowercase().contains("red"), "answer after the fork: {answer}");
	}

	#[test]
	fn every_claude_launched_by_halo_is_marked_internal() {
		let command = internal_command(std::path::Path::new("claude"), &["-p".to_owned()], std::path::Path::new("."));
		assert!(command.get_envs().any(|(name, value)| name == crate::cli::INTERNAL && value.is_some_and(|value| value == "1")));
	}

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