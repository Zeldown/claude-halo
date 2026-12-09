use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeEvent {
	Hotkey,
	DisplayChanged,
	Resumed,
	Foreground,
	AnswerKey(u8),
	Peek,
	Launcher,
	Dictate,
	Read,
	Escape,
}

static SINK: OnceLock<Box<dyn Fn(NativeEvent) + Send + Sync>> = OnceLock::new();

fn emit(event: NativeEvent) {
	if let Some(sink) = SINK.get() {
		sink(event);
	}
}

#[cfg(windows)]
mod imp {
	use std::ffi::c_void;
	use std::ptr::null_mut;
	use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
	use std::sync::OnceLock;

	use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
	use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
	use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND};
	use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, CreateRoundRectRgn, GetMonitorInfoW, MonitorFromWindow, SetWindowRgn, MONITORINFO, MONITOR_DEFAULTTONEAREST};
	use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
	use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
	use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE};
	use windows_sys::Win32::System::Threading::{AttachThreadInput, CreateMutexW, GetCurrentThreadId};
	use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
	use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyboardLayout, RegisterHotKey, ToUnicodeEx, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_MENU, VK_RETURN, VK_RMENU, VK_SPACE};
	use windows_sys::Win32::UI::Shell::ShellExecuteW;
	use windows_sys::Win32::UI::Shell::{DefSubclassProc, SHQueryUserNotificationState, SetWindowSubclass, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
	use windows_sys::Win32::UI::WindowsAndMessaging::{
		BringWindowToTop, SetWindowPos, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, EnumWindows, GetCursorPos, IsZoomed, MB_ICONASTERISK, GetClassNameW, GetForegroundWindow, GetWindow, IsIconic, IsWindow, IsWindowVisible, SetForegroundWindow, GW_OWNER, SW_RESTORE, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, SetWindowLongPtrW, ShowWindow, EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND,
		EVENT_SYSTEM_MOVESIZEEND, GWL_EXSTYLE, OBJID_WINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_ACTIVATE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_HOTKEY, WM_NCACTIVATE, WM_POWERBROADCAST, WM_SETTINGCHANGE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
	};

	use halo_core::dictation::Press;

	use super::{emit, NativeEvent};

	const SUBCLASS_ID: usize = 0x4841_4c4f;
	const HOTKEY_ID: i32 = 0x4841;
	const ANSWER_BASE: i32 = 0x4900;
	const LAUNCHER_ID: i32 = 0x4842;
	const DICTATE_ID: i32 = 0x4843;
	const READ_ID: i32 = 0x4844;
	const ESCAPE_ID: i32 = 0x4845;
	const PBT_APMRESUMEAUTOMATIC: usize = 0x12;
	const MONITORINFOF_PRIMARY: u32 = 1;

	static WATCHED: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
	static PREVIOUS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
	static DICTATE_KEY: AtomicU32 = AtomicU32::new(0x44);
	static DICTATE_MODIFIERS: AtomicU32 = AtomicU32::new(MOD_CONTROL | MOD_ALT);
	static READ_KEY: AtomicU32 = AtomicU32::new(0x4C);
	static READ_MODIFIERS: AtomicU32 = AtomicU32::new(MOD_CONTROL | MOD_ALT);
	static JOB: OnceLock<usize> = OnceLock::new();

	fn wide(text: &str) -> Vec<u16> {
		text.encode_utf16().chain(std::iter::once(0)).collect()
	}

	pub fn single_instance() -> bool {
		let name = wide("Local\\ClaudeHalo.Instance");
		let handle = unsafe { CreateMutexW(null_mut(), 0, name.as_ptr()) };
		if handle.is_null() {
			return false;
		}
		if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
			unsafe { CloseHandle(handle) };
			return false;
		}
		true
	}

	unsafe extern "system" fn subclass(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
		match message {
			WM_HOTKEY if wparam == HOTKEY_ID as usize => emit(NativeEvent::Hotkey),
			WM_HOTKEY if wparam == LAUNCHER_ID as usize => emit(NativeEvent::Launcher),
			WM_HOTKEY if wparam == DICTATE_ID as usize && deliberate(&DICTATE_KEY, &DICTATE_MODIFIERS) => emit(NativeEvent::Dictate),
			WM_HOTKEY if wparam == READ_ID as usize && deliberate(&READ_KEY, &READ_MODIFIERS) => emit(NativeEvent::Read),
			WM_HOTKEY if wparam == ESCAPE_ID as usize => emit(NativeEvent::Escape),
			WM_HOTKEY if (ANSWER_BASE..=ANSWER_BASE + 10).contains(&(wparam as i32)) => emit(NativeEvent::AnswerKey((wparam as i32 - ANSWER_BASE) as u8)),
			WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => emit(NativeEvent::DisplayChanged),
			WM_POWERBROADCAST if wparam == PBT_APMRESUMEAUTOMATIC => emit(NativeEvent::Resumed),
			WM_ACTIVATE => frameless(hwnd),
			WM_NCACTIVATE => {
				frameless(hwnd);
				return unsafe { DefSubclassProc(hwnd, message, wparam, -1) };
			}
			_ => {}
		}
		unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
	}

	fn down(key: u16) -> bool {
		unsafe { GetAsyncKeyState(i32::from(key)) as u16 & 0x8000 != 0 }
	}

	fn alt_graph() -> bool {
		let mut process = 0;
		let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), &mut process)) };
		let mut state = [0u8; 256];
		for key in [VK_CONTROL, VK_MENU, VK_LCONTROL, VK_RMENU] {
			state[key as usize] = 0x80;
		}
		let mut buffer = [0u16; 8];
		(0x30u32..=0x5A).chain(0xBA..=0xE2).any(|key| unsafe { ToUnicodeEx(key, 0, state.as_ptr(), buffer.as_mut_ptr(), buffer.len() as i32, 4, layout) } != 0 && buffer[0] >= 0x20)
	}

	fn deliberate(key: &AtomicU32, modifiers: &AtomicU32) -> bool {
		let ctrl_alt = modifiers.load(Ordering::SeqCst) & (MOD_CONTROL | MOD_ALT) == MOD_CONTROL | MOD_ALT;
		let right_alt = down(VK_RMENU);
		let left_alt = down(VK_LMENU);
		Press { key_down: down(key.load(Ordering::SeqCst) as u16), ctrl_alt, left_alt, right_alt, alt_graph: ctrl_alt && right_alt && !left_alt && alt_graph() }.deliberate()
	}

	unsafe extern "system" fn foreground(_hook: HWINEVENTHOOK, event: u32, _hwnd: HWND, _object: i32, _child: i32, _thread: u32, _time: u32) {
		if event == EVENT_SYSTEM_FOREGROUND {
			watch_foreground();
		}
		emit(NativeEvent::Foreground);
	}

	unsafe extern "system" fn moved(_hook: HWINEVENTHOOK, _event: u32, hwnd: HWND, object: i32, child: i32, _thread: u32, _time: u32) {
		if object == OBJID_WINDOW && child == 0 && std::ptr::eq(hwnd, unsafe { GetForegroundWindow() }) {
			emit(NativeEvent::Foreground);
		}
	}

	fn watch_foreground() {
		let window = unsafe { GetForegroundWindow() };
		let previous = WATCHED.swap(null_mut(), Ordering::SeqCst);
		if !previous.is_null() {
			unsafe {
				UnhookWinEvent(previous);
			}
		}
		if window.is_null() {
			return;
		}
		let mut process = 0;
		let thread = unsafe { GetWindowThreadProcessId(window, &mut process) };
		let hook = unsafe { SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, null_mut(), Some(moved), process, thread, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) };
		WATCHED.store(hook, Ordering::SeqCst);
	}

	pub fn prepare(hwnd: *mut c_void) {
		let hwnd = hwnd as HWND;
		unsafe {
			let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
			SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize);
			SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, 0);
			frameless(hwnd);
			let (modifiers, key) = parse_shortcut(crate::locale::settings().shortcut()).unwrap_or((MOD_CONTROL | MOD_ALT, VK_SPACE as u32));
			RegisterHotKey(hwnd, HOTKEY_ID, modifiers | MOD_NOREPEAT, key);
			SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(foreground), 0, 0, WINEVENT_OUTOFCONTEXT);
			SetWinEventHook(EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND, null_mut(), Some(foreground), 0, 0, WINEVENT_OUTOFCONTEXT);
		}
		watch_foreground();
	}

	pub fn show(hwnd: *mut c_void, visible: bool) {
		unsafe {
			ShowWindow(hwnd as HWND, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
		}
	}

	pub fn set_region(hwnd: *mut c_void, left: i32, top: i32, right: i32, bottom: i32, corner: i32) {
		unsafe {
			let region = if right <= left || bottom <= top { CreateRectRgn(0, 0, 0, 0) } else { CreateRoundRectRgn(left - 1, top - 1, right + 2, bottom + 2, corner + 2, corner + 2) };
			SetWindowRgn(hwnd as HWND, region, 1);
		}
	}

	fn frameless(hwnd: HWND) {
		let border = DWMWA_COLOR_NONE;
		let corner = DWMWCP_DONOTROUND;
		unsafe {
			DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR as u32, &border as *const u32 as *const c_void, 4);
			DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &corner as *const i32 as *const c_void, 4);
		}
	}

	static PEEK: std::sync::Mutex<Option<(i32, i32, i32)>> = std::sync::Mutex::new(None);
	static PEEKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

	pub fn set_peek(hwnd: *mut c_void, half_width: i32) {
		let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
		if unsafe { GetWindowRect(hwnd as HWND, &mut rect) } == 0 {
			return;
		}
		if let Ok(mut zone) = PEEK.lock() {
			*zone = Some(((rect.left + rect.right) / 2, rect.top, half_width));
		}
		if PEEKING.swap(true, Ordering::SeqCst) {
			return;
		}
		let _ = std::thread::Builder::new().name("halo-peek".to_owned()).spawn(|| {
			let mut inside_since: Option<std::time::Instant> = None;
			let mut fired = false;
			loop {
				let Some((center, top, half)) = PEEK.lock().ok().and_then(|zone| *zone) else {
					PEEKING.store(false, Ordering::SeqCst);
					return;
				};
				let mut point = POINT { x: 0, y: 0 };
				let inside = unsafe { GetCursorPos(&mut point) } != 0 && point.y <= top + 1 && (point.x - center).abs() <= half;
				if inside {
					let since = *inside_since.get_or_insert_with(std::time::Instant::now);
					if !fired && since.elapsed() >= std::time::Duration::from_millis(250) {
						fired = true;
						emit(NativeEvent::Peek);
					}
				} else {
					inside_since = None;
					fired = false;
				}
				std::thread::sleep(std::time::Duration::from_millis(if inside { 50 } else { 120 }));
			}
		});
	}

	pub fn clear_peek() {
		if let Ok(mut zone) = PEEK.lock() {
			*zone = None;
		}
	}

	pub fn parse_modifiers(text: &str) -> Option<u32> {
		parse_shortcut(&format!("{text}+1")).map(|(modifiers, _)| modifiers)
	}

	pub fn set_answer_keys(hwnd: *mut c_void, modifiers: Option<u32>) {
		let hwnd = hwnd as HWND;
		unsafe {
			for id in ANSWER_BASE..=ANSWER_BASE + 10 {
				UnregisterHotKey(hwnd, id);
			}
			if let Some(modifiers) = modifiers {
				for digit in 1..=9u32 {
					RegisterHotKey(hwnd, ANSWER_BASE + digit as i32, modifiers | MOD_NOREPEAT, 0x30 + digit);
				}
				RegisterHotKey(hwnd, ANSWER_BASE, modifiers | MOD_NOREPEAT, VK_ESCAPE as u32);
				RegisterHotKey(hwnd, ANSWER_BASE + 10, modifiers | MOD_NOREPEAT, VK_RETURN as u32);
			}
		}
	}

	pub fn parse_shortcut(text: &str) -> Option<(u32, u32)> {
		let mut modifiers = 0;
		let mut key = None;
		for part in text.split('+').map(str::trim) {
			match part.to_ascii_lowercase().as_str() {
				"ctrl" => modifiers |= MOD_CONTROL,
				"alt" => modifiers |= MOD_ALT,
				"shift" => modifiers |= MOD_SHIFT,
				"win" => modifiers |= MOD_WIN,
				"space" => key = Some(VK_SPACE as u32),
				name if name.len() == 1 && name.chars().all(|character| character.is_ascii_alphanumeric()) => key = Some(name.to_ascii_uppercase().as_bytes()[0] as u32),
				name if name.starts_with('f') && name[1..].parse::<u32>().is_ok_and(|number| (1..=24).contains(&number)) => key = Some(0x6F + name[1..].parse::<u32>().ok()?),
				_ => return None,
			}
		}
		(modifiers != 0 && modifiers != MOD_SHIFT).then_some(())?;
		Some((modifiers, key?))
	}

	pub fn set_hotkey(hwnd: *mut c_void, modifiers: u32, key: u32) -> bool {
		let hwnd = hwnd as HWND;
		unsafe {
			UnregisterHotKey(hwnd, HOTKEY_ID);
			if RegisterHotKey(hwnd, HOTKEY_ID, modifiers | MOD_NOREPEAT, key) != 0 {
				return true;
			}
			let (previous_modifiers, previous_key) = parse_shortcut(crate::locale::settings().shortcut()).unwrap_or((MOD_CONTROL | MOD_ALT, VK_SPACE as u32));
			RegisterHotKey(hwnd, HOTKEY_ID, previous_modifiers | MOD_NOREPEAT, previous_key);
			false
		}
	}

	pub fn set_launcher_hotkey(hwnd: *mut c_void, shortcut: &str) -> bool {
		let Some((modifiers, key)) = parse_shortcut(shortcut) else {
			return false;
		};
		unsafe {
			UnregisterHotKey(hwnd as HWND, LAUNCHER_ID);
			RegisterHotKey(hwnd as HWND, LAUNCHER_ID, modifiers | MOD_NOREPEAT, key) != 0
		}
	}

	fn register(hwnd: *mut c_void, id: i32, shortcut: &str) -> Option<(u32, u32)> {
		let (modifiers, key) = parse_shortcut(shortcut)?;
		unsafe {
			UnregisterHotKey(hwnd as HWND, id);
			(RegisterHotKey(hwnd as HWND, id, modifiers | MOD_NOREPEAT, key) != 0).then_some((modifiers, key))
		}
	}

	pub fn set_dictation_hotkey(hwnd: *mut c_void, shortcut: &str) -> bool {
		register(hwnd, DICTATE_ID, shortcut)
			.map(|(modifiers, key)| {
				DICTATE_MODIFIERS.store(modifiers, Ordering::SeqCst);
				DICTATE_KEY.store(key, Ordering::SeqCst);
			})
			.is_some()
	}

	pub fn set_read_hotkey(hwnd: *mut c_void, shortcut: &str) -> bool {
		register(hwnd, READ_ID, shortcut)
			.map(|(modifiers, key)| {
				READ_MODIFIERS.store(modifiers, Ordering::SeqCst);
				READ_KEY.store(key, Ordering::SeqCst);
			})
			.is_some()
	}

	pub fn set_escape_hotkey(hwnd: *mut c_void, active: bool) -> bool {
		unsafe {
			UnregisterHotKey(hwnd as HWND, ESCAPE_ID);
			!active || RegisterHotKey(hwnd as HWND, ESCAPE_ID, MOD_NOREPEAT, VK_ESCAPE as u32) != 0
		}
	}

	pub fn tie(child: &std::process::Child) -> bool {
		use std::os::windows::io::AsRawHandle;
		let job = *JOB.get_or_init(|| {
			let job = unsafe { CreateJobObjectW(null_mut(), null_mut()) };
			if job.is_null() {
				return 0;
			}
			let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
			limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
			if unsafe { SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limits as *const _ as *const c_void, size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32) } == 0 {
				unsafe { CloseHandle(job) };
				return 0;
			}
			job as usize
		});
		job != 0 && unsafe { AssignProcessToJobObject(job as *mut c_void, child.as_raw_handle()) } != 0
	}

	pub fn suspend_hotkeys(hwnd: *mut c_void) {
		for id in [HOTKEY_ID, LAUNCHER_ID, DICTATE_ID, READ_ID, ESCAPE_ID] {
			unsafe {
				UnregisterHotKey(hwnd as HWND, id);
			}
		}
	}

	pub fn dictation_key_down() -> bool {
		down(DICTATE_KEY.load(Ordering::SeqCst) as u16)
	}

	pub fn foreground_window() -> *mut c_void {
		unsafe { GetForegroundWindow() }
	}

	pub fn center_of(window: *mut c_void) -> Option<(i32, i32)> {
		let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
		if window.is_null() || unsafe { GetWindowRect(window as HWND, &mut rect) } == 0 {
			let mut point = POINT { x: 0, y: 0 };
			return (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y));
		}
		Some(((rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2))
	}

	pub fn activate(window: *mut c_void) -> bool {
		!window.is_null() && unsafe { IsWindow(window as HWND) } != 0 && bring_to_front(window as HWND)
	}

	pub fn place_below(window: *mut c_void, above: *mut c_void) {
		unsafe {
			SetWindowPos(window as HWND, above as HWND, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
		}
	}

	pub fn chime() {
		unsafe {
			MessageBeep(MB_ICONASTERISK);
		}
	}

	pub fn open_url(url: &str) {
		if !url.starts_with("https://") && !url.starts_with("http://") {
			return;
		}
		let wide = |text: &str| text.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
		unsafe {
			ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), std::ptr::null(), std::ptr::null(), 1);
		}
	}

	pub fn set_keyboard(hwnd: *mut c_void, enabled: bool) {
		let hwnd = hwnd as HWND;
		unsafe {
			let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
			if enabled {
				let current = GetForegroundWindow();
				if !std::ptr::eq(current, hwnd) {
					PREVIOUS.store(current, Ordering::SeqCst);
				}
				SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style & !(WS_EX_NOACTIVATE as isize));
				SetForegroundWindow(hwnd);
			} else {
				SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE as isize);
				let previous = PREVIOUS.swap(null_mut(), Ordering::SeqCst);
				if std::ptr::eq(GetForegroundWindow(), hwnd) && !previous.is_null() && IsWindow(previous) != 0 {
					SetForegroundWindow(previous);
				}
			}
		}
	}

	fn ancestors(pid: u32) -> Vec<u32> {
		let mut parents = std::collections::HashMap::new();
		unsafe {
			let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
			if snapshot == INVALID_HANDLE_VALUE {
				return vec![pid];
			}
			let mut entry: PROCESSENTRY32W = std::mem::zeroed();
			entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
			if Process32FirstW(snapshot, &mut entry) != 0 {
				loop {
					parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
					if Process32NextW(snapshot, &mut entry) == 0 {
						break;
					}
				}
			}
			CloseHandle(snapshot);
		}
		let mut chain = vec![pid];
		let mut current = pid;
		while let Some(parent) = parents.get(&current).copied() {
			if parent == 0 || chain.contains(&parent) || chain.len() > 16 {
				break;
			}
			chain.push(parent);
			current = parent;
		}
		chain
	}

	unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> i32 {
		let windows = unsafe { &mut *(data as *mut Vec<(HWND, u32)>) };
		unsafe {
			if IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() {
				let mut process = 0;
				GetWindowThreadProcessId(hwnd, &mut process);
				windows.push((hwnd, process));
			}
		}
		1
	}

	pub fn focus_named(executable: &str) -> bool {
		let mut processes = Vec::new();
		unsafe {
			let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
			if snapshot == INVALID_HANDLE_VALUE {
				return false;
			}
			let mut entry: PROCESSENTRY32W = std::mem::zeroed();
			entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
			if Process32FirstW(snapshot, &mut entry) != 0 {
				loop {
					let length = entry.szExeFile.iter().position(|unit| *unit == 0).unwrap_or(entry.szExeFile.len());
					if String::from_utf16_lossy(&entry.szExeFile[..length]).eq_ignore_ascii_case(executable) {
						processes.push(entry.th32ProcessID);
					}
					if Process32NextW(snapshot, &mut entry) == 0 {
						break;
					}
				}
			}
			CloseHandle(snapshot);
		}
		processes.into_iter().any(focus_process)
	}

	pub fn process_name(pid: u32) -> Option<String> {
		let mut name = None;
		unsafe {
			let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
			if snapshot == INVALID_HANDLE_VALUE {
				return None;
			}
			let mut entry: PROCESSENTRY32W = std::mem::zeroed();
			entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
			if Process32FirstW(snapshot, &mut entry) != 0 {
				loop {
					if entry.th32ProcessID == pid {
						let length = entry.szExeFile.iter().position(|unit| *unit == 0).unwrap_or(entry.szExeFile.len());
						name = Some(String::from_utf16_lossy(&entry.szExeFile[..length]));
						break;
					}
					if Process32NextW(snapshot, &mut entry) == 0 {
						break;
					}
				}
			}
			CloseHandle(snapshot);
		}
		name
	}

	pub fn set_clipboard(text: &str) -> bool {
		use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
		use windows_sys::Win32::Foundation::GlobalFree;
		use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
		const CF_UNICODETEXT: u32 = 13;
		let units = wide(text);
		unsafe {
			if OpenClipboard(null_mut()) == 0 {
				return false;
			}
			EmptyClipboard();
			let memory = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
			let mut done = false;
			if !memory.is_null() {
				let target = GlobalLock(memory) as *mut u16;
				if !target.is_null() {
					std::ptr::copy_nonoverlapping(units.as_ptr(), target, units.len());
					GlobalUnlock(memory);
					done = !SetClipboardData(CF_UNICODETEXT, memory).is_null();
				}
				if !done {
					GlobalFree(memory);
				}
			}
			CloseClipboard();
			done
		}
	}

	pub fn clipboard_files() -> Vec<std::path::PathBuf> {
		use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard};
		use windows_sys::Win32::UI::Shell::DragQueryFileW;
		const CF_HDROP: u32 = 15;
		let mut files = Vec::new();
		unsafe {
			if IsClipboardFormatAvailable(CF_HDROP) == 0 || OpenClipboard(null_mut()) == 0 {
				return files;
			}
			let drop = GetClipboardData(CF_HDROP);
			if !drop.is_null() {
				for index in 0..DragQueryFileW(drop, u32::MAX, null_mut(), 0) {
					let length = DragQueryFileW(drop, index, null_mut(), 0) as usize;
					let mut buffer = vec![0u16; length + 1];
					let copied = DragQueryFileW(drop, index, buffer.as_mut_ptr(), buffer.len() as u32) as usize;
					files.push(std::path::PathBuf::from(String::from_utf16_lossy(&buffer[..copied])));
				}
			}
			CloseClipboard();
		}
		files
	}

	pub fn foreground_processes_named(executable: &str) -> Vec<u32> {
		let mut owner = 0;
		unsafe {
			GetWindowThreadProcessId(GetForegroundWindow(), &mut owner);
		}
		if owner == 0 {
			return Vec::new();
		}
		let mut matches = Vec::new();
		unsafe {
			let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
			if snapshot == INVALID_HANDLE_VALUE {
				return Vec::new();
			}
			let mut entry: PROCESSENTRY32W = std::mem::zeroed();
			entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
			if Process32FirstW(snapshot, &mut entry) != 0 {
				loop {
					let length = entry.szExeFile.iter().position(|unit| *unit == 0).unwrap_or(entry.szExeFile.len());
					if String::from_utf16_lossy(&entry.szExeFile[..length]).eq_ignore_ascii_case(executable) {
						matches.push(entry.th32ProcessID);
					}
					if Process32NextW(snapshot, &mut entry) == 0 {
						break;
					}
				}
			}
			CloseHandle(snapshot);
		}
		matches.into_iter().filter(|pid| ancestors(*pid).contains(&owner)).collect()
	}

	pub fn in_foreground(pid: u32) -> bool {
		let mut owner = 0;
		unsafe {
			GetWindowThreadProcessId(GetForegroundWindow(), &mut owner);
		}
		owner != 0 && ancestors(pid).contains(&owner)
	}

	pub fn focus_process(pid: u32) -> bool {
		let mut windows: Vec<(HWND, u32)> = Vec::new();
		unsafe {
			EnumWindows(Some(collect), &mut windows as *mut Vec<(HWND, u32)> as LPARAM);
		}
		for process in ancestors(pid) {
			if let Some((window, _)) = windows.iter().find(|(_, owner)| *owner == process) {
				return bring_to_front(*window);
			}
		}
		false
	}

	fn bring_to_front(window: HWND) -> bool {
		unsafe {
			if IsIconic(window) != 0 {
				ShowWindow(window, SW_RESTORE);
			}
			let current = GetForegroundWindow();
			let foreground_thread = GetWindowThreadProcessId(current, null_mut());
			let own_thread = GetCurrentThreadId();
			let attached = foreground_thread != 0 && foreground_thread != own_thread && AttachThreadInput(own_thread, foreground_thread, 1) != 0;
			BringWindowToTop(window);
			SetForegroundWindow(window);
			if attached {
				AttachThreadInput(own_thread, foreground_thread, 0);
			}
			std::ptr::eq(GetForegroundWindow(), window)
		}
	}

	fn class_name(hwnd: HWND) -> String {
		let mut buffer = [0u16; 64];
		let length = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
		String::from_utf16_lossy(&buffer[..length.max(0) as usize])
	}

	pub fn fullscreen_on_primary(own: *mut c_void) -> bool {
		let mut state = 0;
		if unsafe { SHQueryUserNotificationState(&mut state) } == 0 && (state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE) {
			return true;
		}
		let window = unsafe { GetForegroundWindow() };
		if window.is_null() || std::ptr::eq(window, own as HWND) {
			return false;
		}
		if matches!(class_name(window).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
			return false;
		}
		if unsafe { IsZoomed(window) } != 0 {
			return false;
		}
		let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
		if unsafe { GetWindowRect(window, &mut rect) } == 0 {
			return false;
		}
		let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
		let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
		info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
		if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 || info.dwFlags & MONITORINFOF_PRIMARY == 0 {
			return false;
		}
		let screen = info.rcMonitor;
		rect.left <= screen.left && rect.top <= screen.top && rect.right >= screen.right && rect.bottom >= screen.bottom
	}
}

