#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::Duration;

#[cfg(windows)]
use halo_core::undocumented::{prompt, remote_panel_choice, Prompt};

pub const SENT: i32 = 0;
pub const INPUT_PENDING: i32 = 2;
pub const DRAFT: i32 = 3;
pub const UNRECOGNISED: i32 = 4;
pub const UNREACHABLE: i32 = 5;

#[cfg(windows)]
mod imp {
	use std::ptr::null_mut;

	use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
	use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
	use windows_sys::Win32::System::Console::{AttachConsole, FreeConsole, GetConsoleScreenBufferInfo, GetNumberOfConsoleInputEvents, ReadConsoleOutputCharacterW, WriteConsoleInputW, CONSOLE_SCREEN_BUFFER_INFO, COORD, INPUT_RECORD, KEY_EVENT, KEY_EVENT_RECORD, KEY_EVENT_RECORD_0};

	fn open(name: &str) -> Option<HANDLE> {
		let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
		let handle = unsafe { CreateFileW(wide.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, null_mut()) };
		(handle != INVALID_HANDLE_VALUE).then_some(handle)
	}

	pub struct Attached {
		input: HANDLE,
		output: HANDLE,
	}

	impl Attached {
		pub fn to(pid: u32) -> Option<Attached> {
			unsafe {
				FreeConsole();
				if AttachConsole(pid) == 0 {
					return None;
				}
			}
			Some(Attached { input: open("CONIN$")?, output: open("CONOUT$")? })
		}

		pub fn pending_input(&self) -> Option<u32> {
			let mut count = 0;
			(unsafe { GetNumberOfConsoleInputEvents(self.input, &mut count) } != 0).then_some(count)
		}

		pub fn screen(&self) -> Option<String> {
			let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
			if unsafe { GetConsoleScreenBufferInfo(self.output, &mut info) } == 0 {
				return None;
			}
			let width = info.dwSize.X.max(0) as usize;
			let mut text = String::new();
			for row in info.srWindow.Top..=info.srWindow.Bottom {
				let mut buffer = vec![0u16; width];
				let mut read = 0;
				unsafe { ReadConsoleOutputCharacterW(self.output, buffer.as_mut_ptr(), width as u32, COORD { X: 0, Y: row }, &mut read) };
				text.push_str(String::from_utf16_lossy(&buffer[..read as usize]).trim_end());
				text.push('\n');
			}
			Some(text)
		}

		pub fn press(&self, code: u16, character: u16) -> bool {
			let mut records: Vec<INPUT_RECORD> = Vec::new();
			for down in [1, 0] {
				let mut record: INPUT_RECORD = unsafe { std::mem::zeroed() };
				record.EventType = KEY_EVENT as u16;
				record.Event.KeyEvent = KEY_EVENT_RECORD { bKeyDown: down, wRepeatCount: 1, wVirtualKeyCode: code, wVirtualScanCode: 0, uChar: KEY_EVENT_RECORD_0 { UnicodeChar: character }, dwControlKeyState: 0 };
				records.push(record);
			}
			let mut written = 0;
			(unsafe { WriteConsoleInputW(self.input, records.as_ptr(), records.len() as u32, &mut written) } != 0) && written == 2
		}

		pub fn type_text(&self, text: &str, enter: bool) -> bool {
			self.edit(0, text, enter)
		}

		pub fn edit(&self, erase: usize, text: &str, enter: bool) -> bool {
			let mut records: Vec<INPUT_RECORD> = Vec::new();
			let mut key = |code: u16, character: u16| {
				for down in [1, 0] {
					let mut record: INPUT_RECORD = unsafe { std::mem::zeroed() };
					record.EventType = KEY_EVENT as u16;
					record.Event.KeyEvent = KEY_EVENT_RECORD { bKeyDown: down, wRepeatCount: 1, wVirtualKeyCode: code, wVirtualScanCode: 0, uChar: KEY_EVENT_RECORD_0 { UnicodeChar: character }, dwControlKeyState: 0 };
					records.push(record);
				}
			};
			for _ in 0..erase {
				key(0x08, 8);
			}
			for unit in text.encode_utf16() {
				key(0, unit);
			}
			if enter {
				key(0x0D, 13);
			}
			let mut written = 0;
			(unsafe { WriteConsoleInputW(self.input, records.as_ptr(), records.len() as u32, &mut written) } != 0) && written as usize == records.len()
		}
	}

	impl Drop for Attached {
		fn drop(&mut self) {
			unsafe {
				CloseHandle(self.input);
				CloseHandle(self.output);
				FreeConsole();
			}
		}
	}
}

