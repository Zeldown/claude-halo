use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use halo_core::dictation::{self, Dictation, Stop, Tick};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::native;

const EVENT: &str = "halo://voice";
const RATE: u32 = 16_000;
const PARTIAL: Duration = Duration::from_millis(600);
const LEVELS: usize = 28;

static SEND: std::sync::LazyLock<regex_lite::Regex> = std::sync::LazyLock::new(|| regex_lite::Regex::new(r"(?i)[\s,]*(envoie|envoyer|send it|send)[.!]?\s*$").unwrap());

#[derive(Default)]
pub struct Voice {
	recording: Mutex<Option<Recording>>,
	engine: Mutex<Option<Engine>>,
	spare: Mutex<Option<Child>>,
	pending: Mutex<Option<Pending>>,
	next: AtomicU64,
}

struct Pending {
	pid: u32,
	inserted: String,
	raw: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Correction {
	text: String,
	rephrased: bool,
	skipped: Option<&'static str>,
}

const CORRECTION_ARGUMENTS: [&str; 11] = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--model", "haiku", "--effort", "low", "--tools"];

fn spawn_corrector() -> Option<Child> {
	let mut arguments: Vec<String> = CORRECTION_ARGUMENTS.iter().map(|argument| (*argument).to_owned()).collect();
	arguments.push(String::new());
	let folder = root().join("correction");
	crate::ask::base_command(&arguments, Some(&folder.display().to_string()))?.spawn().ok()
}

fn session_folder(app: &AppHandle) -> Option<PathBuf> {
	let shared = app.state::<Arc<crate::gui::Shared>>();
	let latest = shared.latest.lock().ok()?;
	let sessions = &latest.as_ref()?.snapshot.sessions;
	sessions.iter().filter(|session| !session.ended).find_map(|session| session.cwd.clone()).map(PathBuf::from).filter(|folder| folder.is_dir())
}

fn near_limit(app: &AppHandle) -> bool {
	let shared = app.state::<Arc<crate::gui::Shared>>();
	let Ok(latest) = shared.latest.lock() else {
		return false;
	};
	latest.as_ref().is_some_and(|payload| payload.snapshot.accounts.iter().any(|account| account.five_hour.is_some_and(|limit| limit.percent >= 95.0) || account.seven_day.is_some_and(|limit| limit.percent >= 95.0)))
}

fn vocabulary(app: &AppHandle) -> Vec<String> {
	use halo_core::vocabulary::{from_paths, from_text, merge};
	let personal = crate::locale::settings().voice_vocabulary;
	let mut groups = Vec::new();
	if let Some(folder) = session_folder(app) {
		if let Some(name) = folder.file_name().and_then(|name| name.to_str()) {
			groups.push(vec![name.to_owned()]);
		}
		for memory in [folder.join("CLAUDE.md"), folder.join(".claude").join("CLAUDE.md")] {
			if let Ok(text) = std::fs::read_to_string(memory) {
				groups.push(from_text(&text).into_iter().take(80).collect());
			}
		}
		let mut command = Command::new("git");
		command.args(["ls-files"]).current_dir(&folder).stdin(Stdio::null()).stderr(Stdio::null());
		hide(&mut command);
		if let Ok(output) = command.output() {
			let listing = String::from_utf8_lossy(&output.stdout).into_owned();
			groups.push(from_paths(listing.lines().take(3000)).into_iter().take(120).collect());
		}
	}
	merge(&personal, &groups)
}

fn words_of(text: &str) -> Vec<String> {
	text.split_whitespace().map(|word| word.trim_matches(|character: char| !character.is_alphanumeric()).to_lowercase()).filter(|word| !word.is_empty()).collect()
}

fn letters(text: &str) -> Vec<char> {
	text.chars().filter(|character| character.is_alphanumeric()).flat_map(char::to_lowercase).take(2000).collect()
}

fn rephrased(original: &str, corrected: &str, hints: &[String]) -> bool {
	let known: std::collections::HashSet<String> = words_of(original).into_iter().chain(hints.iter().flat_map(|hint| words_of(hint))).collect();
	let joined = letters(original).into_iter().collect::<String>();
	let foreign = words_of(corrected).iter().any(|word| !known.contains(word) && !joined.contains(word.as_str()));
	let left = letters(original);
	let right = letters(corrected);
	let mut previous: Vec<usize> = (0..=right.len()).collect();
	for (row, left_char) in left.iter().enumerate() {
		let mut current = vec![row + 1];
		for (column, right_char) in right.iter().enumerate() {
			current.push((previous[column + 1] + 1).min(current[column] + 1).min(previous[column] + usize::from(left_char != right_char)));
		}
		previous = current;
	}
	previous[right.len()] as f64 > left.len().max(1) as f64 * 0.3 || foreign
}

fn ask_corrector(mut child: Child, prompt: &str) -> Option<String> {
	let mut stdin = child.stdin.take()?;
	let stdout = child.stdout.take()?;
	writeln!(stdin, "{}", json!({ "type": "user", "message": { "role": "user", "content": prompt } })).ok()?;
	stdin.flush().ok()?;
	let (sender, receiver) = mpsc::channel();
	thread::spawn(move || {
		for line in BufReader::new(stdout).lines().map_while(Result::ok) {
			let Ok(message) = serde_json::from_str::<Value>(&line) else {
				continue;
			};
			if message.get("type").and_then(Value::as_str) == Some("result") {
				let _ = sender.send(message.get("result").and_then(Value::as_str).map(str::to_owned));
				return;
			}
		}
		let _ = sender.send(None);
	});
	let answer = receiver.recv_timeout(Duration::from_secs(20)).ok().flatten();
	drop(stdin);
	let _ = child.kill();
	answer
}

fn correction_prompt(text: &str, hints: &[String]) -> String {
	let mut prompt = "This is a speech-to-text transcription of a message dictated to a coding assistant, in French, English or a mix of both. Fix only recognition errors: misheard technical terms, commands, file names, casing and punctuation. Do not rephrase, translate, answer or add anything. Reply with JSON only: {\"text\": \"...\"}.".to_owned();
	if !hints.is_empty() {
		prompt.push_str("\n\nTerms that may appear in this project: ");
		prompt.push_str(&hints.join(", "));
	}
	prompt.push_str("\n\nTranscription: ");
	prompt.push_str(&json!(text).to_string());
	prompt
}

#[tauri::command]
pub async fn voice_correct(app: AppHandle, text: String) -> Correction {
	correct(&app, text)
}

fn correct(app: &AppHandle, text: String) -> Correction {
	if crate::locale::settings().voice_correction() == "off" {
		return Correction { text, rephrased: false, skipped: Some("off") };
	}
	if text.trim().is_empty() {
		return Correction { text, rephrased: false, skipped: Some("empty") };
	}
	if near_limit(app) {
		return Correction { text, rephrased: false, skipped: Some("limit") };
	}
	let voice = app.state::<Arc<Voice>>().inner().clone();
	let hints = vocabulary(app);
	let child = voice.spare.lock().ok().and_then(|mut spare| spare.take()).or_else(spawn_corrector);
	let Some(child) = child else {
		return Correction { text, rephrased: false, skipped: Some("claude") };
	};
	let answer = ask_corrector(child, &correction_prompt(&text, &hints));
	let corrected = answer.and_then(|answer| {
		let json = answer.get(answer.find('{')?..=answer.rfind('}')?)?.to_owned();
		serde_json::from_str::<Value>(&json).ok()?.get("text")?.as_str().map(str::to_owned)
	});
	match corrected {
		Some(corrected) if !corrected.trim().is_empty() => {
			let flagged = rephrased(&text, &corrected, &hints);
			Correction { text: corrected, rephrased: flagged, skipped: None }
		}
		_ => Correction { text, rephrased: false, skipped: Some("failed") },
	}
}

struct Recording {
	target: &'static str,
	requested: Option<Stop>,
}

pub(crate) struct Engine {
	child: Child,
	stdin: ChildStdin,
	replies: Receiver<Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Update {
	state: &'static str,
	target: &'static str,
	raw: String,
	levels: Vec<f32>,
	text: String,
	reason: Option<&'static str>,
}

pub fn root() -> PathBuf {
	halo_core::wire::data_dir().join("voice")
}

pub fn runtime_dir() -> PathBuf {
	root().join("runtime")
}

pub fn model_dir(id: &str) -> PathBuf {
	root().join("models").join(id)
}

pub(crate) fn model_folder(id: &str) -> Option<PathBuf> {
	let base = model_dir(id);
	if !base.join(".ok").is_file() {
		return None;
	}
	std::fs::read_dir(&base).ok()?.flatten().map(|entry| entry.path()).find(|path| path.is_dir())
}

fn helper() -> Option<PathBuf> {
	let runtime = runtime_dir();
	if !runtime.join(".ok").is_file() {
		return None;
	}
	let name = format!("claude-halo-voice{}", std::env::consts::EXE_SUFFIX);
	let shipped = std::env::current_exe().ok()?.with_file_name(&name);
	let target = runtime.join(&name);
	let stale = match (std::fs::metadata(&shipped), std::fs::metadata(&target)) {
		(Ok(source), Ok(copy)) => source.len() != copy.len() || source.modified().ok() > copy.modified().ok(),
		(Ok(_), Err(_)) => true,
		_ => false,
	};
	if stale {
		std::fs::copy(&shipped, &target).ok()?;
	}
	target.is_file().then_some(target)
}

impl Engine {
	fn start(model: &Path) -> Option<Engine> {
		let mut engine = Engine::spawn()?;
		let threads = thread::available_parallelism().map(|count| count.get().clamp(2, 8)).unwrap_or(4);
		let kind = if model.ends_with("whisper-turbo") { "whisper" } else { "parakeet" };
		let ready = engine.ask(json!({ "op": "asr", "kind": kind, "model": model.display().to_string(), "threads": threads }), Duration::from_secs(60))?;
		ready.get("ready").and_then(Value::as_bool).unwrap_or(false).then_some(engine)
	}

