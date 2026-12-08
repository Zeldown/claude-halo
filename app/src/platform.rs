use std::thread;

#[cfg(windows)]
mod imp {
	use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, WAIT_OBJECT_0};
	use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
	use windows_sys::Win32::System::SystemInformation::GetLocalTime;
	use windows_sys::Win32::System::Registry::{RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ};
	use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
	use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, WaitForSingleObject, INFINITE, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE};

	pub struct Process(HANDLE);

	unsafe impl Send for Process {}

	impl Drop for Process {
		fn drop(&mut self) {
			unsafe {
				CloseHandle(self.0);
			}
		}
	}

	pub fn attach_parent_console() {
		unsafe {
			AttachConsole(ATTACH_PARENT_PROCESS);
		}
	}

	const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

	fn wide(text: &str) -> Vec<u16> {
		text.encode_utf16().chain(std::iter::once(0)).collect()
	}

	fn run_key(access: u32) -> Option<HKEY> {
		let mut key: HKEY = std::ptr::null_mut();
		let path = wide(RUN_KEY);
		(unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, access, &mut key) } == 0).then_some(key)
	}

	pub fn startup_command(name: &str) -> Option<String> {
		let key = run_key(KEY_QUERY_VALUE)?;
		let value = wide(name);
		let mut buffer = vec![0u16; 2048];
		let mut size = (buffer.len() * 2) as u32;
		let status = unsafe { RegQueryValueExW(key, value.as_ptr(), std::ptr::null(), std::ptr::null_mut(), buffer.as_mut_ptr() as *mut u8, &mut size) };
		unsafe {
			RegCloseKey(key);
		}
		if status != 0 {
			return None;
		}
		let length = (size as usize / 2).saturating_sub(1);
		Some(String::from_utf16_lossy(&buffer[..length]))
	}

	fn writable_run_key() -> Option<HKEY> {
		let mut key: HKEY = std::ptr::null_mut();
		let path = wide(RUN_KEY);
		(unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, std::ptr::null(), REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, std::ptr::null(), &mut key, std::ptr::null_mut()) } == 0).then_some(key)
	}

	pub fn set_startup(name: &str, command: Option<&str>) -> bool {
		let Some(key) = writable_run_key() else {
			return false;
		};
		let value = wide(name);
		let status = match command {
			Some(command) => {
				let data = wide(command);
				unsafe { RegSetValueExW(key, value.as_ptr(), 0, REG_SZ, data.as_ptr() as *const u8, (data.len() * 2) as u32) }
			}
			None => unsafe { RegDeleteValueW(key, value.as_ptr()) },
		};
		unsafe {
			RegCloseKey(key);
		}
		status == 0 || command.is_none() && status == 2
	}

	pub fn local_stamp() -> String {
		let mut time: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
		unsafe {
			GetLocalTime(&mut time);
		}
		format!("{:04}{:02}{:02}-{:02}{:02}{:02}", time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond)
	}

	pub fn system_languages() -> Vec<String> {
		let mut buffer = [0u16; 85];
		let length = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
		if length <= 1 {
			return Vec::new();
		}
		vec![String::from_utf16_lossy(&buffer[..length as usize - 1])]
	}

	pub fn open(pid: u32, created: Option<u64>) -> Option<Process> {
		let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
		if handle.is_null() {
			return None;
		}
		let process = Process(handle);
		if let Some(expected) = created {
			let mut creation = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
			let mut exit = creation;
			let mut kernel = creation;
			let mut user = creation;
			let ok = unsafe { GetProcessTimes(process.0, &mut creation, &mut exit, &mut kernel, &mut user) };
			let actual = ((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64;
			if ok == 0 || actual.abs_diff(expected) > 10_000_000 {
				return None;
			}
		}
		if unsafe { WaitForSingleObject(process.0, 0) } == WAIT_OBJECT_0 {
			return None;
		}
		Some(process)
	}

	pub fn wait(process: &Process) {
		unsafe {
			WaitForSingleObject(process.0, INFINITE);
		}
	}
}

#[cfg(not(windows))]
mod imp {
	pub struct Process(u32);

	pub fn attach_parent_console() {}

	pub fn local_stamp() -> String {
		halo_core::time::now_ms().to_string()
	}

	pub fn startup_command(_name: &str) -> Option<String> {
		None
	}

	pub fn set_startup(_name: &str, _command: Option<&str>) -> bool {
		false
	}

	pub fn system_languages() -> Vec<String> {
		["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|name| std::env::var(name).ok()).map(|value| value.split('.').next().unwrap_or("").to_owned()).filter(|value| !value.is_empty()).collect()
	}

	pub fn open(pid: u32, _created: Option<u64>) -> Option<Process> {
		std::path::Path::new(&format!("/proc/{pid}")).exists().then_some(Process(pid))
	}

	pub fn wait(process: &Process) {
		while std::path::Path::new(&format!("/proc/{}", process.0)).exists() {
			std::thread::sleep(std::time::Duration::from_secs(5));
		}
	}
}

pub use imp::{attach_parent_console, local_stamp, set_startup, startup_command, system_languages};

pub fn is_alive(pid: u32, created: Option<u64>) -> bool {
	imp::open(pid, created).is_some()
}

pub fn watch_exit(pid: u32, created: Option<u64>, on_exit: impl FnOnce() + Send + 'static) -> bool {
	let Some(process) = imp::open(pid, created) else {
		return false;
	};
	thread::Builder::new()
		.name(format!("halo-pid-{pid}"))
		.spawn(move || {
			imp::wait(&process);
			on_exit();
		})
		.is_ok()
}

#[cfg(all(test, windows))]
mod tests {
	use super::{set_startup, startup_command};

	#[test]
	fn startup_entries_are_written_read_and_removed() {
		let name = format!("ClaudeHaloTest{}", std::process::id());
		assert!(set_startup(&name, Some(r#""C:/Tools/claude-halo.exe""#)));
		assert_eq!(startup_command(&name).as_deref(), Some(r#""C:/Tools/claude-halo.exe""#));
		assert!(set_startup(&name, None));
		assert_eq!(startup_command(&name), None);
		assert!(set_startup(&name, None));
	}
}