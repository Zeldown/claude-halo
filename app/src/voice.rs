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
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

use crate::native;

const EVENT: &str = "halo://voice";
const RATE: u32 = 16_000;
const TAP: Duration = Duration::from_millis(300);
const PARTIAL: Duration = Duration::from_millis(600);
const LEVELS: usize = 28;

#[derive(Default)]
pub struct Voice {
	recording: Mutex<Option<Recording>>,
	engine: Mutex<Option<Engine>>,
	next: AtomicU64,
}

struct Recording {
	stop: Arc<AtomicBool>,
	toggled: bool,
}

struct Engine {
	child: Child,
	stdin: ChildStdin,
	replies: Receiver<Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Update {
	state: &'static str,
	target: &'static str,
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

fn model_folder(id: &str) -> Option<PathBuf> {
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
	let shipped = std::env::current_exe().ok()?.with_file_name("claude-halo-voice.exe");
	let target = runtime.join("claude-halo-voice.exe");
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
		let mut command = Command::new(helper()?);
		command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
		hide(&mut command);
		let mut child = command.spawn().ok()?;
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
		let mut engine = Engine { child, stdin, replies };
		let threads = thread::available_parallelism().map(|count| count.get().clamp(2, 8)).unwrap_or(4);
		let ready = engine.ask(json!({ "op": "asr", "kind": "parakeet", "model": model.display().to_string(), "threads": threads }), Duration::from_secs(60))?;
		ready.get("ready").and_then(Value::as_bool).unwrap_or(false).then_some(engine)
	}

	fn ask(&mut self, message: Value, timeout: Duration) -> Option<Value> {
		while self.replies.try_recv().is_ok() {}
		writeln!(self.stdin, "{message}").ok()?;
		self.stdin.flush().ok()?;
		self.replies.recv_timeout(timeout).ok()
	}

	fn alive(&mut self) -> bool {
		matches!(self.child.try_wait(), Ok(None))
	}
}

#[cfg(windows)]
fn hide(command: &mut Command) {
	use std::os::windows::process::CommandExt;
	command.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hide(_command: &mut Command) {}

fn emit(app: &AppHandle, target: &'static str, state: &'static str, levels: Vec<f32>, text: &str, reason: Option<&'static str>) {
	let _ = app.emit(EVENT, Update { state, target, levels, text: text.to_owned(), reason });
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
	let voice = app.state::<Arc<Voice>>().inner().clone();
	let toggled_off = voice.recording.lock().ok().and_then(|mut recording| recording.as_mut().filter(|recording| recording.toggled).map(|recording| recording.stop.store(true, Ordering::SeqCst))).is_some();
	if toggled_off {
		return;
	}
	if voice.recording.lock().is_ok_and(|recording| recording.is_some()) {
		return;
	}
	let target = if crate::launcher::is_open(app) { "bar" } else { "island" };
	let Some(model) = model_folder("parakeet-v3") else {
		emit(app, target, "unavailable", Vec::new(), "", Some("model"));
		return;
	};
	let stop = Arc::new(AtomicBool::new(false));
	let samples = Arc::new(Mutex::new(Vec::new()));
	let rate = Arc::new(AtomicU64::new(RATE as u64));
	crate::gui::wake_island(app);
	if !capture(stop.clone(), samples.clone(), rate.clone()) {
		emit(app, target, "unavailable", Vec::new(), "", Some("microphone"));
		return;
	}
	if let Ok(mut recording) = voice.recording.lock() {
		*recording = Some(Recording { stop: stop.clone(), toggled: false });
	}
	emit(app, target, "listening", vec![0.0; LEVELS], "", None);
	let warm = voice.clone();
	let warm_model = model.clone();
	thread::spawn(move || {
		if let Ok(mut engine) = warm.engine.lock() {
			if !engine.as_mut().is_some_and(Engine::alive) {
				*engine = Engine::start(&warm_model);
			}
		}
	});
	let app = app.clone();
	thread::spawn(move || run(app, target, voice, stop, samples, rate));
}

fn transcribe(voice: &Voice, samples: &[f32], rate: u32) -> Option<String> {
	let audio = resample(samples, rate);
	let id = voice.next.fetch_add(1, Ordering::SeqCst);
	let mut engine = voice.engine.lock().ok()?;
	let reply = engine.as_mut()?.ask(json!({ "op": "decode", "id": id, "pcm": encode(&audio) }), Duration::from_secs(30))?;
	reply.get("text").and_then(Value::as_str).map(str::to_owned)
}

fn run(app: AppHandle, target: &'static str, voice: Arc<Voice>, stop: Arc<AtomicBool>, samples: Arc<Mutex<Vec<f32>>>, rate: Arc<AtomicU64>) {
	let started = Instant::now();
	let mut released = false;
	let mut last_partial = Instant::now();
	let mut partial = String::new();
	while !stop.load(Ordering::SeqCst) {
		thread::sleep(Duration::from_millis(33));
		if !released && !native::dictation_key_down() {
			released = true;
			if started.elapsed() < TAP {
				if let Ok(mut recording) = voice.recording.lock() {
					if let Some(recording) = recording.as_mut() {
						recording.toggled = true;
					}
				}
			} else {
				stop.store(true, Ordering::SeqCst);
				break;
			}
		}
		let snapshot = samples.lock().map(|buffer| buffer.clone()).unwrap_or_default();
		let current = rate.load(Ordering::SeqCst) as u32;
		if last_partial.elapsed() >= PARTIAL && voice.engine.try_lock().is_ok_and(|engine| engine.is_some()) {
			last_partial = Instant::now();
			if let Some(text) = transcribe(&voice, &snapshot, current) {
				partial = text;
			}
		}
		emit(&app, target, "listening", levels(&snapshot, current), &partial, None);
	}
	let all = samples.lock().map(|buffer| buffer.clone()).unwrap_or_default();
	let current = rate.load(Ordering::SeqCst) as u32;
	emit(&app, target, "transcribing", levels(&all, current), &partial, None);
	let deadline = Instant::now() + Duration::from_secs(20);
	while voice.engine.lock().is_ok_and(|engine| engine.is_none()) && Instant::now() < deadline {
		thread::sleep(Duration::from_millis(100));
	}
	match transcribe(&voice, &all, current) {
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
		if let Ok(mut engine) = self.engine.lock() {
			if let Some(mut engine) = engine.take() {
				let _ = engine.child.kill();
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::{levels, model_folder, resample, transcribe, Engine, Voice, LEVELS};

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
		let samples: Vec<f32> = bytes[44..].chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0).collect();
		let voice = Voice::default();
		*voice.engine.lock().unwrap() = Engine::start(&model);
		let text = transcribe(&voice, &samples, 16_000).unwrap();
		assert!(text.to_lowercase().contains("ask not what your country can do for you"), "{text}");
	}
}
