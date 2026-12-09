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
	use std::path::PathBuf;
	use std::process::Stdio;
	use std::time::Duration;

	pub struct Process(i32);

	pub fn attach_parent_console() {}

	pub fn local_stamp() -> String {
		super::command("date").arg("+%Y%m%d-%H%M%S").stderr(Stdio::null()).output().ok().map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned()).filter(|stamp| stamp.len() == 15).unwrap_or_else(|| halo_core::time::now_ms().to_string())
	}

	fn entry(name: &str) -> PathBuf {
		let home = halo_core::wire::home_dir();
		let slug: String = name.chars().map(|character| if character.is_ascii_alphanumeric() { character.to_ascii_lowercase() } else { '-' }).collect();
		if cfg!(target_os = "macos") {
			home.join("Library").join("LaunchAgents").join(format!("dev.claudehalo.{slug}.plist"))
		} else {
			let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|path| path.is_absolute()).unwrap_or_else(|| home.join(".config"));
			config.join("autostart").join(format!("{slug}.desktop"))
		}
	}

	fn escape(text: &str) -> String {
		text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
	}

	fn program(command: &str) -> String {
		command.trim().trim_matches('"').to_owned()
	}

	pub fn startup_command(name: &str) -> Option<String> {
		let text = std::fs::read_to_string(entry(name)).ok()?;
		if cfg!(target_os = "macos") {
			let start = text.find("<array>")?;
			let value = text[start..].split("<string>").nth(1)?.split("</string>").next()?;
			Some(format!("\"{}\"", value.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")))
		} else {
			text.lines().find_map(|line| line.strip_prefix("Exec=")).map(str::to_owned)
		}
	}

	pub fn set_startup(name: &str, command: Option<&str>) -> bool {
		let path = entry(name);
		let Some(command) = command else {
			return std::fs::remove_file(&path).is_ok() || !path.exists();
		};
		let text = if cfg!(target_os = "macos") {
			let label = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
			format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n\t<key>Label</key>\n\t<string>{label}</string>\n\t<key>ProgramArguments</key>\n\t<array>\n\t\t<string>{}</string>\n\t</array>\n\t<key>RunAtLoad</key>\n\t<true/>\n\t<key>ProcessType</key>\n\t<string>Interactive</string>\n</dict>\n</plist>\n", escape(&program(command)))
		} else {
			format!("[Desktop Entry]\nType=Application\nName={name}\nExec={command}\nX-GNOME-Autostart-enabled=true\nNoDisplay=true\n")
		};
		path.parent().is_some_and(|parent| std::fs::create_dir_all(parent).is_ok()) && std::fs::write(&path, text).is_ok()
	}

	pub fn system_languages() -> Vec<String> {
		let mut languages: Vec<String> = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|name| std::env::var(name).ok()).map(|value| value.split('.').next().unwrap_or("").replace('_', "-")).filter(|value| !value.is_empty() && value != "C" && value != "POSIX").collect();
		if cfg!(target_os = "macos") {
			if let Ok(output) = super::command("defaults").args(["read", "-g", "AppleLanguages"]).stderr(Stdio::null()).output() {
				let listed = String::from_utf8_lossy(&output.stdout).lines().map(|line| line.trim().trim_end_matches(',').trim_matches('"').to_owned()).filter(|line| !line.is_empty() && line != "(" && line != ")").collect::<Vec<_>>();
				languages.splice(0..0, listed);
			}
		}
		languages
	}

	fn alive(pid: i32) -> bool {
		pid > 0 && (unsafe { libc::kill(pid, 0) } == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
	}

	pub fn open(pid: u32, _created: Option<u64>) -> Option<Process> {
		let pid = i32::try_from(pid).ok()?;
		alive(pid).then_some(Process(pid))
	}

	pub fn wait(process: &Process) {
		while alive(process.0) {
			std::thread::sleep(Duration::from_secs(2));
		}
	}
}

pub use imp::{attach_parent_console, local_stamp, set_startup, startup_command, system_languages};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), expect(dead_code, reason = "packages only exist on Linux"))]
pub enum Package {
	Deb,
	Rpm,
}

pub fn appimage() -> Option<std::path::PathBuf> {
	if !cfg!(target_os = "linux") {
		return None;
	}
	std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).filter(|path| path.is_absolute() && path.is_file())
}

#[cfg(target_os = "linux")]
pub fn package() -> Option<Package> {
	match tauri::utils::platform::bundle_type() {
		Some(tauri::utils::config::BundleType::Deb) => Some(Package::Deb),
		Some(tauri::utils::config::BundleType::Rpm) => Some(Package::Rpm),
		_ => None,
	}
}

#[cfg(not(target_os = "linux"))]
pub fn package() -> Option<Package> {
	None
}

#[cfg(target_os = "linux")]
pub fn package_removal() -> Option<[&'static str; 3]> {
	match package()? {
		Package::Deb => Some(["/usr/bin/dpkg", "--remove", "claude-halo"]),
		Package::Rpm => Some(["/usr/bin/rpm", "-e", "claude-halo"]),
	}
}

pub fn program() -> std::path::PathBuf {
	appimage().or_else(|| std::env::current_exe().ok()).unwrap_or_else(crate::cli::installed_exe)
}

pub fn prepare_display() {
	if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some() && std::env::var_os("DISPLAY").is_some() && std::env::var_os("GDK_BACKEND").is_none() {
		std::env::set_var("GDK_BACKEND", "x11");
	}
}

pub fn wayland() -> bool {
	cfg!(target_os = "linux") && (std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var("XDG_SESSION_TYPE").is_ok_and(|session| session == "wayland"))
}

#[cfg(windows)]
#[allow(clippy::disallowed_methods)]
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
	use std::os::windows::process::CommandExt;
	let mut command = std::process::Command::new(program);
	command.creation_flags(0x0800_0000);
	command
}

#[cfg(not(windows))]
#[allow(clippy::disallowed_methods)]
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
	std::process::Command::new(program)
}

#[allow(clippy::disallowed_methods)]
pub fn window_command(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
	std::process::Command::new(program)
}

#[cfg(windows)]
pub fn kill_tree(pid: u32) {
	let _ = command("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).status();
}

#[cfg(not(windows))]
pub fn kill_tree(pid: u32) {
	if let Ok(pid) = i32::try_from(pid) {
		unsafe {
			libc::kill(-pid, libc::SIGKILL);
			libc::kill(pid, libc::SIGKILL);
		}
	}
}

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

#[cfg(test)]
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