use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use halo_core::speech::{seconds, segments, Lang};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::voice::{model_folder, Engine};

const EVENT: &str = "halo://read";
const OFFER_SECONDS: u64 = 120;

#[derive(Default)]
pub struct Reader {
	stop: Mutex<Option<Arc<AtomicBool>>>,
	pending: Mutex<Option<String>>,
	engines: Mutex<HashMap<&'static str, Engine>>,
	next: AtomicU64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Update {
	state: &'static str,
	text: String,
	seconds: u64,
	reason: Option<&'static str>,
}

fn emit(app: &AppHandle, state: &'static str, text: &str, seconds: u64, reason: Option<&'static str>) {
	let _ = app.emit(EVENT, Update { state, text: text.to_owned(), seconds, reason });
}

pub fn setup(app: &tauri::App) {
	app.manage(Arc::new(Reader::default()));
}

fn transcript_of(session_id: &str) -> Option<PathBuf> {
	let name = format!("{session_id}.jsonl");
	for directory in crate::cli::config_dirs() {
		let Ok(projects) = std::fs::read_dir(directory.join("projects")) else {
			continue;
		};
		for project in projects.flatten() {
			let candidate = project.path().join(&name);
			if candidate.is_file() {
				return Some(candidate);
			}
		}
	}
	None
}

fn last_answer(app: &AppHandle) -> Option<String> {
	let shared = app.state::<Arc<crate::gui::Shared>>();
	let session = {
		let latest = shared.latest.lock().ok()?;
		latest.as_ref()?.snapshot.sessions.iter().max_by_key(|session| session.since).map(|session| session.id.clone())?
	};
	let text = std::fs::read_to_string(transcript_of(&session)?).ok()?;
	text.lines().rev().filter_map(|line| serde_json::from_str::<Value>(line).ok()).find_map(|record| {
		if record.get("type").and_then(Value::as_str) != Some("assistant") {
			return None;
		}
		let blocks = record.pointer("/message/content")?.as_array()?;
		let joined: Vec<&str> = blocks.iter().filter(|block| block.get("type").and_then(Value::as_str) == Some("text")).filter_map(|block| block.get("text").and_then(Value::as_str)).collect();
		(!joined.is_empty()).then(|| joined.join("\n\n"))
	})
}

fn engine_for(reader: &Reader, lang: Lang) -> bool {
	let (key, id, kind) = match lang {
		Lang::French => ("fr", "piper-fr", "piper"),
		Lang::English => ("en", "kokoro-en", "kokoro"),
	};
	let Ok(mut engines) = reader.engines.lock() else {
		return false;
	};
	if engines.get_mut(key).is_some_and(Engine::alive) {
		return true;
	}
	let Some(model) = model_folder(id) else {
		return false;
	};
	let Some(mut engine) = Engine::spawn() else {
		return false;
	};
	let ready = engine.ask(json!({ "op": "tts", "kind": kind, "model": model.display().to_string(), "threads": 2 }), Duration::from_secs(60));
	if ready.and_then(|reply| reply.get("ready").and_then(Value::as_bool)) != Some(true) {
		return false;
	}
	engines.insert(key, engine);
	true
}

fn synthesize(reader: &Reader, lang: Lang, text: &str) -> Option<PathBuf> {
	if !engine_for(reader, lang) {
		return None;
	}
	let key = if lang == Lang::French { "fr" } else { "en" };
	let folder = crate::voice::root().join("speech");
	std::fs::create_dir_all(&folder).ok()?;
	let path = folder.join(format!("{}.wav", reader.next.fetch_add(1, Ordering::SeqCst) % 8));
	let mut engines = reader.engines.lock().ok()?;
	let reply = engines.get_mut(key)?.ask(json!({ "op": "speak", "text": text, "path": path.display().to_string(), "sid": 0 }), Duration::from_secs(30))?;
	reply.get("ok").and_then(Value::as_bool).filter(|ok| *ok).map(|_| path)
}

#[cfg(windows)]
fn play(path: &std::path::Path) {
	use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_FILENAME, SND_NODEFAULT, SND_SYNC};
	let wide: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain(Some(0)).collect();
	unsafe { PlaySoundW(wide.as_ptr(), std::ptr::null_mut(), SND_FILENAME | SND_SYNC | SND_NODEFAULT) };
}

#[cfg(windows)]
fn silence() {
	use windows_sys::Win32::Media::Audio::PlaySoundW;
	unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
}

#[cfg(not(windows))]
fn play(_path: &std::path::Path) {}

#[cfg(not(windows))]
fn silence() {}

