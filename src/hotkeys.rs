use crate::models::ActionItem;
use std::collections::HashSet;
use std::sync::mpsc::Sender;

#[derive(Debug, Clone)]
pub enum HotkeyEvent {
    Triggered(ActionItem),
    EscapePressed,
}

#[derive(Debug, Clone)]
pub struct HotkeyRegistrationStatus {
    pub id: String,
    pub kind: String,
    pub text: String,
}

pub enum HotkeyCmd {
    RegisterAll(Vec<ActionItem>),
    RegisterEscape,
    UnregisterEscape,
    Shutdown,
}

pub struct HotkeyService {
    cmd_tx: Option<Sender<HotkeyCmd>>,
    #[cfg(windows)]
    hwnd: usize,
}

impl HotkeyService {
    pub fn start(event_tx: Sender<HotkeyEvent>) -> Self {
        let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<HotkeyCmd>();

        #[cfg(windows)]
        {
            let (hwnd_tx, hwnd_rx) = std::sync::mpsc::channel::<usize>();
            std::thread::Builder::new()
                .name("aedictation-hotkeys".into())
                .spawn(move || win32::run_loop(event_tx, cmd_rx, hwnd_tx))
                .expect("failed to spawn hotkey thread");
            let hwnd = hwnd_rx.recv().unwrap_or(0);
            Self {
                cmd_tx: Some(cmd_tx),
                hwnd,
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (event_tx, cmd_rx);
            Self {
                cmd_tx: Some(cmd_tx),
            }
        }
    }

    pub fn register_all(&self, items: Vec<ActionItem>) {
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(HotkeyCmd::RegisterAll(items));
        }
        self.wake();
    }

    pub fn register_escape_cancel(&self) {
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(HotkeyCmd::RegisterEscape);
        }
        self.wake();
    }

    pub fn unregister_escape_cancel(&self) {
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(HotkeyCmd::UnregisterEscape);
        }
        self.wake();
    }

    fn wake(&self) {
        #[cfg(windows)]
        if self.hwnd != 0 {
            use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};
            unsafe {
                PostMessageW(self.hwnd as _, WM_APP + 1, 0, 0);
            }
        }
    }
}

impl Drop for HotkeyService {
    fn drop(&mut self) {
        if let Some(ref tx) = self.cmd_tx {
            let _ = tx.send(HotkeyCmd::Shutdown);
        }
        self.wake();
    }
}

pub fn validate_actions(items: &mut [ActionItem]) {
    let mut seen: HashSet<i64> = HashSet::new();
    for a in items.iter_mut() {
        if a.vk == 0 {
            a.status_kind = "warn".into();
            a.status = "No shortcut set".into();
        } else if is_modifier_only(a.vk) {
            a.status_kind = "bad".into();
            a.status = "Use a regular key with the modifier (not modifier alone)".into();
        } else if is_reserved(a) {
            a.status_kind = "bad".into();
            a.status = "This shortcut is reserved by Windows".into();
        } else {
            let key = ((a.mods as i64) << 32) | (a.vk as u32 as i64);
            if !seen.insert(key) {
                a.status_kind = "bad".into();
                a.status = "Duplicate shortcut".into();
            } else if a.mods == 0 && is_typing_key(a.vk) {
                a.status_kind = "warn".into();
                a.status =
                    "Active, but blocks this key globally. Consider adding Ctrl or Alt.".into();
            } else {
                a.status_kind = "ok".into();
                a.status = "Active ✓".into();
            }
        }
    }
}

fn is_modifier_only(vk: i32) -> bool {
    matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
}

fn is_typing_key(vk: i32) -> bool {
    matches!(vk, 0x30..=0x39 | 0x41..=0x5A | 0x20 | 0x0D)
}

fn is_reserved(a: &ActionItem) -> bool {
    (a.vk == 0x4C && a.mods == 8) || (a.vk == 0x2E && a.mods == 3)
}

