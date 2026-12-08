use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::voice::{hide, model_dir, root, runtime_dir};

const EVENT: &str = "halo://voice-install";
const RELEASES: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/";

struct Part {
	url: &'static str,
	name: &'static str,
	sha256: &'static str,
	size: u64,
	archive: bool,
}

struct Component {
	id: &'static str,
	parts: &'static [Part],
}

#[cfg(windows)]
const RUNTIME: Part = Part { url: "v1.13.8/sherpa-onnx-v1.13.8-win-x64-shared-MD-Release.tar.bz2", name: "runtime.tar.bz2", sha256: "3e971a04b2e0ba4dfa53d381a006367ce8c9f5f09b4ae00043e9845c2baded22", size: 20_494_724, archive: true };
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const RUNTIME: Part = Part { url: "v1.13.8/sherpa-onnx-v1.13.8-osx-arm64-shared-lib.tar.bz2", name: "runtime.tar.bz2", sha256: "ae77050cdae565496059d96f5ab33d77b397a0864282a4e4a26e3b3b3effb948", size: 8_773_198, archive: true };
#[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
const RUNTIME: Part = Part { url: "v1.13.8/sherpa-onnx-v1.13.8-osx-x64-shared-lib.tar.bz2", name: "runtime.tar.bz2", sha256: "0f88371565a06372889c76266e253abd1b415fcc6f98232cabd968933efb0711", size: 10_014_197, archive: true };
#[cfg(not(any(windows, target_os = "macos")))]
const RUNTIME: Part = Part { url: "v1.13.8/sherpa-onnx-v1.13.8-linux-x64-shared-lib.tar.bz2", name: "runtime.tar.bz2", sha256: "3892d184be41027e18165e67f549cd4e4cdd8dcd73ac5579e97afd55e14e30b6", size: 9_816_899, archive: true };

const CATALOG: [Component; 5] = [
	Component { id: "runtime", parts: &[RUNTIME] },
	Component { id: "parakeet-v3", parts: &[Part { url: "asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2", name: "parakeet.tar.bz2", sha256: "1495e91b59d7fc53ddca91f3431758ec99f8fa253fdb0e1e851be0f72b14b0f9", size: 487_211_443, archive: true }] },
	Component { id: "piper-fr", parts: &[Part { url: "tts-models/vits-piper-fr_FR-siwis-medium-int8.tar.bz2", name: "piper-fr.tar.bz2", sha256: "3909cff9b3cfd4820c66aa13bf554315c82e34899c161f0b446ece372bc4b5ec", size: 20_914_888, archive: true }] },
	Component { id: "kokoro-en", parts: &[Part { url: "tts-models/kokoro-int8-en-v0_19.tar.bz2", name: "kokoro-en.tar.bz2", sha256: "c9f0dd393615805b0bab050c340834d5e684e732aec91c0e860cd30e982c08bd", size: 103_248_205, archive: true }] },
	Component {
		id: "whisper-turbo",
		parts: &[
			Part { url: "https://huggingface.co/csukuangfj/sherpa-onnx-whisper-turbo/resolve/main/turbo-encoder.int8.onnx", name: "turbo-encoder.int8.onnx", sha256: "b02dcdf54f348741e93fe732b67d933c8dcb6735655f710640143081db38878b", size: 674_716_297, archive: false },
			Part { url: "https://huggingface.co/csukuangfj/sherpa-onnx-whisper-turbo/resolve/main/turbo-decoder.int8.onnx", name: "turbo-decoder.int8.onnx", sha256: "20accd02388482eb3a46bd615631adfdc85e1eb2c7db9ea3f02a40ffe6b81547", size: 361_080_764, archive: false },
			Part { url: "https://huggingface.co/csukuangfj/sherpa-onnx-whisper-turbo/resolve/main/turbo-tokens.txt", name: "turbo-tokens.txt", sha256: "b34b360dbb493e781e479794586d661700670d65564001f23024971d1f2fa126", size: 816_730, archive: false },
		],
	},
];

