use std::thread;

#[cfg(windows)]
mod imp {
	use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, WAIT_OBJECT_0};
	use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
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

pub use imp::{attach_parent_console, system_languages};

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