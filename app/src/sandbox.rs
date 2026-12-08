use std::fs::File;
use std::io;
use std::path::Path;

#[cfg_attr(not(windows), expect(dead_code, reason = "no sandbox reads the limits outside Windows yet"))]
pub struct Limits {
	pub memory_mb: u32,
	pub cpu_percent: u32,
	pub internet: bool,
}

pub struct Child {
	pub stdin: File,
	pub stdout: File,
	pub stderr: File,
	inner: imp::Handle,
}

impl Child {
	pub fn kill(&self) {
		imp::kill(&self.inner);
	}

	pub fn wait(&self) -> Option<u32> {
		imp::wait(&self.inner)
	}
}

pub fn delete_profile(name: &str) {
	imp::delete_profile(name);
}

pub fn spawn(name: &str, exe: &Path, args: &[String], read_dir: &Path, write_dir: &Path, environment: &[(String, String)], limits: &Limits) -> io::Result<Child> {
	imp::spawn(name, exe, args, read_dir, write_dir, environment, limits)
}

#[cfg(windows)]
mod imp {
	use std::ffi::c_void;
	use std::fs::File;
	use std::io;
	use std::mem::{size_of, zeroed};
	use std::os::windows::io::FromRawHandle;
	use std::path::Path;
	use std::ptr::{null, null_mut};