#[cfg(windows)]
fn checked(pid: u32) -> Result<imp::Attached, i32> {
	let console = imp::Attached::to(pid).ok_or(UNREACHABLE)?;
	if console.pending_input() != Some(0) {
		return Err(INPUT_PENDING);
	}
	match console.screen().as_deref().map(prompt) {
		Some(Prompt::Empty) => {}
		Some(Prompt::Draft) => return Err(DRAFT),
		_ => return Err(UNRECOGNISED),
	}
	if console.pending_input() != Some(0) {
		return Err(INPUT_PENDING);
	}
	Ok(console)
}

#[cfg(windows)]
pub fn probe(pid: u32) -> i32 {
	let Some(console) = imp::Attached::to(pid) else {
		return UNREACHABLE;
	};
	match console.screen().as_deref().map(prompt) {
		Some(Prompt::Empty | Prompt::Draft) => SENT,
		_ => UNRECOGNISED,
	}
}

#[cfg(windows)]
pub fn insert(pid: u32, erase: usize, text: &str, enter: bool) -> i32 {
	match imp::Attached::to(pid) {
		Some(console) if console.edit(erase, text, enter) => SENT,
		_ => UNREACHABLE,
	}
}

#[cfg(windows)]
pub fn enable(pid: u32) -> i32 {
	match checked(pid) {
		Ok(console) if console.type_text(REMOTE_CONTROL, true) => SENT,
		Ok(_) => UNREACHABLE,
		Err(code) => code,
	}
}

#[cfg(windows)]
pub fn disable(pid: u32) -> i32 {
	let console = match checked(pid) {
		Ok(console) => console,
		Err(code) => return code,
	};
	if !console.type_text(REMOTE_CONTROL, true) {
		return UNREACHABLE;
	}
	for _ in 0..20 {
		thread::sleep(Duration::from_millis(100));
		let choice = console.screen().as_deref().and_then(remote_panel_choice);
		if choice.as_deref() == Some("Continue") {
			for _ in 0..2 {
				console.press(0x26, 0);
				thread::sleep(Duration::from_millis(120));
			}
			if console.screen().as_deref().and_then(remote_panel_choice).as_deref() == Some("Disconnect this session") {
				return if console.press(0x0D, 13) { SENT } else { UNREACHABLE };
			}
			console.press(0x1B, 27);
			return UNRECOGNISED;
		}
	}
	console.press(0x1B, 27);
	UNRECOGNISED
}

pub const REMOTE_CONTROL: &str = "/remote-control";

pub fn run(arguments: &[String]) -> i32 {
	let pid = arguments.iter().position(|argument| argument == "--pid").and_then(|index| arguments.get(index + 1)).and_then(|pid| pid.parse().ok());
	let Some(pid) = pid else {
		return UNREACHABLE;
	};
	let text = arguments.iter().position(|argument| argument == "--text").and_then(|index| arguments.get(index + 1)).and_then(|encoded| base64::Engine::decode(&base64::engine::general_purpose::STANDARD, encoded).ok()).and_then(|bytes| String::from_utf8(bytes).ok());
	if let Some(text) = text {
		let erase = arguments.iter().position(|argument| argument == "--erase").and_then(|index| arguments.get(index + 1)).and_then(|count| count.parse().ok()).unwrap_or(0);
		insert(pid, erase, &text, arguments.iter().any(|argument| argument == "--enter"))
	} else if arguments.iter().any(|argument| argument == "--probe") {
		probe(pid)
	} else if arguments.iter().any(|argument| argument == "--off") {
		disable(pid)
	} else {
		enable(pid)
	}
}

#[cfg(not(windows))]
pub fn probe(_pid: u32) -> i32 {
	UNREACHABLE
}

#[cfg(not(windows))]
pub fn insert(_pid: u32, _erase: usize, _text: &str, _enter: bool) -> i32 {
	UNREACHABLE
}

#[cfg(not(windows))]
pub fn enable(_pid: u32) -> i32 {
	UNREACHABLE
}

#[cfg(not(windows))]
pub fn disable(_pid: u32) -> i32 {
	UNREACHABLE
}

#[cfg(all(test, windows))]
mod tests {
	use std::os::windows::process::CommandExt;
	use std::path::{Path, PathBuf};
	use std::process::{Child, Command, Stdio};
	use std::thread;
	use std::time::{Duration, Instant};

