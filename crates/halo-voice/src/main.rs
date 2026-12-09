use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{json, Value};
use sherpa_onnx::{GenerationConfig, OfflineRecognizer, OfflineRecognizerConfig, OfflineTts, OfflineTtsConfig};

const IDLE: Duration = Duration::from_secs(300);
const SAMPLE_RATE: i32 = 16_000;

fn file_in(folder: &Path, test: impl Fn(&str) -> bool) -> Option<String> {
	std::fs::read_dir(folder).ok()?.flatten().map(|entry| entry.path()).find(|path| path.file_name().and_then(|name| name.to_str()).is_some_and(&test)).map(|path| path.display().to_string())
}

fn recognizer(kind: &str, folder: &Path, threads: i32) -> Option<OfflineRecognizer> {
	let mut config = OfflineRecognizerConfig::default();
	config.model_config.num_threads = threads;
	config.model_config.tokens = file_in(folder, |name| name.ends_with("tokens.txt"));
	match kind {
		"whisper" => {
			config.model_config.whisper.encoder = file_in(folder, |name| name.ends_with("encoder.int8.onnx"));
			config.model_config.whisper.decoder = file_in(folder, |name| name.ends_with("decoder.int8.onnx"));
			config.model_config.whisper.task = Some("transcribe".to_owned());
		}
		_ => {
			config.model_config.transducer.encoder = file_in(folder, |name| name.starts_with("encoder") && name.ends_with(".onnx"));
			config.model_config.transducer.decoder = file_in(folder, |name| name.starts_with("decoder") && name.ends_with(".onnx"));
			config.model_config.transducer.joiner = file_in(folder, |name| name.starts_with("joiner") && name.ends_with(".onnx"));
			config.model_config.model_type = Some("nemo_transducer".to_owned());
		}
	}
	OfflineRecognizer::create(&config)
}

fn voice(kind: &str, folder: &Path, threads: i32) -> Option<OfflineTts> {
	let mut config = OfflineTtsConfig::default();
	config.model.num_threads = threads;
	let tokens = file_in(folder, |name| name == "tokens.txt");
	let data = Some(folder.join("espeak-ng-data").display().to_string());
	if kind == "kokoro" {
		config.model.kokoro.model = file_in(folder, |name| name.ends_with(".onnx"));
		config.model.kokoro.voices = file_in(folder, |name| name == "voices.bin");
		config.model.kokoro.tokens = tokens;
		config.model.kokoro.data_dir = data;
	} else {
		config.model.vits.model = file_in(folder, |name| name.ends_with(".onnx"));
		config.model.vits.tokens = tokens;
		config.model.vits.data_dir = data;
	}
	config.max_num_sentences = 1;
	OfflineTts::create(&config)
}

fn samples(encoded: &str) -> Vec<f32> {
	base64::engine::general_purpose::STANDARD.decode(encoded).unwrap_or_default().as_chunks::<4>().0.iter().map(|bytes| f32::from_le_bytes(*bytes)).collect()
}

fn main() {
	let (sender, receiver) = mpsc::channel::<Value>();
	thread::spawn(move || {
		for line in io::stdin().lock().lines().map_while(Result::ok) {
			if let Ok(message) = serde_json::from_str::<Value>(&line) {
				if sender.send(message).is_err() {
					return;
				}
			}
		}
		std::process::exit(0);
	});
	let mut out = io::stdout();
	let mut asr: Option<OfflineRecognizer> = None;
	let mut tts: Option<OfflineTts> = None;
	let reply = |out: &mut io::Stdout, message: Value| {
		let _ = writeln!(out, "{message}");
		let _ = out.flush();
	};
	loop {
		let message = match receiver.recv_timeout(IDLE) {
			Ok(message) => message,
			Err(mpsc::RecvTimeoutError::Timeout) => return,
			Err(mpsc::RecvTimeoutError::Disconnected) => return,
		};
		let id = message.get("id").cloned().unwrap_or(Value::Null);
		let threads = message.get("threads").and_then(Value::as_i64).unwrap_or(4) as i32;
		let folder = message.get("model").and_then(Value::as_str).map(PathBuf::from);
		match message.get("op").and_then(Value::as_str).unwrap_or_default() {
			"asr" => {
				let started = Instant::now();
				asr = folder.and_then(|folder| recognizer(message.get("kind").and_then(Value::as_str).unwrap_or("parakeet"), &folder, threads));
				reply(&mut out, json!({ "op": "asr", "id": id, "ready": asr.is_some(), "ms": started.elapsed().as_millis() as u64 }));
			}
			"decode" => {
				let Some(recognizer) = asr.as_ref() else {
					reply(&mut out, json!({ "op": "text", "id": id, "error": "noModel" }));
					continue;
				};
				let started = Instant::now();
				let audio = samples(message.get("pcm").and_then(Value::as_str).unwrap_or_default());
				let hotwords = message.get("hotwords").and_then(Value::as_str).filter(|words| !words.is_empty());
				let stream = match hotwords {
					Some(words) => recognizer.create_stream_with_hotwords(words),
					None => recognizer.create_stream(),
				};
				stream.accept_waveform(SAMPLE_RATE, &audio);
				recognizer.decode(&stream);
				let text = stream.get_result().map(|result| result.text.trim().to_owned()).unwrap_or_default();
				reply(&mut out, json!({ "op": "text", "id": id, "text": text, "ms": started.elapsed().as_millis() as u64, "seconds": audio.len() as f64 / SAMPLE_RATE as f64 }));
			}
			"tts" => {
				let started = Instant::now();
				tts = folder.and_then(|folder| voice(message.get("kind").and_then(Value::as_str).unwrap_or("piper"), &folder, threads));
				reply(&mut out, json!({ "op": "tts", "id": id, "ready": tts.is_some(), "ms": started.elapsed().as_millis() as u64 }));
			}
			"speak" => {
				let Some(engine) = tts.as_ref() else {
					reply(&mut out, json!({ "op": "audio", "id": id, "error": "noVoice" }));
					continue;
				};
				let config = GenerationConfig { sid: message.get("sid").and_then(Value::as_i64).unwrap_or(0) as i32, speed: message.get("speed").and_then(Value::as_f64).unwrap_or(1.0) as f32, ..GenerationConfig::default() };
				let text = message.get("text").and_then(Value::as_str).unwrap_or_default();
				let target = message.get("path").and_then(Value::as_str).unwrap_or_default();
				let saved = engine.generate_with_config::<fn(&[f32], f32) -> bool>(text, &config, None).is_some_and(|audio| audio.save(target));
				reply(&mut out, json!({ "op": "audio", "id": id, "path": target, "ok": saved }));
			}
			"quit" => return,
			_ => reply(&mut out, json!({ "op": "error", "id": id, "error": "unknownOp" })),
		}
	}
}