	use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, SetHandleInformation, GENERIC_ALL, GENERIC_EXECUTE, GENERIC_READ, HANDLE, HANDLE_FLAG_INHERIT, WAIT_OBJECT_0};
	use windows_sys::Win32::Security::Authorization::{
		GetNamedSecurityInfoW, SetEntriesInAclW, SetNamedSecurityInfoW, EXPLICIT_ACCESS_W, GRANT_ACCESS, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, TRUSTEE_IS_SID, TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W,
	};
	use windows_sys::Win32::Security::Isolation::{CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName};
	use windows_sys::Win32::Security::{
		CreateWellKnownSid, FreeSid, WinCapabilityInternetClientSid, ACL, DACL_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SECURITY_MAX_SID_SIZE, SID_AND_ATTRIBUTES, SUB_CONTAINERS_AND_OBJECTS_INHERIT,
	};
	use windows_sys::Win32::System::JobObjects::{
		AssignProcessToJobObject, CreateJobObjectW, JobObjectCpuRateControlInformation, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_CPU_RATE_CONTROL_INFORMATION,
		JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE, JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
		JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
	};
	use windows_sys::Win32::System::Pipes::CreatePipe;
	use windows_sys::Win32::System::SystemServices::SE_GROUP_ENABLED;
	use windows_sys::Win32::System::Threading::{
		CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess, InitializeProcThreadAttributeList, ResumeThread, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
		CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT, INFINITE, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
		PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, STARTF_USESTDHANDLES, STARTUPINFOEXW,
	};

	use super::{Child, Limits};

	pub struct Handle {
		process: HANDLE,
		job: HANDLE,
	}

	unsafe impl Send for Handle {}
	unsafe impl Sync for Handle {}

	impl Drop for Handle {
		fn drop(&mut self) {
			unsafe {
				CloseHandle(self.process);
				CloseHandle(self.job);
			}
		}
	}

	const SAFE_VARIABLES: [&str; 19] = [
		"SystemRoot",
		"SystemDrive",
		"windir",
		"ComSpec",
		"PATHEXT",
		"OS",
		"NUMBER_OF_PROCESSORS",
		"PROCESSOR_ARCHITECTURE",
		"PROCESSOR_IDENTIFIER",
		"USERPROFILE",
		"LOCALAPPDATA",
		"APPDATA",
		"HOMEDRIVE",
		"HOMEPATH",
		"USERNAME",
		"PUBLIC",
		"ProgramData",
		"ProgramFiles",
		"CommonProgramFiles",
	];

	fn wide(text: &str) -> Vec<u16> {
		text.encode_utf16().chain(std::iter::once(0)).collect()
	}

	fn last_error() -> io::Error {
		io::Error::last_os_error()
	}

	fn container_sid(name: &str) -> io::Result<PSID> {
		let name = wide(name);
		let mut sid: PSID = null_mut();
		let created = unsafe { CreateAppContainerProfile(name.as_ptr(), name.as_ptr(), name.as_ptr(), null(), 0, &mut sid) };
		if created >= 0 {
			return Ok(sid);
		}
		let derived = unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid) };
		if derived >= 0 {
			Ok(sid)
		} else {
			Err(io::Error::from_raw_os_error(derived & 0xFFFF))
		}
	}

	fn grant(path: &Path, sid: PSID, access: u32) -> io::Result<()> {
		let name = wide(&path.display().to_string());
		let mut dacl: *mut ACL = null_mut();
		let mut descriptor: *mut c_void = null_mut();
		let status = unsafe { GetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), &mut dacl, null_mut(), &mut descriptor) };
		if status != 0 {
			return Err(io::Error::from_raw_os_error(status as i32));
		}
		let entry = EXPLICIT_ACCESS_W {
			grfAccessPermissions: access,
			grfAccessMode: GRANT_ACCESS,
			grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
			Trustee: TRUSTEE_W {
				pMultipleTrustee: null_mut(),
				MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
				TrusteeForm: TRUSTEE_IS_SID,
				TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
				ptstrName: sid as *mut u16,
			},
		};
		let mut updated: *mut ACL = null_mut();
		let status = unsafe { SetEntriesInAclW(1, &entry, dacl, &mut updated) };
		if status == 0 {
			let status = unsafe { SetNamedSecurityInfoW(name.as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, null_mut(), null_mut(), updated, null()) };
			unsafe {
				LocalFree(updated as *mut c_void);
				LocalFree(descriptor);
			}
			if status != 0 {
				return Err(io::Error::from_raw_os_error(status as i32));
			}
			return Ok(());
		}
		unsafe {
			LocalFree(descriptor);
		}
		Err(io::Error::from_raw_os_error(status as i32))
	}

	fn pipe(child_reads: bool) -> io::Result<(HANDLE, HANDLE)> {
		let attributes = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: null_mut(), bInheritHandle: 1 };
		let mut read: HANDLE = null_mut();
		let mut write: HANDLE = null_mut();
		if unsafe { CreatePipe(&mut read, &mut write, &attributes, 0) } == 0 {
			return Err(last_error());
		}
		let (child, parent) = if child_reads { (read, write) } else { (write, read) };
		unsafe {
			SetHandleInformation(parent, HANDLE_FLAG_INHERIT, 0);
		}
		Ok((child, parent))
	}

	fn job(limits: &Limits) -> io::Result<HANDLE> {
		let job = unsafe { CreateJobObjectW(null(), null()) };
		if job.is_null() {
			return Err(last_error());
		}
		let mut extended: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
		extended.BasicLimitInformation.LimitFlags =
			JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
		extended.BasicLimitInformation.ActiveProcessLimit = 1;
		extended.ProcessMemoryLimit = limits.memory_mb as usize * 1024 * 1024;
		let mut rate: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION = unsafe { zeroed() };
		rate.ControlFlags = JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
		rate.Anonymous.CpuRate = limits.cpu_percent.clamp(1, 100) * 100;
		unsafe {
			if SetInformationJobObject(job, JobObjectExtendedLimitInformation, &extended as *const _ as *const c_void, size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32) == 0
				|| SetInformationJobObject(job, JobObjectCpuRateControlInformation, &rate as *const _ as *const c_void, size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32) == 0
			{
				let error = last_error();
				CloseHandle(job);
				return Err(error);
			}
		}
		Ok(job)
	}

	fn quote(argument: &str) -> String {
		if !argument.is_empty() && !argument.contains([' ', '\t', '"']) {
			return argument.to_owned();
		}
		format!("\"{}\"", argument.replace('"', "\\\""))
	}

	pub fn spawn(name: &str, exe: &Path, args: &[String], read_dir: &Path, write_dir: &Path, environment: &[(String, String)], limits: &Limits) -> io::Result<Child> {
		let sid = container_sid(name)?;
		let result = (|| {
			grant(read_dir, sid, GENERIC_READ | GENERIC_EXECUTE)?;
			grant(write_dir, sid, GENERIC_ALL)?;
			let (child_in, parent_in) = pipe(true)?;
			let (child_out, parent_out) = pipe(false)?;
			let (child_err, parent_err) = pipe(false)?;
			let job = job(limits)?;
			let mut internet = [0u8; SECURITY_MAX_SID_SIZE as usize];
			let mut internet_size = SECURITY_MAX_SID_SIZE;
			let mut granted = SID_AND_ATTRIBUTES { Sid: internet.as_mut_ptr() as PSID, Attributes: SE_GROUP_ENABLED as u32 };
			if limits.internet && unsafe { CreateWellKnownSid(WinCapabilityInternetClientSid, null_mut(), granted.Sid, &mut internet_size) } == 0 {
				return Err(last_error());
			}
			let mut capabilities = SECURITY_CAPABILITIES { AppContainerSid: sid, Capabilities: if limits.internet { &mut granted } else { null_mut() }, CapabilityCount: u32::from(limits.internet), Reserved: 0 };
			let handles = [child_in, child_out, child_err];
			let mut size = 0usize;
			unsafe {
				InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut size);
			}
			let mut buffer = vec![0u8; size];
			let list = buffer.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
			unsafe {
				if InitializeProcThreadAttributeList(list, 2, 0, &mut size) == 0
					|| UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize, &mut capabilities as *mut _ as *const c_void, size_of::<SECURITY_CAPABILITIES>(), null_mut(), null())
						== 0 || UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize, handles.as_ptr() as *const c_void, size_of::<[HANDLE; 3]>(), null_mut(), null()) == 0
				{
					return Err(last_error());
				}
			}
			let mut startup: STARTUPINFOEXW = unsafe { zeroed() };
			startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
			startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
			startup.StartupInfo.hStdInput = child_in;
			startup.StartupInfo.hStdOutput = child_out;
			startup.StartupInfo.hStdError = child_err;
			startup.lpAttributeList = list;
			let mut command = std::iter::once(quote(&exe.display().to_string().replace('/', "\\"))).chain(args.iter().map(|argument| quote(argument))).collect::<Vec<_>>().join(" ");
			command.push('\0');
			let mut command: Vec<u16> = command.encode_utf16().collect();
			let mut variables: Vec<(String, String)> = SAFE_VARIABLES.iter().filter_map(|name| std::env::var(name).ok().map(|value| ((*name).to_owned(), value))).collect();
			let system = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_owned());
			variables.push(("PATH".to_owned(), format!("{system}\\System32;{system}")));
			variables.push(("TEMP".to_owned(), write_dir.display().to_string()));
			variables.push(("TMP".to_owned(), write_dir.display().to_string()));
			for (key, value) in environment {
				variables.retain(|(name, _)| !name.eq_ignore_ascii_case(key));
				variables.push((key.clone(), value.clone()));
			}
			variables.sort_by_key(|(name, _)| name.to_uppercase());
			let mut block: Vec<u16> = Vec::new();
			for (key, value) in &variables {
				block.extend(format!("{key}={value}").encode_utf16());
				block.push(0);
			}
			block.push(0);
			let application = wide(&exe.display().to_string());
			let directory = wide(&read_dir.display().to_string());
			let mut information: PROCESS_INFORMATION = unsafe { zeroed() };
			let created = unsafe {
				CreateProcessW(
					application.as_ptr(),
					command.as_mut_ptr(),
					null(),
					null(),
					1,
					EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
					block.as_ptr() as *const c_void,
					directory.as_ptr(),
					&startup.StartupInfo,
					&mut information,
				)
			};
			let error = last_error();
			unsafe {
				DeleteProcThreadAttributeList(list);
				CloseHandle(child_in);
				CloseHandle(child_out);
				CloseHandle(child_err);
			}
			if created == 0 {
				unsafe {
					CloseHandle(parent_in);
					CloseHandle(parent_out);
					CloseHandle(parent_err);
					CloseHandle(job);
				}
				return Err(error);
			}
			unsafe {
				if AssignProcessToJobObject(job, information.hProcess) == 0 {
					let error = last_error();
					TerminateProcess(information.hProcess, 1);
					CloseHandle(information.hThread);
					CloseHandle(information.hProcess);
					CloseHandle(job);
					return Err(error);
				}
				ResumeThread(information.hThread);
				CloseHandle(information.hThread);
			}
			Ok(Child {
				stdin: unsafe { File::from_raw_handle(parent_in) },
				stdout: unsafe { File::from_raw_handle(parent_out) },
				stderr: unsafe { File::from_raw_handle(parent_err) },
				inner: Handle { process: information.hProcess, job },
			})
		})();
		unsafe {
			FreeSid(sid);
		}
		result
	}

	pub fn kill(handle: &Handle) {
		unsafe {
			TerminateProcess(handle.process, 1);
		}
	}

	pub fn delete_profile(name: &str) {
		let name = wide(name);
		unsafe {
			DeleteAppContainerProfile(name.as_ptr());
		}
	}

	pub fn wait(handle: &Handle) -> Option<u32> {
		let mut code = 0;
		unsafe {
			if WaitForSingleObject(handle.process, INFINITE) != WAIT_OBJECT_0 || GetExitCodeProcess(handle.process, &mut code) == 0 {
				return None;
			}
		}
		Some(code)
	}
}