	use halo_core::undocumented::{prompt, registry_bridge, Prompt};
	use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
	use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};

	use super::{disable, enable, imp, insert, DRAFT, SENT};

	struct Session {
		host: Child,
		pid: u32,
		folder: PathBuf,
		_temporary: Option<tempfile::TempDir>,
	}

	impl Drop for Session {
		fn drop(&mut self) {
			let _ = Command::new("taskkill").args(["/PID", &self.pid.to_string(), "/F"]).creation_flags(0x0800_0000).status();
			let _ = self.host.kill();
			thread::sleep(Duration::from_millis(500));
			let _ = std::fs::remove_file(self.folder.join("settings.json"));
			let folder = self.folder.to_string_lossy().chars().map(|character| if character.is_ascii_alphanumeric() { character } else { '-' }).collect::<String>();
			for directory in crate::cli::config_dirs() {
				let _ = std::fs::remove_file(directory.join("sessions").join(format!("{}.json", self.pid)));
				let _ = std::fs::remove_dir_all(directory.join("projects").join(&folder));
			}
		}
	}

	fn child_named(parent: u32, name: &str) -> Option<u32> {
		let mut found = None;
		unsafe {
			let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
			if snapshot == INVALID_HANDLE_VALUE {
				return None;
			}
			let mut entry: PROCESSENTRY32W = std::mem::zeroed();
			entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
			if Process32FirstW(snapshot, &mut entry) != 0 {
				loop {
					let length = entry.szExeFile.iter().position(|unit| *unit == 0).unwrap_or(entry.szExeFile.len());
					if entry.th32ParentProcessID == parent && String::from_utf16_lossy(&entry.szExeFile[..length]).eq_ignore_ascii_case(name) {
						found = Some(entry.th32ProcessID);
						break;
					}
					if Process32NextW(snapshot, &mut entry) == 0 {
						break;
					}
				}
			}
			CloseHandle(snapshot);
		}
		found
	}

	fn start(claude: &Path) -> Session {
		let temporary = std::env::var("HALO_TEST_DIR").is_err().then(|| tempfile::tempdir().unwrap());
		let folder = temporary.as_ref().map(|temporary| temporary.path().to_path_buf()).unwrap_or_else(|| PathBuf::from(std::env::var("HALO_TEST_DIR").unwrap()));
		std::fs::create_dir_all(&folder).unwrap();
		std::fs::write(folder.join("settings.json"), "{}").unwrap();
		let mut command = Command::new(PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32").join("conhost.exe"));
		command.args(["--headless"]).arg(claude).args(["--settings", "settings.json", "--setting-sources", "project"]).current_dir(&folder).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(0x0000_0008);
		for (key, _) in std::env::vars() {
			if key.starts_with("CLAUDE") || key.starts_with("ANTHROPIC") {
				command.env_remove(key);
			}
		}
		let host = command.spawn().unwrap();
		let started = Instant::now();
		let pid = loop {
			if let Some(pid) = child_named(host.id(), "claude.exe") {
				break pid;
			}
			assert!(started.elapsed() < Duration::from_secs(20), "claude did not start");
			thread::sleep(Duration::from_millis(200));
		};
		let session = Session { host, pid, folder, _temporary: temporary };
		while imp::Attached::to(pid).and_then(|console| console.screen()).as_deref().map(prompt) != Some(Prompt::Empty) {
			assert!(started.elapsed() < Duration::from_secs(60), "the prompt never showed: HALO_TEST_DIR must be an empty folder Claude Code already trusts");
			thread::sleep(Duration::from_millis(500));
		}
		thread::sleep(Duration::from_secs(2));
		session
	}

	fn bridge(pid: u32) -> Option<bool> {
		crate::cli::config_dirs().iter().find_map(|directory| std::fs::read_to_string(directory.join("sessions").join(format!("{pid}.json"))).ok()).and_then(|text| serde_json::from_str(&text).ok()).as_ref().and_then(registry_bridge)
	}

	fn wait_bridge(pid: u32, wanted: bool) -> bool {
		let started = Instant::now();
		while started.elapsed() < Duration::from_secs(10) {
			if bridge(pid) == Some(wanted) {
				return true;
			}
			thread::sleep(Duration::from_millis(400));
		}
		false
	}

	#[test]
	#[ignore = "starts a disposable Claude Code session without a window, set HALO_CLAUDE to claude.exe and HALO_TEST_DIR to an empty trusted folder"]
	fn dictated_text_is_inserted_without_sending_and_blocks_remote_control() {
		let claude = PathBuf::from(std::env::var("HALO_CLAUDE").expect("HALO_CLAUDE"));
		let session = start(&claude);
		assert_eq!(insert(session.pid, 0, "hello draft", false), SENT);
		thread::sleep(Duration::from_secs(1));
		assert_eq!(enable(session.pid), DRAFT);
		thread::sleep(Duration::from_secs(2));
		let screen = imp::Attached::to(session.pid).and_then(|console| console.screen()).unwrap();
		assert!(screen.contains("hello draft"));
		assert!(!screen.contains("/remote-control"));
		assert_eq!(bridge(session.pid), Some(false));
		assert_eq!(insert(session.pid, "hello draft".len(), "", false), SENT);
		thread::sleep(Duration::from_secs(6));
		assert_eq!(enable(session.pid), SENT);
		assert!(wait_bridge(session.pid, true));
		thread::sleep(Duration::from_secs(6));
		assert_eq!(disable(session.pid), SENT);
		assert!(wait_bridge(session.pid, false));
	}
}