#[cfg(not(windows))]
mod imp {
	use std::collections::HashMap;
	use std::ffi::c_void;
	use std::process::Stdio;
	use std::sync::atomic::{AtomicBool, Ordering};
	use std::sync::Mutex;
	use std::time::{Duration, Instant, SystemTime};

	use global_hotkey::hotkey::{Code, HotKey, Modifiers};
	use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

	use super::{emit, NativeEvent};

	const CONTROL: u32 = 1;
	const ALT: u32 = 2;
	const SHIFT: u32 = 4;
	const SUPER: u32 = 8;

	#[derive(Clone, Copy, PartialEq, Eq)]
	enum Role {
		Pin,
		Launcher,
		Dictate,
		Read,
		Escape,
		Answer(u8),
	}

	struct Manager(GlobalHotKeyManager);

	unsafe impl Send for Manager {}

	static MANAGER: Mutex<Option<Manager>> = Mutex::new(None);
	static ROLES: Mutex<Vec<(HotKey, Role)>> = Mutex::new(Vec::new());
	static DICTATING: AtomicBool = AtomicBool::new(false);
	static PEEK: Mutex<Option<(f64, f64, f64)>> = Mutex::new(None);
	static PEEKING: AtomicBool = AtomicBool::new(false);
	static REGION: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);
	static LOCK: Mutex<Option<std::fs::File>> = Mutex::new(None);

	fn keys() -> Vec<(String, Code)> {
		let mut keys = vec![("space".to_owned(), Code::Space), ("escape".to_owned(), Code::Escape), ("enter".to_owned(), Code::Enter)];
		let digits = [Code::Digit0, Code::Digit1, Code::Digit2, Code::Digit3, Code::Digit4, Code::Digit5, Code::Digit6, Code::Digit7, Code::Digit8, Code::Digit9];
		keys.extend(digits.iter().enumerate().map(|(digit, code)| (digit.to_string(), *code)));
		let letters = [Code::KeyA, Code::KeyB, Code::KeyC, Code::KeyD, Code::KeyE, Code::KeyF, Code::KeyG, Code::KeyH, Code::KeyI, Code::KeyJ, Code::KeyK, Code::KeyL, Code::KeyM, Code::KeyN, Code::KeyO, Code::KeyP, Code::KeyQ, Code::KeyR, Code::KeyS, Code::KeyT, Code::KeyU, Code::KeyV, Code::KeyW, Code::KeyX, Code::KeyY, Code::KeyZ];
		keys.extend(letters.iter().enumerate().map(|(index, code)| (((b'a' + index as u8) as char).to_string(), *code)));
		let functions = [Code::F1, Code::F2, Code::F3, Code::F4, Code::F5, Code::F6, Code::F7, Code::F8, Code::F9, Code::F10, Code::F11, Code::F12, Code::F13, Code::F14, Code::F15, Code::F16, Code::F17, Code::F18, Code::F19, Code::F20, Code::F21, Code::F22, Code::F23, Code::F24];
		keys.extend(functions.iter().enumerate().map(|(index, code)| (format!("f{}", index + 1), *code)));
		keys
	}

	fn hotkey(modifiers: u32, key: u32) -> Option<HotKey> {
		let code = keys().get(key as usize)?.1;
		let mut mask = Modifiers::empty();
		for (bit, modifier) in [(CONTROL, Modifiers::CONTROL), (ALT, Modifiers::ALT), (SHIFT, Modifiers::SHIFT), (SUPER, Modifiers::META)] {
			if modifiers & bit != 0 {
				mask |= modifier;
			}
		}
		Some(HotKey::new(Some(mask), code))
	}

	fn handle(event: GlobalHotKeyEvent) {
		let role = ROLES.lock().ok().and_then(|roles| roles.iter().find(|(hotkey, _)| hotkey.id() == event.id).map(|(_, role)| *role));
		let Some(role) = role else {
			return;
		};
		if role == Role::Dictate {
			DICTATING.store(event.state == HotKeyState::Pressed, Ordering::SeqCst);
		}
		if event.state != HotKeyState::Pressed {
			return;
		}
		emit(match role {
			Role::Pin => NativeEvent::Hotkey,
			Role::Launcher => NativeEvent::Launcher,
			Role::Dictate => NativeEvent::Dictate,
			Role::Read => NativeEvent::Read,
			Role::Escape => NativeEvent::Escape,
			Role::Answer(key) => NativeEvent::AnswerKey(key),
		});
	}

	fn bind(role: impl Fn(Role) -> bool, wanted: Vec<(HotKey, Role)>) -> bool {
		let Ok(mut manager) = MANAGER.lock() else {
			return false;
		};
		if manager.is_none() {
			let Ok(created) = GlobalHotKeyManager::new() else {
				return false;
			};
			GlobalHotKeyEvent::set_event_handler(Some(handle));
			*manager = Some(Manager(created));
		}
		let Some(Manager(manager)) = manager.as_ref() else {
			return false;
		};
		let Ok(mut roles) = ROLES.lock() else {
			return false;
		};
		let (removed, kept): (Vec<_>, Vec<_>) = roles.drain(..).partition(|(_, existing)| role(*existing));
		*roles = kept;
		for (hotkey, _) in &removed {
			let _ = manager.unregister(*hotkey);
		}
		let mut all = true;
		for (hotkey, role) in wanted {
			if manager.register(hotkey).is_ok() {
				roles.push((hotkey, role));
			} else {
				all = false;
			}
		}
		all
	}

	pub fn single_instance() -> bool {
		let directory = halo_core::wire::data_dir();
		let _ = std::fs::create_dir_all(&directory);
		let Ok(file) = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(directory.join("instance.lock")) else {
			return false;
		};
		if unsafe { libc::flock(std::os::fd::AsRawFd::as_raw_fd(&file), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
			return false;
		}
		if let Ok(mut lock) = LOCK.lock() {
			*lock = Some(file);
		}
		true
	}

	fn watch() {
		let _ = std::thread::Builder::new().name("halo-watch".to_owned()).spawn(|| {
			let mut front = system::frontmost();
			let mut screens = system::screens();
			let mut last = SystemTime::now();
			loop {
				std::thread::sleep(Duration::from_secs(1));
				let now = SystemTime::now();
				if now.duration_since(last).is_ok_and(|elapsed| elapsed > Duration::from_secs(30)) {
					emit(NativeEvent::Resumed);
				}
				last = now;
				let current = system::screens();
				if current != screens {
					screens = current;
					emit(NativeEvent::DisplayChanged);
				}
				let current = system::frontmost();
				if current != front {
					front = current;
					emit(NativeEvent::Foreground);
				}
			}
		});
	}

	pub fn prepare(window: *mut c_void) {
		system::prepare(window);
		watch();
		let (modifiers, key) = parse_shortcut(crate::locale::settings().shortcut()).unwrap_or((CONTROL | ALT, 0));
		set_hotkey(window, modifiers, key);
	}

	pub fn show(_window: *mut c_void, _visible: bool) {}

	pub fn set_region(_window: *mut c_void, left: i32, top: i32, right: i32, bottom: i32, _corner: i32) {
		if let Ok(mut region) = REGION.lock() {
			*region = (right > left && bottom > top).then_some((left, top, right, bottom));
		}
	}

	pub fn region_contains(x: i32, y: i32) -> bool {
		REGION.lock().ok().and_then(|region| *region).is_some_and(|(left, top, right, bottom)| x >= left && x < right && y >= top && y < bottom)
	}

	pub fn fullscreen_on_primary(_own: *mut c_void) -> bool {
		system::fullscreen()
	}

	pub fn set_keyboard(window: *mut c_void, enabled: bool) {
		system::set_keyboard(window, enabled);
	}

	pub fn parse_shortcut(text: &str) -> Option<(u32, u32)> {
		let keys = keys();
		let mut modifiers = 0;
		let mut key = None;
		for part in text.split('+').map(str::trim) {
			match part.to_ascii_lowercase().as_str() {
				"ctrl" => modifiers |= CONTROL,
				"alt" => modifiers |= ALT,
				"shift" => modifiers |= SHIFT,
				"win" | "cmd" => modifiers |= SUPER,
				name => key = Some(keys.iter().position(|(known, _)| known == name)? as u32),
			}
		}
		(modifiers != 0 && modifiers != SHIFT).then_some(())?;
		Some((modifiers, key?))
	}

	pub fn parse_modifiers(text: &str) -> Option<u32> {
		parse_shortcut(&format!("{text}+1")).map(|(modifiers, _)| modifiers)
	}

	pub fn set_peek(window: *mut c_void, half_width: i32) {
		let Some(zone) = system::peek_zone(window, half_width) else {
			return;
		};
		if let Ok(mut current) = PEEK.lock() {
			*current = Some(zone);
		}
		if PEEKING.swap(true, Ordering::SeqCst) {
			return;
		}
		let _ = std::thread::Builder::new().name("halo-peek".to_owned()).spawn(|| {
			let mut inside_since: Option<Instant> = None;
			let mut fired = false;
			loop {
				let Some((center, top, half)) = PEEK.lock().ok().and_then(|zone| *zone) else {
					PEEKING.store(false, Ordering::SeqCst);
					return;
				};
				let inside = system::pointer().is_some_and(|(x, y)| system::at_top(y, top) && (x - center).abs() <= half);
				if inside {
					let since = *inside_since.get_or_insert_with(Instant::now);
					if !fired && since.elapsed() >= Duration::from_millis(250) {
						fired = true;
						emit(NativeEvent::Peek);
					}
				} else {
					inside_since = None;
					fired = false;
				}
				std::thread::sleep(Duration::from_millis(if inside { 50 } else { 120 }));
			}
		});
	}

	pub fn clear_peek() {
		if let Ok(mut zone) = PEEK.lock() {
			*zone = None;
		}
	}

	pub fn set_answer_keys(_window: *mut c_void, modifiers: Option<u32>) {
		let keys = keys();
		let index = |name: &str| keys.iter().position(|(known, _)| known == name).unwrap_or(0) as u32;
		let wanted = modifiers.map(|modifiers| (1..=9u8).map(|digit| (digit, index(&digit.to_string()))).chain([(0, index("escape")), (10, index("enter"))]).filter_map(|(answer, key)| hotkey(modifiers, key).map(|hotkey| (hotkey, Role::Answer(answer)))).collect()).unwrap_or_default();
		bind(|role| matches!(role, Role::Answer(_)), wanted);
	}

	pub fn set_hotkey(_window: *mut c_void, modifiers: u32, key: u32) -> bool {
		hotkey(modifiers, key).is_some_and(|hotkey| bind(|role| role == Role::Pin, vec![(hotkey, Role::Pin)]))
	}

	pub fn set_launcher_hotkey(_window: *mut c_void, shortcut: &str) -> bool {
		parse_shortcut(shortcut).and_then(|(modifiers, key)| hotkey(modifiers, key)).is_some_and(|hotkey| bind(|role| role == Role::Launcher, vec![(hotkey, Role::Launcher)]))
	}

	pub fn set_dictation_hotkey(_window: *mut c_void, shortcut: &str) -> bool {
		parse_shortcut(shortcut).and_then(|(modifiers, key)| hotkey(modifiers, key)).is_some_and(|hotkey| bind(|role| role == Role::Dictate, vec![(hotkey, Role::Dictate)]))
	}

	pub fn set_read_hotkey(_window: *mut c_void, shortcut: &str) -> bool {
		parse_shortcut(shortcut).and_then(|(modifiers, key)| hotkey(modifiers, key)).is_some_and(|hotkey| bind(|role| role == Role::Read, vec![(hotkey, Role::Read)]))
	}

	pub fn suspend_hotkeys(_window: *mut c_void) {
		bind(|role| matches!(role, Role::Pin | Role::Launcher | Role::Dictate | Role::Read | Role::Escape), Vec::new());
	}

	pub fn set_escape_hotkey(_window: *mut c_void, active: bool) -> bool {
		bind(|role| role == Role::Escape, if active { vec![(HotKey::new(None, Code::Escape), Role::Escape)] } else { Vec::new() })
	}

	pub fn tie(_child: &std::process::Child) -> bool {
		true
	}

	pub fn dictation_key_down() -> bool {
		DICTATING.load(Ordering::SeqCst)
	}

	pub fn foreground_window() -> *mut c_void {
		system::frontmost().map_or(std::ptr::null_mut(), |pid| pid as usize as *mut c_void)
	}

	pub fn center_of(_window: *mut c_void) -> Option<(i32, i32)> {
		None
	}

	pub fn activate(window: *mut c_void) -> bool {
		!window.is_null() && system::activate(window as usize as i32)
	}

	pub fn place_below(_window: *mut c_void, _above: *mut c_void) {}

	pub fn chime() {
		system::beep();
	}

	pub fn trash_app() -> bool {
		system::trash_app()
	}

	pub fn open_url(url: &str) {
		if !url.starts_with("https://") && !url.starts_with("http://") {
			return;
		}
		let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
		let _ = crate::platform::command(opener).arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
	}

	fn parents() -> HashMap<u32, (u32, String)> {
		let Ok(output) = crate::platform::command("ps").args(["-axo", "pid=,ppid=,comm="]).stderr(Stdio::null()).output() else {
			return HashMap::new();
		};
		String::from_utf8_lossy(&output.stdout)
			.lines()
			.filter_map(|line| {
				let mut parts = line.split_whitespace();
				let pid = parts.next()?.parse().ok()?;
				let parent = parts.next()?.parse().ok()?;
				let name = parts.collect::<Vec<_>>().join(" ");
				Some((pid, (parent, name.rsplit('/').next().unwrap_or(&name).to_owned())))
			})
			.collect()
	}

	fn ancestors(pid: u32) -> Vec<u32> {
		let parents = parents();
		let mut chain = vec![pid];
		let mut current = pid;
		while let Some((parent, _)) = parents.get(&current) {
			if *parent <= 1 || chain.contains(parent) || chain.len() > 16 {
				break;
			}
			chain.push(*parent);
			current = *parent;
		}
		chain
	}

	pub fn in_foreground(pid: u32) -> bool {
		system::frontmost().is_some_and(|front| ancestors(pid).contains(&(front as u32)))
	}

	pub fn foreground_processes_named(_executable: &str) -> Vec<u32> {
		Vec::new()
	}

	pub fn focus_process(pid: u32) -> bool {
		ancestors(pid).into_iter().any(|candidate| system::activate(candidate as i32))
	}

	pub fn focus_named(_executable: &str) -> bool {
		false
	}

	pub fn process_name(pid: u32) -> Option<String> {
		parents().remove(&pid).map(|(_, name)| name)
	}

	pub fn clipboard_files() -> Vec<std::path::PathBuf> {
		Vec::new()
	}

	pub fn set_clipboard(text: &str) -> bool {
		let candidates: &[(&str, &[&str])] = if cfg!(target_os = "macos") { &[("pbcopy", &[])] } else { &[("wl-copy", &[]), ("xclip", &["-selection", "clipboard"]), ("xsel", &["--clipboard", "--input"])] };
		candidates.iter().any(|(program, arguments)| {
			let Ok(mut child) = crate::platform::command(program).args(*arguments).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else {
				return false;
			};
			let written = child.stdin.take().is_some_and(|mut stdin| std::io::Write::write_all(&mut stdin, text.as_bytes()).is_ok());
			written && child.wait().is_ok_and(|status| status.success())
		})
	}

	#[cfg(target_os = "macos")]
	mod system {
		use std::ffi::c_void;
		use std::sync::atomic::{AtomicBool, Ordering};
		use std::sync::{Mutex, OnceLock};

		use objc2::ffi::object_setClass;
		use objc2::runtime::{AnyClass, AnyObject, Bool, ClassBuilder, Sel};
		use objc2::{class, msg_send, sel};
		use objc2_foundation::{NSPoint, NSRect, NSString, NSURL};

		const STATUS_LEVEL: isize = 25;
		const NONACTIVATING_PANEL: usize = 1 << 7;
		const ALL_SPACES: usize = 1 << 0;
		const STATIONARY: usize = 1 << 4;
		const IGNORES_CYCLE: usize = 1 << 6;
		const FULL_SCREEN_AUXILIARY: usize = 1 << 8;
		const IGNORING_OTHER_APPS: usize = 1 << 1;

		static KEYBOARD: AtomicBool = AtomicBool::new(false);
		static PREVIOUS: Mutex<Option<i32>> = Mutex::new(None);

		#[link(name = "AppKit", kind = "framework")]
		unsafe extern "C" {
			fn NSBeep();
		}

		#[link(name = "CoreGraphics", kind = "framework")]
		unsafe extern "C" {
			fn CGGetActiveDisplayList(capacity: u32, displays: *mut u32, count: *mut u32) -> i32;
			fn CGDisplayBounds(display: u32) -> NSRect;
			fn CGDisplayPixelsWide(display: u32) -> usize;
		}

		pub fn screens() -> Vec<(i64, i64, i64, i64, usize)> {
			let mut displays = [0u32; 16];
			let mut count = 0;
			if unsafe { CGGetActiveDisplayList(displays.len() as u32, displays.as_mut_ptr(), &mut count) } != 0 {
				return Vec::new();
			}
			displays[..count as usize]
				.iter()
				.map(|display| {
					let bounds = unsafe { CGDisplayBounds(*display) };
					(bounds.origin.x as i64, bounds.origin.y as i64, bounds.size.width as i64, bounds.size.height as i64, unsafe { CGDisplayPixelsWide(*display) })
				})
				.collect()
		}

		extern "C-unwind" fn can_become_key(_this: &AnyObject, _command: Sel) -> Bool {
			Bool::new(KEYBOARD.load(Ordering::SeqCst))
		}

		fn panel_class() -> &'static AnyClass {
			static CLASS: OnceLock<&'static AnyClass> = OnceLock::new();
			CLASS.get_or_init(|| {
				let mut builder = ClassBuilder::new(c"HaloIslandPanel", class!(NSPanel)).expect("HaloIslandPanel is registered once");
				unsafe {
					builder.add_method(sel!(canBecomeKeyWindow), can_become_key as extern "C-unwind" fn(_, _) -> _);
				}
				builder.register()
			})
		}

		pub fn prepare(window: *mut c_void) {
			if window.is_null() {
				return;
			}
			unsafe {
				object_setClass(window.cast(), (panel_class() as *const AnyClass).cast());
				let window = &*(window as *mut AnyObject);
				let mask: usize = msg_send![window, styleMask];
				let _: () = msg_send![window, setStyleMask: mask | NONACTIVATING_PANEL];
				let _: () = msg_send![window, setLevel: STATUS_LEVEL];
				let _: () = msg_send![window, setCollectionBehavior: ALL_SPACES | STATIONARY | IGNORES_CYCLE | FULL_SCREEN_AUXILIARY];
				let _: () = msg_send![window, setHidesOnDeactivate: false];
				let _: () = msg_send![window, setFloatingPanel: true];
				let _: () = msg_send![window, setBecomesKeyOnlyIfNeeded: true];
				let _: () = msg_send![window, setHasShadow: false];
			}
		}

		pub fn set_keyboard(window: *mut c_void, enabled: bool) {
			if window.is_null() {
				return;
			}
			KEYBOARD.store(enabled, Ordering::SeqCst);
			unsafe {
				let window = &*(window as *mut AnyObject);
				if enabled {
					if let Ok(mut previous) = PREVIOUS.lock() {
						*previous = frontmost().filter(|pid| *pid != std::process::id() as i32);
					}
					let _: () = msg_send![window, makeKeyWindow];
				} else {
					let _: () = msg_send![window, resignKeyWindow];
					if let Some(pid) = PREVIOUS.lock().ok().and_then(|mut previous| previous.take()) {
						activate(pid);
					}
				}
			}
		}

		fn running(pid: i32) -> *mut AnyObject {
			unsafe { msg_send![class!(NSRunningApplication), runningApplicationWithProcessIdentifier: pid] }
		}

		pub fn frontmost() -> Option<i32> {
			unsafe {
				let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
				let application: *mut AnyObject = msg_send![&*workspace, frontmostApplication];
				(!application.is_null()).then(|| msg_send![&*application, processIdentifier])
			}
		}

		pub fn activate(pid: i32) -> bool {
			let application = running(pid);
			if application.is_null() {
				return false;
			}
			unsafe {
				let policy: isize = msg_send![&*application, activationPolicy];
				if policy != 0 {
					return false;
				}
				msg_send![&*application, activateWithOptions: IGNORING_OTHER_APPS]
			}
		}

		pub fn beep() {
			unsafe {
				NSBeep();
			}
		}

		pub fn trash_app() -> bool {
			let Some(bundle) = std::env::current_exe().ok().and_then(|executable| executable.ancestors().find(|path| path.extension().is_some_and(|extension| extension == "app")).map(std::path::Path::to_path_buf)) else {
				return false;
			};
			let path = NSString::from_str(&bundle.display().to_string());
			let url = NSURL::fileURLWithPath(&path);
			unsafe {
				let manager: *mut AnyObject = msg_send![class!(NSFileManager), defaultManager];
				msg_send![&*manager, trashItemAtURL: &*url, resultingItemURL: std::ptr::null_mut::<*mut AnyObject>(), error: std::ptr::null_mut::<*mut AnyObject>()]
			}
		}

		pub fn peek_zone(window: *mut c_void, half_width: i32) -> Option<(f64, f64, f64)> {
			if window.is_null() {
				return None;
			}
			let (frame, scale) = unsafe {
				let window = &*(window as *mut AnyObject);
				let frame: NSRect = msg_send![window, frame];
				let scale: f64 = msg_send![window, backingScaleFactor];
				(frame, scale.max(1.0))
			};
			Some((frame.origin.x + frame.size.width / 2.0, frame.origin.y + frame.size.height, half_width as f64 / scale))
		}

		pub fn fullscreen() -> bool {
			false
		}

		pub fn at_top(pointer: f64, top: f64) -> bool {
			pointer >= top - 1.0
		}

		pub fn pointer() -> Option<(f64, f64)> {
			let point: NSPoint = unsafe { msg_send![class!(NSEvent), mouseLocation] };
			Some((point.x, point.y))
		}
	}

	#[cfg(not(target_os = "macos"))]
	mod system {
		use std::ffi::{c_void, CString};
		use std::os::raw::{c_int, c_long, c_uchar, c_uint, c_ulong};
		use std::process::Stdio;
		use std::sync::Mutex;

		use gtk::gdk::WindowTypeHint;
		use gtk::glib::translate::FromGlibPtrNone;
		use gtk::prelude::{GtkWindowExt, WidgetExt};
		use x11_dl::xlib::{self, Xlib};

		const WINDOW: c_ulong = 33;
		const CARDINAL: c_ulong = 6;
		const ATOM: c_ulong = 4;
		const FROM_PAGER: c_long = 2;

		struct Connection {
			xlib: Xlib,
			display: *mut xlib::Display,
		}

		unsafe impl Send for Connection {}

		static CONNECTION: Mutex<Option<Connection>> = Mutex::new(None);
		static PREVIOUS: Mutex<Option<i32>> = Mutex::new(None);

		fn with<T>(action: impl FnOnce(&Xlib, *mut xlib::Display) -> Option<T>) -> Option<T> {
			let mut connection = CONNECTION.lock().ok()?;
			if connection.is_none() {
				let xlib = Xlib::open().ok()?;
				let display = unsafe { (xlib.XOpenDisplay)(std::ptr::null()) };
				if display.is_null() {
					return None;
				}
				*connection = Some(Connection { xlib, display });
			}
			let connection = connection.as_ref()?;
			action(&connection.xlib, connection.display)
		}

		fn atom(xlib: &Xlib, display: *mut xlib::Display, name: &str) -> c_ulong {
			let name = CString::new(name).unwrap_or_default();
			unsafe { (xlib.XInternAtom)(display, name.as_ptr(), 0) }
		}

		fn property(xlib: &Xlib, display: *mut xlib::Display, window: c_ulong, name: &str, kind: c_ulong) -> Vec<c_ulong> {
			let (mut actual, mut format, mut count, mut after, mut data) = (0, 0, 0, 0, std::ptr::null_mut::<c_uchar>());
			let status = unsafe { (xlib.XGetWindowProperty)(display, window, atom(xlib, display, name), 0, 4096, 0, kind, &mut actual, &mut format, &mut count, &mut after, &mut data) };
			if status != 0 || data.is_null() {
				return Vec::new();
			}
			let values = if format == 32 { unsafe { std::slice::from_raw_parts(data as *const c_ulong, count as usize) }.to_vec() } else { Vec::new() };
			unsafe {
				(xlib.XFree)(data.cast());
			}
			values
		}

		fn active(xlib: &Xlib, display: *mut xlib::Display) -> Option<c_ulong> {
			let root = unsafe { (xlib.XDefaultRootWindow)(display) };
			property(xlib, display, root, "_NET_ACTIVE_WINDOW", WINDOW).first().copied().filter(|window| *window != 0)
		}

		fn pid_of(xlib: &Xlib, display: *mut xlib::Display, window: c_ulong) -> Option<i32> {
			property(xlib, display, window, "_NET_WM_PID", CARDINAL).first().and_then(|pid| i32::try_from(*pid).ok())
		}

		fn gtk_window(window: *mut c_void) -> Option<gtk::Window> {
			(!window.is_null()).then(|| unsafe { gtk::Window::from_glib_none(window as *mut gtk::ffi::GtkWindow) })
		}

		pub fn prepare(window: *mut c_void) {
			let Some(window) = gtk_window(window) else {
				return;
			};
			window.set_type_hint(WindowTypeHint::Dock);
			window.set_keep_above(true);
			window.set_skip_taskbar_hint(true);
			window.set_skip_pager_hint(true);
			window.set_accept_focus(false);
			window.set_focus_on_map(false);
			window.stick();
		}

		pub fn set_keyboard(window: *mut c_void, enabled: bool) {
			let Some(window) = gtk_window(window) else {
				return;
			};
			if enabled {
				if let Ok(mut previous) = PREVIOUS.lock() {
					*previous = frontmost().filter(|pid| *pid != std::process::id() as i32);
				}
				window.set_accept_focus(true);
				window.present();
			} else {
				window.set_accept_focus(false);
				if let Some(pid) = PREVIOUS.lock().ok().and_then(|mut previous| previous.take()) {
					activate(pid);
				}
			}
		}

		pub fn frontmost() -> Option<i32> {
			with(|xlib, display| pid_of(xlib, display, active(xlib, display)?))
		}

		pub fn fullscreen() -> bool {
			with(|xlib, display| {
				let window = active(xlib, display)?;
				if pid_of(xlib, display, window) == Some(std::process::id() as i32) {
					return None;
				}
				let wanted = atom(xlib, display, "_NET_WM_STATE_FULLSCREEN");
				Some(property(xlib, display, window, "_NET_WM_STATE", ATOM).contains(&wanted))
			})
			.unwrap_or(false)
		}

		pub fn screens() -> Vec<(i64, i64, i64, i64, usize)> {
			with(|xlib, display| {
				let screen = unsafe { (xlib.XDefaultScreen)(display) };
				let (width, height) = unsafe { ((xlib.XDisplayWidth)(display, screen), (xlib.XDisplayHeight)(display, screen)) };
				Some(vec![(0, 0, width as i64, height as i64, width as usize)])
			})
			.unwrap_or_default()
		}

		pub fn activate(pid: i32) -> bool {
			with(|xlib, display| {
				let root = unsafe { (xlib.XDefaultRootWindow)(display) };
				let target = property(xlib, display, root, "_NET_CLIENT_LIST_STACKING", WINDOW).into_iter().rev().find(|window| pid_of(xlib, display, *window) == Some(pid))?;
				let mut data = xlib::ClientMessageData::new();
				data.as_longs_mut()[0] = FROM_PAGER;
				let message = xlib::XClientMessageEvent { type_: xlib::ClientMessage, serial: 0, send_event: 1, display, window: target, message_type: atom(xlib, display, "_NET_ACTIVE_WINDOW"), format: 32, data };
				let mut event = xlib::XEvent { client_message: message };
				let sent = unsafe { (xlib.XSendEvent)(display, root, 0, xlib::SubstructureRedirectMask | xlib::SubstructureNotifyMask, &mut event) } != 0;
				unsafe {
					(xlib.XFlush)(display);
				}
				Some(sent)
			})
			.unwrap_or(false)
		}

		pub fn beep() {
			with(|xlib, display| {
				unsafe {
					(xlib.XBell)(display, 0);
					(xlib.XFlush)(display);
				}
				Some(())
			});
		}

		pub fn trash_app() -> bool {
			if let Some(image) = crate::platform::appimage() {
				return crate::platform::command("gio").arg("trash").arg(image).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|status| status.success());
			}
			let Some(remove) = crate::platform::package_removal() else {
				return false;
			};
			crate::platform::command("pkexec").args(remove).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|status| status.success())
		}

		pub fn peek_zone(window: *mut c_void, half_width: i32) -> Option<(f64, f64, f64)> {
			let window = gtk_window(window)?;
			let (x, y) = window.position();
			let (width, _) = window.size();
			let scale = f64::from(window.scale_factor().max(1));
			Some((f64::from(x * 2 + width) * scale / 2.0, f64::from(y) * scale, f64::from(half_width)))
		}

		pub fn at_top(pointer: f64, top: f64) -> bool {
			pointer <= top + 1.0
		}

		pub fn pointer() -> Option<(f64, f64)> {
			with(|xlib, display| {
				let root = unsafe { (xlib.XDefaultRootWindow)(display) };
				let (mut root_return, mut child, mut x, mut y, mut window_x, mut window_y, mut mask): (c_ulong, c_ulong, c_int, c_int, c_int, c_int, c_uint) = (0, 0, 0, 0, 0, 0, 0);
				let found = unsafe { (xlib.XQueryPointer)(display, root, &mut root_return, &mut child, &mut x, &mut y, &mut window_x, &mut window_y, &mut mask) } != 0;
				found.then_some((f64::from(x), f64::from(y)))
			})
		}
	}
}