#[cfg(not(windows))]
mod imp {
	use std::io;
	use std::path::Path;

	use super::{Child, Limits};

	pub struct Handle;

	pub fn spawn(_name: &str, _exe: &Path, _args: &[String], _read_dir: &Path, _write_dir: &Path, _environment: &[(String, String)], _limits: &Limits) -> io::Result<Child> {
		Err(io::Error::new(io::ErrorKind::Unsupported, "sandbox"))
	}

	pub fn kill(_handle: &Handle) {}

	pub fn delete_profile(_name: &str) {}

	pub fn wait(_handle: &Handle) -> Option<u32> {
		None
	}
}

#[cfg(all(test, windows))]
mod tests {
	use std::fs;
	use std::io::Read;
	use std::path::Path;

	use super::{delete_profile, spawn, Limits};

	static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

	struct Profile(String);

	impl Drop for Profile {
		fn drop(&mut self) {
			delete_profile(&self.0);
		}
	}

	fn run(arguments: &[&str], read: &Path, write: &Path) -> (String, String) {
		execute("C:/Windows/System32/cmd.exe", arguments, read, write)
	}

	fn execute(exe: &str, arguments: &[&str], read: &Path, write: &Path) -> (String, String) {
		execute_with(exe, arguments, read, write, false)
	}