fn speak(app: AppHandle, reader: Arc<Reader>, text: String) {
	let parts = segments(&text);
	if parts.is_empty() {
		emit(&app, "done", "", 0, Some("empty"));
		return;
	}
	let stop = Arc::new(AtomicBool::new(false));
	if let Ok(mut current) = reader.stop.lock() {
		*current = Some(stop.clone());
	}
	crate::gui::wake_island(&app);
	let total = seconds(&parts);
	emit(&app, "reading", &parts[0].1, total, None);
	let (sender, receiver) = mpsc::sync_channel::<(String, Option<PathBuf>)>(2);
	let producer = reader.clone();
	let producer_stop = stop.clone();
	thread::spawn(move || {
		for (lang, sentence) in parts {
			if producer_stop.load(Ordering::SeqCst) {
				return;
			}
			let path = synthesize(&producer, lang, &sentence);
			if sender.send((sentence, path)).is_err() {
				return;
			}
		}
	});
	let mut spoken = false;
	for (sentence, path) in receiver {
		if stop.load(Ordering::SeqCst) {
			break;
		}
		let Some(path) = path else {
			emit(&app, "unavailable", "", 0, Some("voice"));
			stop.store(true, Ordering::SeqCst);
			break;
		};
		spoken = true;
		emit(&app, "reading", &sentence, total, None);
		play(&path);
	}
	let stopped = stop.swap(true, Ordering::SeqCst);
	if spoken {
		emit(&app, "done", "", 0, if stopped { Some("stopped") } else { None });
	}
}

fn summarize(text: &str) -> Option<String> {
	let arguments: Vec<String> = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--model", "haiku", "--effort", "low", "--tools", ""].iter().map(|argument| (*argument).to_owned()).collect();
	let mut child = crate::ask::base_command(&arguments, Some(&crate::voice::root().join("correction").display().to_string()))?.spawn().ok()?;
	let mut stdin = child.stdin.take()?;
	let stdout = child.stdout.take()?;
	let prompt = format!("Summarize this answer from a coding assistant so it can be listened to: 3 to 5 short sentences, in the language of the answer, plain text, no markdown, no code.\n\n{text}");
	writeln!(stdin, "{}", json!({ "type": "user", "message": { "role": "user", "content": prompt } })).ok()?;
	stdin.flush().ok()?;
	let summary = BufReader::new(stdout).lines().map_while(Result::ok).filter_map(|line| serde_json::from_str::<Value>(&line).ok()).find(|message| message.get("type").and_then(Value::as_str) == Some("result")).and_then(|message| message.get("result").and_then(Value::as_str).map(str::to_owned));
	drop(stdin);
	let _ = child.kill();
	summary
}

fn start(app: &AppHandle, text: String) {
	let reader = app.state::<Arc<Reader>>().inner().clone();
	let total = seconds(&segments(&text));
	if total > OFFER_SECONDS {
		if let Ok(mut pending) = reader.pending.lock() {
			*pending = Some(text);
		}
		crate::gui::wake_island(app);
		emit(app, "offer", "", total, None);
		return;
	}
	let app = app.clone();
	thread::spawn(move || speak(app, reader, text));
}

pub fn pressed(app: &AppHandle) {
	let reader = app.state::<Arc<Reader>>().inner().clone();
	let playing = reader.stop.lock().ok().and_then(|current| current.clone()).is_some_and(|stop| !stop.load(Ordering::SeqCst));
	if playing {
		stop(app);
		return;
	}
	if crate::launcher::is_open(app) {
		let _ = app.emit_to(crate::launcher::LABEL, "launcher://read", ());
		return;
	}
	match last_answer(app) {
		Some(text) => start(app, text),
		None => emit(app, "unavailable", "", 0, Some("nothing")),
	}
}

fn stop(app: &AppHandle) {
	let reader = app.state::<Arc<Reader>>();
	if let Some(stop) = reader.stop.lock().ok().and_then(|current| current.clone()) {
		stop.store(true, Ordering::SeqCst);
	}
	silence();
}

#[tauri::command]
pub fn voice_read(app: AppHandle, text: String) {
	start(&app, text);
}

#[tauri::command]
pub fn voice_read_choice(app: AppHandle, choice: String) {
	let reader = app.state::<Arc<Reader>>().inner().clone();
	let Some(text) = reader.pending.lock().ok().and_then(|mut pending| pending.take()) else {
		return;
	};
	match choice.as_str() {
		"summary" => {
			emit(&app, "summarizing", "", 0, None);
			thread::spawn(move || match summarize(&text) {
				Some(summary) => speak(app, reader, summary),
				None => emit(&app, "unavailable", "", 0, Some("summary")),
			});
		}
		"all" => {
			thread::spawn(move || speak(app, reader, text));
		}
		_ => emit(&app, "done", "", 0, Some("stopped")),
	}
}

#[tauri::command]
pub fn voice_read_stop(app: AppHandle) {
	stop(&app);
}

#[cfg(test)]
mod tests {
	use halo_core::speech::Lang;

	use super::{synthesize, Reader};

	#[test]
	#[ignore = "needs the voice runtime and the French and English voices installed in the data folder"]
	fn both_voices_speak_a_sentence() {
		let reader = Reader::default();
		let french = synthesize(&reader, Lang::French, "Le test passe maintenant.").expect("french voice");
		let english = synthesize(&reader, Lang::English, "The build is green again.").expect("english voice");
		assert!(std::fs::metadata(french).unwrap().len() > 10_000);
		assert!(std::fs::metadata(english).unwrap().len() > 10_000);
	}
}