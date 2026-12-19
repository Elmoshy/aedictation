use std::time::Duration;

#[cfg(windows)]
pub fn send_key(vk: u8, up: bool, extended: bool) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        keybd_event, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    };
    let flags = (if up { KEYEVENTF_KEYUP } else { 0 })
        | (if extended { KEYEVENTF_EXTENDEDKEY } else { 0 });
    unsafe {
        keybd_event(vk, 0, flags, 0);
    }
}

#[cfg(not(windows))]
pub fn send_key(_vk: u8, _up: bool, _extended: bool) {}

pub fn send_media(name: &str) {
    let vk: u8 = match name {
        "Next" => 0xB0,
        "Prev" => 0xB1,
        "Stop" => 0xB2,
        "Mute" => 0xAD,
        "VolDown" => 0xAE,
        "VolUp" => 0xAF,
        _ => 0xB3, // PlayPause
    };
    send_key(vk, false, true);
    send_key(vk, true, true);
}

#[cfg(windows)]
pub fn open_target(target: &str) -> Result<(), String> {
    use std::ptr;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = format!("{target}\0").encode_utf16().collect();
    let res = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if res <= 32 {
        Err(format!("Failed to open '{target}' (code {res})"))
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
pub fn open_target(_target: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
pub fn set_clipboard_text(text: &str) -> bool {
    use std::ptr;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    const CF_UNICODETEXT: u32 = 13;

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * 2;

    unsafe {
        if OpenClipboard(ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let hmem = GlobalAlloc(GMEM_MOVEABLE, byte_len);
        if hmem.is_null() {
            CloseClipboard();
            return false;
        }
        let dst = GlobalLock(hmem) as *mut u16;
        if dst.is_null() {
            CloseClipboard();
            return false;
        }
        ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        GlobalUnlock(hmem);
        let ok = !SetClipboardData(CF_UNICODETEXT, hmem).is_null();
        CloseClipboard();
        ok
    }
}

#[cfg(windows)]
pub fn get_clipboard_text() -> Option<String> {
    use std::ptr;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;

    unsafe {
        if OpenClipboard(ptr::null_mut()) == 0 {
            return None;
        }
        let hdata = GetClipboardData(CF_UNICODETEXT);
        if hdata.is_null() {
            CloseClipboard();
            return None;
        }
        let ptr_u16 = GlobalLock(hdata) as *const u16;
        if ptr_u16.is_null() {
            CloseClipboard();
            return None;
        }
        let mut len = 0usize;
        while *ptr_u16.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr_u16, len);
        let s = String::from_utf16_lossy(slice);
        GlobalUnlock(hdata);
        CloseClipboard();
        Some(s)
    }
}

#[cfg(not(windows))]
pub fn set_clipboard_text(_text: &str) -> bool {
    false
}

#[cfg(not(windows))]
pub fn get_clipboard_text() -> Option<String> {
    None
}

/// Saves the previous clipboard text, writes `text`, sends Ctrl+V, and restores the previous text.
pub fn paste_text(text: &str) {
    let old_text = get_clipboard_text();
    for _ in 0..5 {
        if set_clipboard_text(text) {
            break;
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    std::thread::sleep(Duration::from_millis(120));

    // Ctrl down, V down, V up, Ctrl up
    send_key(0x11, false, false);
    send_key(0x56, false, false);
    send_key(0x56, true, false);
    send_key(0x11, true, false);

    std::thread::sleep(Duration::from_millis(400));
    if let Some(prev) = old_text {
        let _ = set_clipboard_text(&prev);
    }
}

// ---------- Windows Startup Registry ----------

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
const VALUE_NAME: &str = "AEDictation\0";

#[cfg(windows)]
pub fn is_startup_enabled() -> bool {
    use std::ptr;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };
    let subkey: Vec<u16> = RUN_KEY.encode_utf16().collect();
    let val_name: Vec<u16> = VALUE_NAME.encode_utf16().collect();
    unsafe {
        let mut hkey: HKEY = ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut cb: u32 = 0;
        let exists = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut cb,
        ) == 0;
        RegCloseKey(hkey);
        exists
    }
}

#[cfg(windows)]
pub fn set_startup_enabled(enable: bool) {
    use std::ptr;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_WRITE, REG_SZ,
    };
    let subkey: Vec<u16> = RUN_KEY.encode_utf16().collect();
    let val_name: Vec<u16> = VALUE_NAME.encode_utf16().collect();
    unsafe {
        let mut hkey: HKEY = ptr::null_mut();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            ptr::null(),
            0,
            KEY_WRITE,
            ptr::null(),
            &mut hkey,
            ptr::null_mut(),
        ) != 0
        {
            crate::logger::write("startup toggle failed: cannot open Run key");
            return;
        }
        if enable {
            let exe = std::env::current_exe()
                .map(|p| format!("\"{}\"", p.display()))
                .unwrap_or_default();
            let wide: Vec<u16> = exe.encode_utf16().chain(std::iter::once(0)).collect();
            let byte_len = (wide.len() * 2) as u32;
            RegSetValueExW(
                hkey,
                val_name.as_ptr(),
                0,
                REG_SZ,
                wide.as_ptr() as *const u8,
                byte_len,
            );
        } else {
            RegDeleteValueW(hkey, val_name.as_ptr());
        }
        RegCloseKey(hkey);
    }
}

#[cfg(not(windows))]
pub fn is_startup_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_startup_enabled(_enable: bool) {}