	fn execute_with(exe: &str, arguments: &[&str], read: &Path, write: &Path, internet: bool) -> (String, String) {
		let profile = Profile(format!("ClaudeHalo.Test.{}.{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)));
		let child = spawn(
			&profile.0,
			Path::new(exe),
			&arguments.iter().map(|argument| (*argument).to_owned()).collect::<Vec<_>>(),
			read,
			write,
			&[("SystemRoot".to_owned(), "C:/Windows".to_owned())],
			&Limits { memory_mb: 64, cpu_percent: 10, internet },
		)
		.expect("sandbox spawn");
		let mut stdout = Vec::new();
		let mut stderr = Vec::new();
		let mut output = &child.stdout;
		let mut errors = &child.stderr;
		output.read_to_end(&mut stdout).unwrap();
		errors.read_to_end(&mut stderr).unwrap();
		child.wait();
		(String::from_utf8_lossy(&stdout).into_owned(), String::from_utf8_lossy(&stderr).into_owned())
	}

	#[test]
	fn a_sandboxed_process_reads_only_what_it_was_given() {
		let granted = tempfile::tempdir().unwrap();
		let data = tempfile::tempdir().unwrap();
		let secret = tempfile::tempdir().unwrap();
		fs::write(granted.path().join("visible.txt"), "visible").unwrap();
		fs::write(secret.path().join("secret.txt"), "secret").unwrap();
		let (visible, _error) = run(&["/d", "/c", "type", &granted.path().join("visible.txt").display().to_string()], granted.path(), data.path());
		assert_eq!(visible.trim(), "visible", "{_error}");
		let (hidden, error) = run(&["/d", "/c", "type", &secret.path().join("secret.txt").display().to_string()], granted.path(), data.path());
		assert!(!hidden.contains("secret"));
		assert!(!error.is_empty());
	}

	#[test]
	fn a_sandboxed_process_writes_only_in_its_data_folder() {
		let granted = tempfile::tempdir().unwrap();
		let data = tempfile::tempdir().unwrap();
		run(&["/d", "/c", "echo", "ok", ">", &data.path().join("out.txt").display().to_string()], granted.path(), data.path());
		assert!(data.path().join("out.txt").exists());
		run(&["/d", "/c", "echo", "ok", ">", &granted.path().join("out.txt").display().to_string()], granted.path(), data.path());
		assert!(!granted.path().join("out.txt").exists());
	}

	#[test]
	fn a_sandboxed_process_has_no_network() {
		let granted = tempfile::tempdir().unwrap();
		let data = tempfile::tempdir().unwrap();
		let (output, _) = execute("C:/Windows/System32/curl.exe", &["-s", "-o", "NUL", "-w", "%{http_code}", "--max-time", "5", "https://example.com"], granted.path(), data.path());
		assert_ne!(output.trim(), "200");
	}
	#[test]
	fn a_sandboxed_process_with_internet_reaches_the_web() {
		let granted = tempfile::tempdir().unwrap();
		let data = tempfile::tempdir().unwrap();
		let (output, error) = execute_with("C:/Windows/System32/curl.exe", &["-s", "-o", "NUL", "-w", "%{http_code}", "--max-time", "15", "https://example.com"], granted.path(), data.path(), true);
		assert_eq!(output.trim(), "200", "{error}");
	}
}