#[cfg(all(test, windows))]
mod tests {
	use std::io::{BufRead, BufReader, Write};
	use std::process::Stdio;
	use std::time::Duration;

	use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
	use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

	#[test]
	fn a_tied_helper_dies_with_halo_even_when_killed() {
		if std::env::var_os("HALO_TIE_HELPER").is_some() {
			std::thread::sleep(Duration::from_secs(60));
			return;
		}
		let test = ["--exact", "native::tests::a_tied_helper_dies_with_halo_even_when_killed", "--nocapture"];
		if std::env::var_os("HALO_TIE_PARENT").is_some() {
			let mut child = crate::platform::command(std::env::current_exe().unwrap()).args(test).env("HALO_TIE_HELPER", "1").stdout(Stdio::null()).spawn().unwrap();
			assert!(super::tie(&child));
			writeln!(std::io::stdout(), "{}", child.id()).unwrap();
			child.wait().unwrap();
			return;
		}
		let mut halo = crate::platform::command(std::env::current_exe().unwrap()).args(test).env("HALO_TIE_PARENT", "1").stdout(Stdio::piped()).spawn().unwrap();
		let pid: u32 = BufReader::new(halo.stdout.take().unwrap()).lines().map_while(Result::ok).find_map(|line| line.trim().parse().ok()).unwrap();
		let helper = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
		assert!(!helper.is_null());
		assert_ne!(unsafe { WaitForSingleObject(helper, 300) }, WAIT_OBJECT_0);
		halo.kill().unwrap();
		halo.wait().unwrap();
		let ended = unsafe { WaitForSingleObject(helper, 5_000) } == WAIT_OBJECT_0;
		unsafe { CloseHandle(helper) };
		assert!(ended);
	}
}

#[cfg(not(windows))]
pub use imp::{region_contains, trash_app};

#[cfg(windows)]
pub fn trash_app() -> bool {
	false
}

pub use imp::{activate, place_below, center_of, chime, clear_peek, dictation_key_down, foreground_processes_named, in_foreground, set_dictation_hotkey, set_escape_hotkey, set_read_hotkey, suspend_hotkeys, tie, foreground_window, set_launcher_hotkey, focus_named, focus_process, fullscreen_on_primary, process_name, clipboard_files, set_clipboard, open_url, parse_modifiers, parse_shortcut, prepare, set_answer_keys, set_hotkey, set_peek, set_keyboard, set_region, show, single_instance};

pub fn listen(sink: impl Fn(NativeEvent) + Send + Sync + 'static) {
	let _ = SINK.set(Box::new(sink));
}