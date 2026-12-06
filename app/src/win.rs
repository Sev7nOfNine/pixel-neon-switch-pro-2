//! Windows: the controller (XInput), keys and mouse sent to games (SendInput), the program in
//! front, the title bar colours, START WITH WINDOWS, the "+ ADD A GAME" dialog, one instance.

#![allow(clippy::missing_safety_doc, dead_code)]

use crate::model::MouseBtn;

/// Marks our own input so it can be told apart from the person's.
pub const MARK: usize = 0x5354_5044; // "STPD"

#[derive(Clone, Copy, Default, Debug)]
pub struct Pad {
    pub buttons: u16,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HWND};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::Input::XboxController::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    pub fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn pad(slot: u32) -> Option<Pad> {
        unsafe {
            let mut st: XINPUT_STATE = std::mem::zeroed();
            if XInputGetState(slot, &mut st) != 0 {
                return None;
            }
            let g = st.Gamepad;
            Some(Pad {
                buttons: g.wButtons as u16,
                lt: g.bLeftTrigger,
                rt: g.bRightTrigger,
                lx: g.sThumbLX,
                ly: g.sThumbLY,
                rx: g.sThumbRX,
                ry: g.sThumbRY,
            })
        }
    }

    pub fn rumble(slot: u32, left: u16, right: u16) {
        unsafe {
            let mut v = XINPUT_VIBRATION { wLeftMotorSpeed: left, wRightMotorSpeed: right };
            XInputSetState(slot, &mut v);
        }
    }

    fn send(inputs: &[INPUT]) {
        unsafe {
            SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
        }
    }

    /// A key down or up, by scan code so games that read the hardware see it too.
    pub fn key(vk: u16, down: bool) {
        unsafe {
            let sc = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX);
            let mut flags: u32 = 0;
            let mut wvk = vk;
            let mut scan: u16 = 0;
            if sc != 0 {
                flags |= KEYEVENTF_SCANCODE;
                scan = (sc & 0xFF) as u16;
                wvk = 0;
                if (sc & 0xFF00) == 0xE000 || (sc & 0xFF00) == 0xE100 {
                    flags |= KEYEVENTF_EXTENDEDKEY;
                }
            }
            if !down {
                flags |= KEYEVENTF_KEYUP;
            }
            let mut i: INPUT = std::mem::zeroed();
            i.r#type = INPUT_KEYBOARD;
            i.Anonymous.ki = KEYBDINPUT { wVk: wvk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: MARK };
            send(&[i]);
        }
    }

    fn mouse_input(flags: u32, data: i32, dx: i32, dy: i32) {
        unsafe {
            let mut i: INPUT = std::mem::zeroed();
            i.r#type = INPUT_MOUSE;
            i.Anonymous.mi = MOUSEINPUT { dx, dy, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: MARK };
            send(&[i]);
        }
    }

    pub fn mouse_button(b: MouseBtn, down: bool) {
        match b {
            MouseBtn::Left => mouse_input(if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP }, 0, 0, 0),
            MouseBtn::Right => mouse_input(if down { MOUSEEVENTF_RIGHTDOWN } else { MOUSEEVENTF_RIGHTUP }, 0, 0, 0),
            MouseBtn::Middle => mouse_input(if down { MOUSEEVENTF_MIDDLEDOWN } else { MOUSEEVENTF_MIDDLEUP }, 0, 0, 0),
            MouseBtn::X1 => mouse_input(if down { MOUSEEVENTF_XDOWN } else { MOUSEEVENTF_XUP }, 1, 0, 0),
            MouseBtn::X2 => mouse_input(if down { MOUSEEVENTF_XDOWN } else { MOUSEEVENTF_XUP }, 2, 0, 0),
            MouseBtn::WheelUp => {
                if down {
                    mouse_input(MOUSEEVENTF_WHEEL, 120, 0, 0)
                }
            }
            MouseBtn::WheelDown => {
                if down {
                    mouse_input(MOUSEEVENTF_WHEEL, -120, 0, 0)
                }
            }
            MouseBtn::WheelRight => {
                if down {
                    mouse_input(MOUSEEVENTF_HWHEEL, 120, 0, 0)
                }
            }
            MouseBtn::WheelLeft => {
                if down {
                    mouse_input(MOUSEEVENTF_HWHEEL, -120, 0, 0)
                }
            }
        }
    }

    pub fn mouse_move(dx: i32, dy: i32) {
        if dx != 0 || dy != 0 {
            mouse_input(MOUSEEVENTF_MOVE, 0, dx, dy);
        }
    }

    pub fn key_is_down(vk: i32) -> bool {
        unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 }
    }

    /// Like reWASD's macro timer thread (jlserv.exe sub_140059f60): priority 1, above normal.
    pub fn raise_thread_priority() {
        use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority};
        unsafe {
            SetThreadPriority(GetCurrentThread(), 1);
        }
    }

    /// 1 ms timer resolution while a deadline is near (jlserv.exe sub_140059f60).
    pub fn timer_1ms(on: bool) {
        use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};
        unsafe {
            if on {
                timeBeginPeriod(1);
            } else {
                timeEndPeriod(1);
            }
        }
    }

    /// The file name of the program in front ("game.exe"), lower case.
    pub fn foreground_exe() -> String {
        use windows_sys::Win32::System::Threading::*;
        unsafe {
            let h = GetForegroundWindow();
            if h.is_null() {
                return String::new();
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            if pid == 0 || pid == std::process::id() {
                return String::new();
            }
            let ph = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if ph.is_null() {
                return String::new();
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(ph, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
            CloseHandle(ph);
            if ok == 0 {
                return String::new();
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            path.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase()
        }
    }

    pub fn theme_title_bar(hwnd: isize, caption: u32, border: u32, text: u32, light: bool) {
        use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
        if hwnd == 0 {
            return;
        }
        let bgr = |c: u32| ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF);
        unsafe {
            let dark: u32 = if light { 0 } else { 1 };
            DwmSetWindowAttribute(hwnd as HWND, 20, &dark as *const u32 as *const _, 4);
            for (attr, c) in [(35u32, caption), (34u32, border), (36u32, text)] {
                let v = bgr(c);
                DwmSetWindowAttribute(hwnd as HWND, attr as _, &v as *const u32 as *const _, 4);
            }
        }
    }

    /// Every key and mouse button held right now (PRESS A KEY, like reWASD's detection).
    /// The generic SHIFT / CTRL / ALT codes are left out: their left / right twins say more.
    pub fn held_vks() -> Vec<u16> {
        (1u16..=0xFE)
            .filter(|vk| !matches!(vk, 0x10 | 0x11 | 0x12))
            .filter(|vk| unsafe { GetAsyncKeyState(*vk as i32) } as u16 & 0x8000 != 0)
            .collect()
    }

    /// The name Windows gives a key ("Q", "Num 4", "Right Ctrl"...).
    pub fn key_name(vk: u16) -> String {
        unsafe {
            let mut sc = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC);
            // Keys of the arrows / navigation block and the right-hand modifiers are "extended".
            if matches!(vk, 0x21..=0x2E | 0x5B | 0x5C | 0xA3 | 0xA5 | 0x6F | 0x90) {
                sc |= 0x100;
            }
            let mut buf = [0u16; 64];
            let n = GetKeyNameTextW(((sc as i32) << 16) as i32, buf.as_mut_ptr(), 64);
            if n > 0 {
                String::from_utf16_lossy(&buf[..n as usize]).to_uppercase()
            } else {
                format!("0x{vk:02X}")
            }
        }
    }

    const QUIT_EVENT: &str = "Local\\PixelNeonSwitchPro2.Quit";
    const SHOW_EVENT: &str = "Local\\PixelNeonSwitchPro2.Show";
    const ONLY_ONE: &str = "Local\\PixelNeonSwitchPro2OnlyOne";

    /// Blocks until a named event is set (auto-reset: once per ask). False if it can't be made.
    /// The handle stays open for the whole run, so the event exists between two waits.
    fn wait_event(cell: &'static std::sync::OnceLock<isize>, name: &str) -> bool {
        use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
        let h = *cell.get_or_init(|| unsafe { CreateEventW(std::ptr::null(), 0, 0, wide(name).as_ptr()) as isize });
        h != 0 && unsafe { WaitForSingleObject(h as _, INFINITE) } == 0
    }

    /// Sets the running copy's named event; false when no copy listens.
    fn set_event(name: &str) -> bool {
        use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
        unsafe {
            let h = OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr());
            if h.is_null() {
                return false;
            }
            SetEvent(h);
            CloseHandle(h);
            true
        }
    }

    /// The running copy: blocks until `--quitter` asks it to quit (the window may be gone).
    pub fn wait_for_quit_request() -> bool {
        static H: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
        wait_event(&H, QUIT_EVENT)
    }

    /// The running copy: blocks until a second start asks for the window.
    pub fn wait_for_show_request() -> bool {
        static H: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
        wait_event(&H, SHOW_EVENT)
    }

    /// Wakes the main thread while it waits near the clock without a window.
    pub fn wake_thread(tid: u32) {
        unsafe {
            PostThreadMessageW(tid, WM_NULL, 0, 0);
        }
    }

    pub fn current_thread_id() -> u32 {
        unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
    }

    /// Without a window, only the clock icon lives: its messages, until `done()`.
    pub fn pump_messages_until(done: impl Fn() -> bool) {
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while !done() {
                if GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) <= 0 {
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    /// Closes a running copy of the app and waits up to 8 s for it to end, so the installer can
    /// replace its files. Since 1.1.0 the copy near the clock has no window: it hears an event;
    /// an older copy still closes by its window.
    pub fn close_running(title: &str) {
        use windows_sys::Win32::System::Threading::{OpenMutexW, OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, SYNCHRONIZATION_SYNCHRONIZE};
        if set_event(QUIT_EVENT) {
            for _ in 0..80 {
                let m = unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide(ONLY_ONE).as_ptr()) };
                if m.is_null() {
                    return;
                }
                unsafe { CloseHandle(m) };
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            return;
        }
        unsafe {
            let w = FindWindowW(std::ptr::null(), wide(title).as_ptr());
            if w.is_null() {
                return;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(w, &mut pid);
            let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            PostMessageW(w, WM_CLOSE, 0, 0);
            if !h.is_null() {
                WaitForSingleObject(h, 8000);
                CloseHandle(h);
            }
        }
    }

    pub fn show_window(hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            let h = hwnd as HWND;
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            if ex & WS_EX_TOOLWINDOW as isize != 0 {
                // Back from the clock: the taskbar button comes back with the window.
                ShowWindow(h, SW_HIDE);
                SetWindowLongPtrW(h, GWL_EXSTYLE, ex & !(WS_EX_TOOLWINDOW as isize));
            }
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
        }
    }

    pub fn is_minimized(hwnd: isize) -> bool {
        hwnd != 0 && unsafe { IsIconic(hwnd as HWND) } != 0
    }

    /// Both window icons from the theme's PNG: the small one (title bar) and the big one (taskbar,
    /// Alt+Tab). egui only sets the small one, so the taskbar kept the exe's NEON icon.
    pub fn set_icons(hwnd: isize, png: &[u8]) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            for (which, size) in [(ICON_SMALL, GetSystemMetrics(SM_CXSMICON)), (ICON_BIG, GetSystemMetrics(SM_CXICON).max(32))] {
                let h = CreateIconFromResourceEx(png.as_ptr(), png.len() as u32, 1, 0x0003_0000, size, size, LR_DEFAULTCOLOR);
                if !h.is_null() {
                    let old = SendMessageW(hwnd as HWND, WM_SETICON, which as usize, h as isize);
                    if old != 0 {
                        DestroyIcon(old as HICON);
                    }
                }
            }
        }
    }

    const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const RUN_NAME: &str = "Pixel Neon Switch Pro 2";

    pub fn autostart_on() -> bool {
        use windows_sys::Win32::System::Registry::*;
        unsafe {
            let mut hk: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), 0, KEY_QUERY_VALUE, &mut hk) != 0 {
                return false;
            }
            let mut size = 0u32;
            let r = RegQueryValueExW(hk, wide(RUN_NAME).as_ptr(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), &mut size);
            RegCloseKey(hk);
            r == 0
        }
    }

    pub fn set_autostart(on: bool) -> bool {
        use windows_sys::Win32::System::Registry::*;
        unsafe {
            let mut hk: HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), 0, KEY_SET_VALUE | KEY_QUERY_VALUE, &mut hk) != 0 {
                return false;
            }
            let name = wide(RUN_NAME);
            let ok = if on {
                let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
                // --tray, like every app of the lab: started by Windows, it waits hidden near the clock.
                let data = wide(&format!("\"{exe}\" --tray"));
                RegSetValueExW(hk, name.as_ptr(), 0, REG_SZ, data.as_ptr() as *const u8, (data.len() * 2) as u32) == 0
            } else {
                let r = RegDeleteValueW(hk, name.as_ptr());
                r == 0 || r == 2
            };
            RegCloseKey(hk);
            ok
        }
    }

    /// The Windows "Open" dialog for a game's program. Returns its file name, lower case.
    pub fn pick_exe(owner: isize) -> Option<String> {
        use windows_sys::Win32::UI::Controls::Dialogs::*;
        let mut file = vec![0u16; 4096];
        let filter: Vec<u16> = "Programs (*.exe)\0*.exe\0All files\0*.*\0\0".encode_utf16().collect();
        let title = wide("Add a game");
        unsafe {
            let mut ofn: OPENFILENAMEW = std::mem::zeroed();
            ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
            ofn.hwndOwner = owner as HWND;
            ofn.lpstrFilter = filter.as_ptr();
            ofn.lpstrFile = file.as_mut_ptr();
            ofn.nMaxFile = file.len() as u32;
            ofn.lpstrTitle = title.as_ptr();
            ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
            if GetOpenFileNameW(&mut ofn) == 0 {
                return None;
            }
        }
        let end = file.iter().position(|&c| c == 0).unwrap_or(0);
        let path = String::from_utf16_lossy(&file[..end]);
        path.rsplit(['\\', '/']).next().map(|s| s.to_lowercase()).filter(|s| !s.is_empty())
    }

    /// The Windows "Open" dialog for a program to start (macro step or mapping). Full path.
    pub fn pick_program(owner: isize) -> Option<String> {
        use windows_sys::Win32::UI::Controls::Dialogs::*;
        let mut file = vec![0u16; 4096];
        let filter: Vec<u16> = "Programs and shortcuts (*.exe;*.lnk;*.bat)\0*.exe;*.lnk;*.bat\0All files\0*.*\0\0".encode_utf16().collect();
        let title = wide("Choose a program");
        unsafe {
            let mut ofn: OPENFILENAMEW = std::mem::zeroed();
            ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
            ofn.hwndOwner = owner as HWND;
            ofn.lpstrFilter = filter.as_ptr();
            ofn.lpstrFile = file.as_mut_ptr();
            ofn.nMaxFile = file.len() as u32;
            ofn.lpstrTitle = title.as_ptr();
            ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER;
            if GetOpenFileNameW(&mut ofn) == 0 {
                return None;
            }
        }
        let end = file.iter().position(|&c| c == 0).unwrap_or(0);
        Some(String::from_utf16_lossy(&file[..end])).filter(|s| !s.is_empty())
    }

    /// One window at a time: two would fight over the controllers. A second start shows the first.
    pub fn first_instance() -> bool {
        use windows_sys::Win32::System::Threading::CreateMutexW;
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 1, wide("Local\\PixelNeonSwitchPro2OnlyOne").as_ptr());
            if h.is_null() {
                return true;
            }
            if GetLastError() == 183 {
                // The first copy may have no window (near the clock): it opens one when asked.
                if !set_event(SHOW_EVENT) {
                    let w = FindWindowW(std::ptr::null(), wide("Pixel Neon Switch Pro 2").as_ptr());
                    if !w.is_null() {
                        ShowWindow(w, SW_RESTORE);
                        SetForegroundWindow(w);
                    }
                }
                return false;
            }
            std::mem::forget(h);
            true
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn pad(_slot: u32) -> Option<Pad> {
        None
    }
    pub fn rumble(_slot: u32, _l: u16, _r: u16) {}
    pub fn key(_vk: u16, _down: bool) {}
    pub fn mouse_button(_b: MouseBtn, _down: bool) {}
    pub fn mouse_move(_dx: i32, _dy: i32) {}
    pub fn key_is_down(_vk: i32) -> bool {
        false
    }
    pub fn raise_thread_priority() {}
    pub fn timer_1ms(_on: bool) {}
    pub fn foreground_exe() -> String {
        String::new()
    }
    pub fn theme_title_bar(_h: isize, _c: u32, _b: u32, _t: u32, _l: bool) {}
    pub fn show_window(_h: isize) {}
    pub fn wait_for_quit_request() -> bool {
        false
    }
    pub fn wait_for_show_request() -> bool {
        false
    }
    pub fn wake_thread(_tid: u32) {}
    pub fn current_thread_id() -> u32 {
        0
    }
    pub fn pump_messages_until(_done: impl Fn() -> bool) {}
    pub fn is_minimized(_h: isize) -> bool {
        false
    }
    pub fn set_icons(_h: isize, _png: &[u8]) {}
    pub fn close_running(_title: &str) {}
    pub fn held_vks() -> Vec<u16> {
        Vec::new()
    }
    pub fn key_name(vk: u16) -> String {
        format!("0x{vk:02X}")
    }
    pub fn autostart_on() -> bool {
        false
    }
    pub fn set_autostart(_on: bool) -> bool {
        false
    }
    pub fn pick_exe(_owner: isize) -> Option<String> {
        None
    }
    pub fn pick_program(_owner: isize) -> Option<String> {
        None
    }
    pub fn first_instance() -> bool {
        true
    }
}

pub use imp::*;
