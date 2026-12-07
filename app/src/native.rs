use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeEvent {
	Hotkey,
	DisplayChanged,
	Resumed,
	Foreground,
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
	use std::sync::atomic::{AtomicPtr, Ordering};

	use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM};
	use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND};
	use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, CreateRoundRectRgn, GetMonitorInfoW, MonitorFromWindow, SetWindowRgn, MONITORINFO, MONITOR_DEFAULTTONEAREST};
	use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
	use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
	use windows_sys::Win32::System::Threading::{AttachThreadInput, CreateMutexW, GetCurrentThreadId};
	use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
	use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, VK_SPACE};
	use windows_sys::Win32::UI::Shell::{DefSubclassProc, SHQueryUserNotificationState, SetWindowSubclass, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN};
	use windows_sys::Win32::UI::WindowsAndMessaging::{
		BringWindowToTop, EnumWindows, IsZoomed, GetClassNameW, GetForegroundWindow, GetWindow, IsIconic, IsWindow, IsWindowVisible, SetForegroundWindow, GW_OWNER, SW_RESTORE, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, SetWindowLongPtrW, ShowWindow, EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND,
		EVENT_SYSTEM_MOVESIZEEND, GWL_EXSTYLE, OBJID_WINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_HOTKEY, WM_POWERBROADCAST, WM_SETTINGCHANGE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
	};

	use super::{emit, NativeEvent};

	const SUBCLASS_ID: usize = 0x4841_4c4f;
	const HOTKEY_ID: i32 = 0x4841;
	const PBT_APMRESUMEAUTOMATIC: usize = 0x12;
	const MONITORINFOF_PRIMARY: u32 = 1;

	static WATCHED: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
	static PREVIOUS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

	fn wide(text: &str) -> Vec<u16> {
		text.encode_utf16().chain(std::iter::once(0)).collect()
	}

	pub fn single_instance() -> bool {
		let name = wide("Local\\ClaudeHalo.Instance");
		let handle = unsafe { CreateMutexW(null_mut(), 0, name.as_ptr()) };
		!handle.is_null() && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS
	}

	unsafe extern "system" fn subclass(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
		match message {
			WM_HOTKEY if wparam == HOTKEY_ID as usize => emit(NativeEvent::Hotkey),
			WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => emit(NativeEvent::DisplayChanged),
			WM_POWERBROADCAST if wparam == PBT_APMRESUMEAUTOMATIC => emit(NativeEvent::Resumed),
			_ => {}
		}
		unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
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
			let border = DWMWA_COLOR_NONE;
			DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR as u32, &border as *const u32 as *const c_void, 4);
			let corner = DWMWCP_DONOTROUND;
			DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, &corner as *const i32 as *const c_void, 4);
			RegisterHotKey(hwnd, HOTKEY_ID, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_SPACE as u32);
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
	use std::ffi::c_void;

	pub fn single_instance() -> bool {
		true
	}

	pub fn prepare(_hwnd: *mut c_void) {}

	pub fn show(_hwnd: *mut c_void, _visible: bool) {}

	pub fn set_region(_hwnd: *mut c_void, _left: i32, _top: i32, _right: i32, _bottom: i32, _corner: i32) {}

	pub fn fullscreen_on_primary(_own: *mut c_void) -> bool {
		false
	}

	pub fn set_keyboard(_hwnd: *mut c_void, _enabled: bool) {}

	pub fn focus_process(_pid: u32) -> bool {
		false
	}

	pub fn focus_named(_executable: &str) -> bool {
		false
	}
}

pub use imp::{focus_named, focus_process, fullscreen_on_primary, prepare, set_keyboard, set_region, show, single_instance};

pub fn listen(sink: impl Fn(NativeEvent) + Send + Sync + 'static) {
	let _ = SINK.set(Box::new(sink));
}