	pub(crate) fn spawn() -> Option<Engine> {
		let mut command = Command::new(helper()?);
		command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
		hide(&mut command);
		let mut child = command.spawn().ok()?;
		native::tie(&child);
		let stdin = child.stdin.take()?;
		let stdout = child.stdout.take()?;
		let (sender, replies) = mpsc::channel();
		thread::spawn(move || {
			for line in BufReader::new(stdout).lines().map_while(Result::ok) {
				if let Ok(message) = serde_json::from_str::<Value>(&line) {
					if sender.send(message).is_err() {
						return;
					}
				}
			}
		});
		Some(Engine { child, stdin, replies })
	}

	pub(crate) fn ask(&mut self, message: Value, timeout: Duration) -> Option<Value> {
		while self.replies.try_recv().is_ok() {}
		writeln!(self.stdin, "{message}").ok()?;
		self.stdin.flush().ok()?;
		self.replies.recv_timeout(timeout).ok()
	}

	pub(crate) fn alive(&mut self) -> bool {
		matches!(self.child.try_wait(), Ok(None))
	}
}

#[cfg(windows)]
pub(crate) fn hide(command: &mut Command) {
	use std::os::windows::process::CommandExt;
	command.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
pub(crate) fn hide(_command: &mut Command) {}

fn emit(app: &AppHandle, target: &'static str, state: &'static str, levels: Vec<f32>, text: &str, reason: Option<&'static str>) {
	let _ = app.emit(EVENT, Update { state, target, raw: String::new(), levels, text: text.to_owned(), reason });
}

fn levels(samples: &[f32], rate: u32) -> Vec<f32> {
	let window = (rate as usize / 20).max(1);
	let start = samples.len().saturating_sub(window * LEVELS);
	let mut result: Vec<f32> = samples[start..].chunks(window).map(|chunk| (chunk.iter().map(|value| value * value).sum::<f32>() / chunk.len() as f32).sqrt()).map(|rms| (rms * 6.0).min(1.0)).collect();
	while result.len() < LEVELS {
		result.insert(0, 0.0);
	}
	result
}

fn resample(samples: &[f32], rate: u32) -> Vec<f32> {
	if rate == RATE || samples.is_empty() {
		return samples.to_vec();
	}
	let ratio = rate as f64 / RATE as f64;
	let length = (samples.len() as f64 / ratio) as usize;
	(0..length)
		.map(|index| {
			let position = index as f64 * ratio;
			let left = position.floor() as usize;
			let right = (left + 1).min(samples.len() - 1);
			let weight = (position - left as f64) as f32;
			samples[left] * (1.0 - weight) + samples[right] * weight
		})
		.collect()
}

fn encode(samples: &[f32]) -> String {
	let bytes: Vec<u8> = samples.iter().flat_map(|value| value.to_le_bytes()).collect();
	base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn capture(stop: Arc<AtomicBool>, samples: Arc<Mutex<Vec<f32>>>, rate: Arc<AtomicU64>) -> bool {
	let (ready, opened) = mpsc::channel();
	thread::spawn(move || {
		let host = cpal::default_host();
		let Some(device) = host.default_input_device() else {
			let _ = ready.send(false);
			return;
		};
		let Ok(supported) = device.default_input_config() else {
			let _ = ready.send(false);
			return;
		};
		let config = supported.config();
		let channels = config.channels.max(1) as usize;
		rate.store(config.sample_rate as u64, Ordering::SeqCst);
		let sink = samples.clone();
		let stream = match supported.sample_format() {
			cpal::SampleFormat::F32 => device.build_input_stream(
				config,
				move |data: &[f32], _: &cpal::InputCallbackInfo| {
					if let Ok(mut buffer) = sink.lock() {
						buffer.extend(data.chunks(channels).map(|frame| frame.iter().sum::<f32>() / channels as f32));
					}
				},
				|_| {},
				None,
			),
			cpal::SampleFormat::I16 => device.build_input_stream(
				config,
				move |data: &[i16], _: &cpal::InputCallbackInfo| {
					if let Ok(mut buffer) = sink.lock() {
						buffer.extend(data.chunks(channels).map(|frame| frame.iter().map(|value| *value as f32 / 32768.0).sum::<f32>() / channels as f32));
					}
				},
				|_| {},
				None,
			),
			_ => {
				let _ = ready.send(false);
				return;
			}
		};
		let Ok(stream) = stream else {
			let _ = ready.send(false);
			return;
		};
		if stream.play().is_err() {
			let _ = ready.send(false);
			return;
		}
		let _ = ready.send(true);
		while !stop.load(Ordering::SeqCst) {
			thread::sleep(Duration::from_millis(20));
		}
		drop(stream);
	});
	opened.recv_timeout(Duration::from_secs(3)).unwrap_or(false)
}

pub fn setup(app: &tauri::App) {
	app.manage(Arc::new(Voice::default()));
}

pub fn pressed(app: &AppHandle) {
	let since = Instant::now();
	let front = native::foreground_window() as usize;
	let voice = app.state::<Arc<Voice>>().inner().clone();
	if request(&voice, Stop::Shortcut) {
		return;
	}
	let session = foreground_session(app);
	let target = if crate::launcher::is_open(app) {
		"bar"
	} else if session.is_some() {
		"terminal"
	} else {
		"island"
	};
	let whisper = crate::locale::settings().voice_engine() == "whisper" && crate::models::installed("whisper-turbo");
	let Some(model) = (if whisper { Some(model_dir("whisper-turbo")) } else { model_folder("parakeet-v3") }) else {
		emit(app, target, "unavailable", Vec::new(), "", Some("model"));
		return;
	};
	{
		let Ok(mut recording) = voice.recording.lock() else {
			return;
		};
		if recording.is_some() {
			return;
		}
		*recording = Some(Recording { target, requested: None });
	}
	let stop = Arc::new(AtomicBool::new(false));
	let samples = Arc::new(Mutex::new(Vec::new()));
	let rate = Arc::new(AtomicU64::new(RATE as u64));
	crate::gui::wake_island(app);
	if !capture(stop.clone(), samples.clone(), rate.clone()) {
		if let Ok(mut recording) = voice.recording.lock() {
			*recording = None;
		}
		emit(app, target, "unavailable", Vec::new(), "", Some("microphone"));
		return;
	}
	escape(app, true);
	emit(app, target, "listening", vec![0.0; LEVELS], "", None);
	let warm = voice.clone();
	let warm_model = model.clone();
	let corrector = voice.clone();
	thread::spawn(move || {
		if let Ok(mut spare) = corrector.spare.lock() {
			let dead = spare.as_mut().is_none_or(|child| !matches!(child.try_wait(), Ok(None)));
			if dead {
				*spare = spawn_corrector();
			}
		}
	});
	thread::spawn(move || {
		if let Ok(mut engine) = warm.engine.lock() {
			if !engine.as_mut().is_some_and(Engine::alive) {
				*engine = Engine::start(&warm_model);
			}
		}
	});
	let app = app.clone();
	thread::spawn(move || run(app, Listening { target, session, since, front }, voice, stop, samples, rate));
}

fn request(voice: &Voice, ending: Stop) -> bool {
	let Ok(mut recording) = voice.recording.lock() else {
		return false;
	};
	let Some(recording) = recording.as_mut() else {
		return false;
	};
	recording.requested.get_or_insert(ending);
	true
}

pub fn stop(app: &AppHandle, ending: Stop) -> bool {
	request(app.state::<Arc<Voice>>().inner(), ending)
}

pub fn bar_closed(app: &AppHandle) {
	let voice = app.state::<Arc<Voice>>();
	if voice.recording.lock().is_ok_and(|recording| recording.as_ref().is_some_and(|recording| recording.target == "bar")) {
		request(voice.inner(), Stop::Away);
	}
}

#[tauri::command]
pub fn voice_stop(app: AppHandle) -> bool {
	stop(&app, Stop::Click)
}

fn escape(app: &AppHandle, active: bool) {
	let target = app.clone();
	let _ = app.run_on_main_thread(move || {
		if let Some(handle) = target.get_webview_window(crate::gui::LABEL).as_ref().and_then(crate::gui::hwnd) {
			native::set_escape_hotkey(handle, active);
		}
	});
}

fn foreground_session(app: &AppHandle) -> Option<u32> {
	let shared = app.state::<Arc<crate::gui::Shared>>();
	let latest = shared.latest.lock().ok()?;
	let sessions: Vec<_> = latest.as_ref()?.snapshot.sessions.iter().filter(|session| !session.ended).collect();
	let windows = sessions.iter().filter(|session| session.wsl.is_none()).filter_map(|session| session.pid.map(|pid| (pid, session.since))).filter(|(pid, _)| native::in_foreground(*pid)).max_by_key(|(_, since)| *since).map(|(pid, _)| pid);
	if windows.is_some() {
		return windows;
	}
	let linux = sessions.iter().filter(|session| session.wsl.is_some()).count();
	let hosts = native::foreground_processes_named("wsl.exe");
	(linux == 1 && hosts.len() == 1).then(|| hosts[0])
}

fn send_keys(pid: u32, erase: usize, text: &str, enter: bool) -> bool {
	let Ok(exe) = std::env::current_exe() else {
		return false;
	};
	let mut command = Command::new(exe);
	command.args(["console-send", "--pid", &pid.to_string(), "--erase", &erase.to_string(), "--text", &base64::engine::general_purpose::STANDARD.encode(text)]);
	if enter {
		command.arg("--enter");
	}
	hide(&mut command);
	command.status().ok().and_then(|status| status.code()) == Some(crate::console::SENT)
}

fn deliver(app: &AppHandle, session: Option<u32>, raw: String) {
	emit(app, "terminal", "transcribing", Vec::new(), &raw, Some("correcting"));
	let send = SEND.is_match(&raw);
	let raw = SEND.replace(&raw, "").trim().to_owned();
	let correction = correct(app, raw.clone());
	let corrected = SEND.replace(&correction.text, "").trim().to_owned();
	let chosen = if correction.skipped.is_some() || correction.rephrased || corrected.is_empty() { raw.clone() } else { corrected };
	let inserted = format!("{chosen} ");
	let Some(pid) = session.filter(|pid| send_keys(*pid, 0, &inserted, false)) else {
		native::set_clipboard(&chosen);
		emit(app, "terminal", "done", Vec::new(), &chosen, Some("copied"));
		return;
	};
	if !send {
		emit(app, "terminal", "done", Vec::new(), &chosen, Some("inserted"));
		return;
	}
	if crate::locale::settings().voice_correction() != "preview" || correction.skipped.is_some() {
		let sent = send_keys(pid, 0, "", true);
		emit(app, "terminal", "done", Vec::new(), &chosen, Some(if sent { "sent" } else { "copied" }));
		return;
	}
	let voice = app.state::<Arc<Voice>>();
	if let Ok(mut pending) = voice.pending.lock() {
		*pending = Some(Pending { pid, inserted, raw: raw.clone() });
	}
	let _ = app.emit(EVENT, Update { state: "confirm", target: "terminal", raw, levels: Vec::new(), text: chosen, reason: None });
}

#[tauri::command]
pub fn voice_send(app: AppHandle, choice: String) -> bool {
	let voice = app.state::<Arc<Voice>>();
	let Some(pending) = voice.pending.lock().ok().and_then(|mut pending| pending.take()) else {
		return false;
	};
	let sent = match choice.as_str() {
		"corrected" => send_keys(pending.pid, 0, "", true),
		"raw" => send_keys(pending.pid, pending.inserted.encode_utf16().count(), &pending.raw, true),
		_ => true,
	};
	if !sent {
		native::set_clipboard(if choice == "raw" { &pending.raw } else { pending.inserted.trim_end() });
	}
	let reason = match (choice.as_str(), sent) {
		("cancel", _) => "kept",
		(_, true) => "sent",
		(_, false) => "copied",
	};
	emit(&app, "terminal", "done", Vec::new(), if choice == "raw" { &pending.raw } else { pending.inserted.trim_end() }, Some(reason));
	sent
}

fn transcribe(voice: &Voice, samples: &[f32], rate: u32) -> Option<String> {
	let audio = resample(samples, rate);
	let id = voice.next.fetch_add(1, Ordering::SeqCst);
	let mut engine = voice.engine.lock().ok()?;
	let reply = engine.as_mut()?.ask(json!({ "op": "decode", "id": id, "pcm": encode(&audio) }), Duration::from_secs(30))?;
	reply.get("text").and_then(Value::as_str).map(str::to_owned)
}

struct Listening {
	target: &'static str,
	session: Option<u32>,
	since: Instant,
	front: usize,
}

fn run(app: AppHandle, listening: Listening, voice: Arc<Voice>, stop: Arc<AtomicBool>, samples: Arc<Mutex<Vec<f32>>>, rate: Arc<AtomicU64>) {
	let target = listening.target;
	let mut dictation = Dictation::default();
	let mut last_partial = Instant::now();
	let mut partial = String::new();
	loop {
		let current = rate.load(Ordering::SeqCst) as u32;
		let (shown, level) = samples.lock().map(|buffer| (levels(&buffer, current), dictation::loudness(&buffer, current))).unwrap_or_default();
		let requested = voice.recording.lock().ok().and_then(|recording| recording.as_ref().and_then(|recording| recording.requested));
		let tick = Tick { elapsed: listening.since.elapsed(), key_down: native::dictation_key_down(), focused: native::foreground_window() as usize == listening.front, level };
		if requested.or_else(|| dictation.tick(tick)).is_some() {
			break;
		}
		if last_partial.elapsed() >= PARTIAL && voice.engine.try_lock().is_ok_and(|engine| engine.is_some()) {
			last_partial = Instant::now();
			let snapshot = samples.lock().map(|buffer| buffer.clone()).unwrap_or_default();
			if let Some(text) = transcribe(&voice, &snapshot, current) {
				partial = text;
			}
		}
		emit(&app, target, "listening", shown, &partial, None);
		thread::sleep(Duration::from_millis(33));
	}
	stop.store(true, Ordering::SeqCst);
	escape(&app, false);
	let all = samples.lock().map(|buffer| buffer.clone()).unwrap_or_default();
	let current = rate.load(Ordering::SeqCst) as u32;
	emit(&app, target, "transcribing", levels(&all, current), &partial, None);
	let deadline = Instant::now() + Duration::from_secs(20);
	while voice.engine.lock().is_ok_and(|engine| engine.is_none()) && Instant::now() < deadline {
		thread::sleep(Duration::from_millis(100));
	}
	match transcribe(&voice, &all, current) {
		Some(text) if !text.is_empty() && target == "terminal" => deliver(&app, listening.session, text),
		Some(text) if !text.is_empty() => emit(&app, target, "done", Vec::new(), &text, None),
		Some(_) => emit(&app, target, "done", Vec::new(), "", Some("silence")),
		None => emit(&app, target, "unavailable", Vec::new(), "", Some("engine")),
	}
	if let Ok(mut recording) = voice.recording.lock() {
		*recording = None;
	}
}

impl Drop for Voice {
	fn drop(&mut self) {
		if let Ok(mut spare) = self.spare.lock() {
			if let Some(mut child) = spare.take() {
				let _ = child.kill();
			}
		}
		if let Ok(mut engine) = self.engine.lock() {
			if let Some(mut engine) = engine.take() {
				let _ = engine.child.kill();
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use halo_core::dictation::Stop;

	use super::{ask_corrector, correction_prompt, levels, model_folder, rephrased, request, resample, spawn_corrector, transcribe, Engine, Recording, Voice, LEVELS};

	#[test]
	fn a_stop_request_never_starts_a_dictation() {
		let voice = Voice::default();
		assert!(!request(&voice, Stop::Shortcut));
		assert!(voice.recording.lock().unwrap().is_none());
	}

	#[test]
	fn every_signal_stops_a_dictation_whether_held_or_hands_free() {
		for signal in [Stop::Shortcut, Stop::Escape, Stop::Click, Stop::Away] {
			let voice = Voice::default();
			*voice.recording.lock().unwrap() = Some(Recording { target: "terminal", requested: None });
			assert!(request(&voice, signal));
			assert!(request(&voice, Stop::Shortcut));
			assert_eq!(voice.recording.lock().unwrap().as_ref().and_then(|recording| recording.requested), Some(signal));
		}
	}

	#[test]
	#[ignore = "calls the installed claude command"]
	fn claude_corrects_a_misheard_command_with_the_project_terms() {
		let hints = vec!["pnpm".to_owned(), "express".to_owned()];
		let answer = ask_corrector(spawn_corrector().expect("claude"), &correction_prompt("installe express avec p n p m dans le dossier web", &hints)).expect("answer");
		assert!(answer.contains("pnpm"), "{answer}");
	}

	#[test]
	fn a_correction_that_rewrites_too_much_is_flagged() {
		let hints = vec!["pnpm".to_owned()];
		assert!(!rephrased("installe express avec p n p m", "Installe express avec pnpm.", &hints));
		assert!(rephrased("ajoute un test", "Je vais ajouter un test unitaire complet", &hints));
		assert!(!rephrased("push la branche", "Push la branche.", &hints));
	}

	#[test]
	fn audio_is_resampled_to_sixteen_kilohertz_and_measured() {
		let tone: Vec<f32> = (0..144_000).map(|index| (index as f32 / 10.0).sin() * 0.5).collect();
		assert_eq!(resample(&tone, 48_000).len(), 48_000);
		let measured = levels(&tone, 48_000);
		assert_eq!(measured.len(), LEVELS);
		assert!(measured.iter().all(|level| *level > 0.5 && *level <= 1.0));
		assert!(levels(&[], 16_000).iter().all(|level| *level == 0.0));
	}

	#[test]
	#[ignore = "needs the voice runtime and the Parakeet model installed in the data folder"]
	fn the_engine_transcribes_the_model_sample() {
		let model = model_folder("parakeet-v3").expect("model installed");
		let bytes = std::fs::read(model.join("test_wavs").join("en.wav")).unwrap();
		let samples: Vec<f32> = bytes[44..].as_chunks::<2>().0.iter().map(|pair| i16::from_le_bytes(*pair) as f32 / 32768.0).collect();
		let voice = Voice::default();
		*voice.engine.lock().unwrap() = Engine::start(&model);
		let text = transcribe(&voice, &samples, 16_000).unwrap();
		assert!(text.to_lowercase().contains("ask not what your country can do for you"), "{text}");
	}
}