#[cfg(windows)]
mod win32 {
    use super::*;
    use std::collections::HashMap;
    use std::ptr;
    use std::sync::{Mutex, OnceLock};
    use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        GetMessageW, PostQuitMessage, RegisterClassW, SetWindowsHookExW, TranslateMessage,
        UnhookWindowsHookEx, HHOOK, HWND_MESSAGE, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_APP,
        WM_HOTKEY, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WNDCLASSW,
    };

    const ESCAPE_HOTKEY_ID: i32 = 9999;
    const VK_ESCAPE: u32 = 0x1B;
    const WM_WAKE: u32 = WM_APP + 1;

    struct HookState {
        hook: isize,
        hooked: Vec<ActionItem>,
        swallowed: HashSet<i32>,
        tx: Option<Sender<HotkeyEvent>>,
    }

    fn hook_state() -> &'static Mutex<HookState> {
        static STATE: OnceLock<Mutex<HookState>> = OnceLock::new();
        STATE.get_or_init(|| {
            Mutex::new(HookState {
                hook: 0,
                hooked: Vec::new(),
                swallowed: HashSet::new(),
                tx: None,
            })
        })
    }

    struct LocalState {
        hwnd: HWND,
        reg: HashMap<i32, ActionItem>,
        escape_registered: bool,
        tx: Sender<HotkeyEvent>,
    }

    pub fn run_loop(
        event_tx: Sender<HotkeyEvent>,
        cmd_rx: std::sync::mpsc::Receiver<HotkeyCmd>,
        hwnd_tx: Sender<usize>,
    ) {
        unsafe {
            let class_name: Vec<u16> = "AEDictationHotkeysClass\0".encode_utf16().collect();
            let hinst = GetModuleHandleW(ptr::null());
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wnd_proc),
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
                HWND_MESSAGE,
                ptr::null_mut(),
                hinst,
                ptr::null(),
            );
            let _ = hwnd_tx.send(hwnd as usize);

            if let Ok(mut hs) = hook_state().lock() {
                hs.tx = Some(event_tx.clone());
            }

            let mut state = LocalState {
                hwnd,
                reg: HashMap::new(),
                escape_registered: false,
                tx: event_tx,
            };

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_HOTKEY {
                    let id = msg.wParam as i32;
                    if id == ESCAPE_HOTKEY_ID {
                        let _ = state.tx.send(HotkeyEvent::EscapePressed);
                    } else if let Some(item) = state.reg.get(&id) {
                        let _ = state.tx.send(HotkeyEvent::Triggered(item.clone()));
                    }
                    continue;
                }

                if msg.message == WM_WAKE {
                    while let Ok(cmd) = cmd_rx.try_recv() {
                        match cmd {
                            HotkeyCmd::RegisterAll(items) => register_all(&mut state, items),
                            HotkeyCmd::RegisterEscape => {
                                if !state.escape_registered {
                                    state.escape_registered = RegisterHotKey(
                                        state.hwnd,
                                        ESCAPE_HOTKEY_ID,
                                        MOD_NOREPEAT,
                                        VK_ESCAPE,
                                    ) != 0;
                                }
                            }
                            HotkeyCmd::UnregisterEscape => {
                                if state.escape_registered {
                                    UnregisterHotKey(state.hwnd, ESCAPE_HOTKEY_ID);
                                    state.escape_registered = false;
                                }
                            }
                            HotkeyCmd::Shutdown => {
                                unregister_all(&mut state);
                                if state.escape_registered {
                                    UnregisterHotKey(state.hwnd, ESCAPE_HOTKEY_ID);
                                    state.escape_registered = false;
                                }
                                DestroyWindow(state.hwnd);
                                PostQuitMessage(0);
                                return;
                            }
                        }
                    }
                    continue;
                }

                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            unregister_all(&mut state);
            DestroyWindow(state.hwnd);
        }
    }

    unsafe fn unregister_all(state: &mut LocalState) {
        for id in state.reg.keys() {
            UnregisterHotKey(state.hwnd, *id);
        }
        state.reg.clear();

        if let Ok(mut hs) = hook_state().lock() {
            hs.hooked.clear();
            hs.swallowed.clear();
            if hs.hook != 0 {
                UnhookWindowsHookEx(hs.hook as HHOOK);
                hs.hook = 0;
            }
        }
    }

    unsafe fn register_all(state: &mut LocalState, items: Vec<ActionItem>) {
        unregister_all(state);
        let mut id = 1i32;
        let mut seen: HashSet<i64> = HashSet::new();
        let mut fallback: Vec<ActionItem> = Vec::new();

        for a in items {
            if a.vk == 0 || is_modifier_only(a.vk) || is_reserved(&a) {
                continue;
            }
            let key = ((a.mods as i64) << 32) | (a.vk as u32 as i64);
            if !seen.insert(key) {
                continue;
            }

            let ok = RegisterHotKey(
                state.hwnd,
                id,
                (a.mods as u32) | MOD_NOREPEAT,
                a.vk as u32,
            ) != 0;
            if ok {
                state.reg.insert(id, a);
                id += 1;
            } else {
                let err = GetLastError();
                crate::logger::write(&format!(
                    "hotkey {} taken (err {err}), using fallback hook",
                    a.shortcut_text()
                ));
                fallback.push(a);
            }
        }

        if !fallback.is_empty() {
            if let Ok(mut hs) = hook_state().lock() {
                hs.hooked = fallback;
                if hs.hook == 0 {
                    let hinst = GetModuleHandleW(ptr::null());
                    let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(ll_hook_proc), hinst, 0);
                    hs.hook = h as isize;
                }
            }
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    unsafe extern "system" fn ll_hook_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code >= 0 && lparam != 0 {
            let msg = wparam as u32;
            let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
            let vk = kb.vkCode as i32;
            if let Ok(mut hs) = hook_state().lock() {
                if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
                    let mods = current_mods();
                    if let Some(item) = hs.hooked.iter().find(|a| a.vk == vk && a.mods == mods).cloned() {
                        hs.swallowed.insert(vk);
                        if let Some(ref tx) = hs.tx {
                            let _ = tx.send(HotkeyEvent::Triggered(item));
                        }
                        return 1;
                    }
                } else if (msg == WM_KEYUP || msg == WM_SYSKEYUP) && hs.swallowed.remove(&vk) {
                    return 1;
                }
            }
        }
        CallNextHookEx(ptr::null_mut(), code, wparam, lparam)
    }

    unsafe fn current_mods() -> i32 {
        let mut m = 0i32;
        if (GetAsyncKeyState(0x12) as u16 & 0x8000) != 0 {
            m |= 1;
        }
        if (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0 {
            m |= 2;
        }
        if (GetAsyncKeyState(0x10) as u16 & 0x8000) != 0 {
            m |= 4;
        }
        if (GetAsyncKeyState(0x5B) as u16 & 0x8000) != 0
            || (GetAsyncKeyState(0x5C) as u16 & 0x8000) != 0
        {
            m |= 8;
        }
        m
    }
}