#[derive(Default)]
pub struct Installs {
	running: Mutex<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentStatus {
	id: &'static str,
	installed: bool,
	size: u64,
	installing: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
	id: &'static str,
	received: u64,
	total: u64,
	state: &'static str,
}

pub fn setup(app: &tauri::App) {
	app.manage(Arc::new(Installs::default()));
}

fn folder_of(id: &str) -> PathBuf {
	if id == "runtime" {
		runtime_dir()
	} else {
		model_dir(id)
	}
}

pub fn installed(id: &str) -> bool {
	folder_of(id).join(".ok").is_file()
}

fn url_of(part: &Part) -> String {
	if part.url.starts_with("https://") {
		part.url.to_owned()
	} else {
		format!("{RELEASES}{}", part.url)
	}
}

fn sha256_of(path: &Path) -> Option<String> {
	let mut file = fs::File::open(path).ok()?;
	let mut hasher = Sha256::new();
	let mut buffer = vec![0u8; 1 << 20];
	loop {
		let read = file.read(&mut buffer).ok()?;
		if read == 0 {
			break;
		}
		hasher.update(&buffer[..read]);
	}
	Some(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

fn download(report: &mut dyn FnMut(Progress), id: &'static str, part: &Part, target: &Path, done: u64, total: u64) -> Result<(), &'static str> {
	let partial = target.with_extension("part");
	let start = fs::metadata(&partial).map(|metadata| metadata.len()).unwrap_or(0);
	let mut request = ureq::get(&url_of(part)).timeout(Duration::from_secs(3600));
	if start > 0 {
		request = request.set("Range", &format!("bytes={start}-"));
	}
	let response = request.call().map_err(|_| "network")?;
	let resumed = response.status() == 206;
	let mut file = OpenOptions::new().create(true).append(resumed).write(true).truncate(!resumed).open(&partial).map_err(|_| "disk")?;
	let mut received = if resumed { start } else { 0 };
	let mut reader = response.into_reader();
	let mut buffer = vec![0u8; 1 << 16];
	let mut last = Instant::now();
	loop {
		let read = reader.read(&mut buffer).map_err(|_| "network")?;
		if read == 0 {
			break;
		}
		file.write_all(&buffer[..read]).map_err(|_| "disk")?;
		received += read as u64;
		if last.elapsed() >= Duration::from_millis(250) {
			last = Instant::now();
			report(Progress { id, received: done + received, total, state: "downloading" });
		}
	}
	drop(file);
	if sha256_of(&partial).as_deref() != Some(part.sha256) {
		let _ = fs::remove_file(&partial);
		return Err("digest");
	}
	fs::rename(&partial, target).map_err(|_| "disk")
}

fn extract(archive: &Path, folder: &Path) -> Result<(), &'static str> {
	let tar = std::env::var("SystemRoot").map(|root| PathBuf::from(root).join("System32").join("tar.exe")).unwrap_or_else(|_| PathBuf::from("tar"));
	let mut command = Command::new(tar);
	command.arg("-xjf").arg(archive).arg("-C").arg(folder);
	hide(&mut command);
	let status = command.status().map_err(|_| "extract")?;
	if !status.success() {
		return Err("extract");
	}
	fs::remove_file(archive).map_err(|_| "disk")
}

fn finish_runtime(folder: &Path) -> Result<(), &'static str> {
	let library = fs::read_dir(folder).map_err(|_| "extract")?.flatten().map(|entry| entry.path().join("lib")).find(|lib| lib.is_dir()).ok_or("extract")?;
	for entry in fs::read_dir(&library).map_err(|_| "extract")?.flatten() {
		let path = entry.path();
		let name = entry.file_name().to_string_lossy().into_owned();
		if path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| ["dll", "dylib", "so"].contains(&extension)) || name.contains(".so.") {
			fs::copy(&path, folder.join(entry.file_name())).map_err(|_| "disk")?;
		}
	}
	for entry in fs::read_dir(folder).map_err(|_| "disk")?.flatten() {
		if entry.path().is_dir() {
			let _ = fs::remove_dir_all(entry.path());
		}
	}
	Ok(())
}

fn install(report: &mut dyn FnMut(Progress), component: &'static Component) -> Result<(), &'static str> {
	let folder = folder_of(component.id);
	fs::create_dir_all(&folder).map_err(|_| "disk")?;
	let total: u64 = component.parts.iter().map(|part| part.size).sum();
	let mut done = 0;
	for part in component.parts {
		let target = if part.archive { root().join("downloads").join(part.name) } else { folder.join(part.name) };
		fs::create_dir_all(target.parent().unwrap_or(&folder)).map_err(|_| "disk")?;
		if !target.is_file() || sha256_of(&target).as_deref() != Some(part.sha256) {
			download(report, component.id, part, &target, done, total)?;
		}
		done += part.size;
		if part.archive {
			report(Progress { id: component.id, received: done, total, state: "extracting" });
			extract(&target, &folder)?;
		}
	}
	if component.id == "runtime" {
		finish_runtime(&folder)?;
	}
	fs::write(folder.join(".ok"), component.parts.iter().map(|part| part.sha256).collect::<Vec<_>>().join("\n")).map_err(|_| "disk")
}

#[tauri::command]
pub fn voice_status(installs: State<'_, Arc<Installs>>) -> Vec<ComponentStatus> {
	let running = installs.running.lock().map(|running| running.clone()).unwrap_or_default();
	CATALOG.iter().map(|component| ComponentStatus { id: component.id, installed: installed(component.id), size: component.parts.iter().map(|part| part.size).sum(), installing: running.iter().any(|id| id == component.id) }).collect()
}

#[tauri::command]
pub fn voice_install(app: AppHandle, ids: Vec<String>) {
	let installs = app.state::<Arc<Installs>>().inner().clone();
	let wanted: Vec<&'static Component> = CATALOG.iter().filter(|component| ids.iter().any(|id| id == component.id) && !installed(component.id)).collect();
	if let Ok(mut running) = installs.running.lock() {
		running.extend(wanted.iter().map(|component| component.id.to_owned()));
	}
	std::thread::spawn(move || {
		for component in wanted {
			let emitter = app.clone();
			let mut report = move |progress: Progress| {
				let _ = emitter.emit(EVENT, progress);
			};
			let state = match install(&mut report, component) {
				Ok(()) => "installed",
				Err(reason) => reason,
			};
			if let Ok(mut running) = installs.running.lock() {
				running.retain(|id| id != component.id);
			}
			let size = component.parts.iter().map(|part| part.size).sum();
			let _ = app.emit(EVENT, Progress { id: component.id, received: size, total: size, state });
		}
	});
}

#[cfg(test)]
mod tests {
	use super::{install, installed, Progress, CATALOG};

	#[test]
	#[ignore = "downloads about 40 MB from the official sherpa-onnx releases into a temporary data folder"]
	fn components_are_downloaded_verified_and_extracted() {
		let folder = tempfile::tempdir().unwrap();
		std::env::set_var("LOCALAPPDATA", folder.path());
		let mut events = Vec::new();
		let mut report = |progress: Progress| events.push(progress.state);
		for id in ["runtime", "piper-fr"] {
			let component = CATALOG.iter().find(|component| component.id == id).unwrap();
			install(&mut report, component).unwrap();
			assert!(installed(id));
		}
		assert!(folder.path().join("ClaudeHalo").join("voice").join("runtime").join(format!("{}sherpa-onnx-c-api{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX)).is_file());
		assert!(events.contains(&"extracting"));
	}
}