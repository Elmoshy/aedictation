use std::sync::mpsc::Sender;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    OpenSettings,
    CopyLast,
    OpenLog,
    Exit,
}

pub struct TrayIcon {
    #[cfg(windows)]
    hwnd: usize,
}

impl TrayIcon {
    pub fn start(tx: Sender<TrayEvent>, has_history: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
        #[cfg(windows)]
        {
            let (hwnd_tx, hwnd_rx) = std::sync::mpsc::channel::<usize>();
            std::thread::Builder::new()
                .name("aedictation-tray".into())
                .spawn(move || win32::run_tray(tx, has_history, hwnd_tx))
                .expect("failed to spawn tray thread");
            let hwnd = hwnd_rx.recv().unwrap_or(0);
            Self { hwnd }
        }
        #[cfg(not(windows))]
        {
            let _ = (tx, has_history);
            Self {}
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.hwnd != 0 {
            use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
            unsafe {
                PostMessageW(self.hwnd as _, WM_CLOSE, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
mod win32 {
    use super::TrayEvent;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::Sender;
    use std::sync::{Arc, OnceLock};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
        DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, LoadIconW, PostQuitMessage,
        RegisterClassW, SetForegroundWindow, TrackPopupMenu, TranslateMessage, IDI_APPLICATION,
        MF_SEPARATOR, MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_DESTROY, WM_LBUTTONDBLCLK, WM_RBUTTONUP, WNDCLASSW,
    };

    const WM_TRAY: u32 = WM_APP + 100;
    const CMD_COPY_LAST: usize = 1001;
    const CMD_SETTINGS: usize = 1002;
    const CMD_LOG: usize = 1003;
    const CMD_EXIT: usize = 1004;

    struct TrayCtx {
        tx: Sender<TrayEvent>,
        has_history: Arc<AtomicBool>,
    }

    static TRAY_CTX: OnceLock<TrayCtx> = OnceLock::new();

    pub fn run_tray(tx: Sender<TrayEvent>, has_history: Arc<AtomicBool>, hwnd_tx: Sender<usize>) {
        let _ = TRAY_CTX.set(TrayCtx { tx, has_history });

        unsafe {
            let class_name: Vec<u16> = "AEDictationTrayClass\0".encode_utf16().collect();
            let hinst = GetModuleHandleW(ptr::null());
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(tray_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: ptr::null_mut(),
                hCursor: ptr::null_mut(),
                hbrBackground: ptr::null_mut(),
                lpszMenuName: ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null(),
            );
            let _ = hwnd_tx.send(hwnd as usize);

            // Load embedded icon resource #1 (from build.rs winres) or fall back to app icon
            let mut hicon = LoadIconW(hinst, 1 as *const u16);
            let loaded_custom = !hicon.is_null();
            if !loaded_custom {
                hicon = LoadIconW(ptr::null_mut(), IDI_APPLICATION);
            }

            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY;
            nid.hIcon = hicon;

            let tip: Vec<u16> = "AEDictation".encode_utf16().collect();
            let copy_len = tip.len().min(nid.szTip.len() - 1);
            nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);

            Shell_NotifyIconW(NIM_ADD, &nid);

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            Shell_NotifyIconW(NIM_DELETE, &nid);
            if loaded_custom {
                DestroyIcon(hicon);
            }
            DestroyWindow(hwnd);
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TRAY => {
                let ev = lparam as u32;
                if ev == WM_LBUTTONDBLCLK {
                    if let Some(ctx) = TRAY_CTX.get() {
                        let _ = ctx.tx.send(TrayEvent::OpenSettings);
                    }
                    return 0;
                }
                if ev == WM_RBUTTONUP {
                    show_menu(hwnd);
                    return 0;
                }
                0
            }
            WM_CLOSE => {
                PostQuitMessage(0);
                0
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn show_menu(hwnd: HWND) {
        let Some(ctx) = TRAY_CTX.get() else {
            return;
        };
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }

        if ctx.has_history.load(Ordering::SeqCst) {
            let txt: Vec<u16> = "Copy Last Transcript\0".encode_utf16().collect();
            AppendMenuW(menu, MF_STRING, CMD_COPY_LAST, txt.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        }

        let settings_txt: Vec<u16> = "Open Settings\0".encode_utf16().collect();
        let log_txt: Vec<u16> = "Open Log File\0".encode_utf16().collect();
        let exit_txt: Vec<u16> = "Exit AEDictation\0".encode_utf16().collect();

        AppendMenuW(menu, MF_STRING, CMD_SETTINGS, settings_txt.as_ptr());
        AppendMenuW(menu, MF_STRING, CMD_LOG, log_txt.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        AppendMenuW(menu, MF_STRING, CMD_EXIT, exit_txt.as_ptr());

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            hwnd,
            ptr::null(),
        );
        DestroyMenu(menu);

        match cmd as usize {
            CMD_COPY_LAST => {
                let _ = ctx.tx.send(TrayEvent::CopyLast);
            }
            CMD_SETTINGS => {
                let _ = ctx.tx.send(TrayEvent::OpenSettings);
            }
            CMD_LOG => {
                let _ = ctx.tx.send(TrayEvent::OpenLog);
            }
            CMD_EXIT => {
                let _ = ctx.tx.send(TrayEvent::Exit);
            }
            _ => {}
        }
    }
}
