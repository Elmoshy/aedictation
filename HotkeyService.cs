using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Interop;

namespace AEDictation
{
    /// <summary>
    /// Registers every action's hotkey with RegisterHotKey. If Windows refuses
    /// (taken by another app) it falls back to a low level keyboard hook and
    /// tells the UI exactly which mode each shortcut is in.
    /// Also supports a transient global Escape hotkey while recording or transcribing.
    /// </summary>
    public sealed class HotkeyService : IDisposable
    {
        private const int WM_HOTKEY = 0x0312;
        private const uint NOREPEAT = 0x4000;
        private const int WH_KEYBOARD_LL = 13;
        private const int EscapeHotkeyId = 9999;
        private const uint VK_ESCAPE = 0x1B;

        private delegate IntPtr LowLevelProc(int code, IntPtr wParam, IntPtr lParam);

        private readonly HwndSource _src;
        private readonly Dictionary<int, ActionItem> _reg = new Dictionary<int, ActionItem>();
        private readonly List<ActionItem> _hooked = new List<ActionItem>();
        private readonly HashSet<int> _swallowed = new HashSet<int>();
        private LowLevelProc _proc;
        private IntPtr _hook = IntPtr.Zero;
        private bool _escapeRegistered;

        public event Action<ActionItem> Triggered;
        public event Action EscapePressed;

        public HotkeyService()
        {
            var p = new HwndSourceParameters("AEDictationHotkeys")
            {
                ParentWindow = new IntPtr(-3),   // HWND_MESSAGE: invisible message-only window
                WindowStyle = 0
            };
            _src = new HwndSource(p);
            _src.AddHook(WndProc);
        }

        public void RegisterEscapeCancel()
        {
            if (_escapeRegistered) return;
            _escapeRegistered = RegisterHotKey(_src.Handle, EscapeHotkeyId, NOREPEAT, VK_ESCAPE);
        }

        public void UnregisterEscapeCancel()
        {
            if (!_escapeRegistered) return;
            UnregisterHotKey(_src.Handle, EscapeHotkeyId);
            _escapeRegistered = false;
        }

        public void RegisterAll(IEnumerable<ActionItem> items)
        {
            UnregisterAll();
            int id = 1;
            var seen = new HashSet<long>();

            foreach (var a in items)
            {
                if (a.Vk == 0) { Set(a, "warn", "No shortcut set"); continue; }
                if (IsModifierOnly(a.Vk)) { Set(a, "bad", "Use a regular key with the modifier (not modifier alone)"); continue; }
                if (IsReserved(a)) { Set(a, "bad", "This shortcut is reserved by Windows"); continue; }

                long key = ((long)a.Mods << 32) | (uint)a.Vk;
                if (!seen.Add(key)) { Set(a, "bad", "Duplicate shortcut"); continue; }

                if (RegisterHotKey(_src.Handle, id, (uint)a.Mods | NOREPEAT, (uint)a.Vk))
                {
                    _reg[id] = a;
                    id++;
                    if (a.Mods == 0 && IsTypingKey(a.Vk))
                        Set(a, "warn", "Active, but blocks this key globally. Consider adding Ctrl or Alt.");
                    else
                        Set(a, "ok", "Active ✓");
                }
                else
                {
                    int err = Marshal.GetLastWin32Error();
                    _hooked.Add(a);
                    Set(a, "warn", err == 1409
                        ? "Taken by another app — using fallback hook (may conflict)"
                        : "Active via fallback hook");
                }
            }
            if (_hooked.Count > 0) InstallHook();
        }

        public void UnregisterAll()
        {
            foreach (var kv in _reg) UnregisterHotKey(_src.Handle, kv.Key);
            _reg.Clear();
            _hooked.Clear();
            _swallowed.Clear();
            if (_hook != IntPtr.Zero) { UnhookWindowsHookEx(_hook); _hook = IntPtr.Zero; }
        }

        private static void Set(ActionItem a, string kind, string text)
        {
            a.StatusKind = kind;
            a.Status = text;
        }

        private static bool IsModifierOnly(int vk)
        {
            return vk == 0x10 || vk == 0x11 || vk == 0x12 || vk == 0x5B || vk == 0x5C ||
                   (vk >= 0xA0 && vk <= 0xA5);
        }

        private static bool IsTypingKey(int vk)
        {
            return (vk >= 0x30 && vk <= 0x39) || (vk >= 0x41 && vk <= 0x5A) || vk == 0x20 || vk == 0x0D;
        }

        private static bool IsReserved(ActionItem a)
        {
            return (a.Vk == 0x4C && a.Mods == 8) ||      // Win+L
                   (a.Vk == 0x2E && a.Mods == 3);        // Ctrl+Alt+Del
        }

        private IntPtr WndProc(IntPtr hwnd, int msg, IntPtr wParam, IntPtr lParam, ref bool handled)
        {
            if (msg == WM_HOTKEY)
            {
                int id = wParam.ToInt32();
                if (id == EscapeHotkeyId)
                {
                    handled = true;
                    EscapePressed?.Invoke();
                    return IntPtr.Zero;
                }
                if (_reg.TryGetValue(id, out var a))
                {
                    handled = true;
                    Triggered?.Invoke(a);
                }
            }
            return IntPtr.Zero;
        }

        private void InstallHook()
        {
            if (_hook != IntPtr.Zero) return;
            _proc = HookCb;
            _hook = SetWindowsHookEx(WH_KEYBOARD_LL, _proc, GetModuleHandle(null), 0);
        }

        private IntPtr HookCb(int code, IntPtr wParam, IntPtr lParam)
        {
            if (code >= 0)
            {
                int msg = wParam.ToInt32();
                int vk = Marshal.ReadInt32(lParam);
                if (msg == 0x100 || msg == 0x104)
                {
                    int mods = CurrentMods();
                    foreach (var a in _hooked)
                    {
                        if (a.Vk == vk && a.Mods == mods)
                        {
                            _swallowed.Add(vk);
                            var item = a;
                            Application.Current.Dispatcher.BeginInvoke(new Action(() => Triggered?.Invoke(item)));
                            return new IntPtr(1);
                        }
                    }
                }
                else if ((msg == 0x101 || msg == 0x105) && _swallowed.Remove(vk))
                {
                    return new IntPtr(1);
                }
            }
            return CallNextHookEx(_hook, code, wParam, lParam);
        }

        private static int CurrentMods()
        {
            int m = 0;
            if ((GetAsyncKeyState(0x12) & 0x8000) != 0) m |= 1;
            if ((GetAsyncKeyState(0x11) & 0x8000) != 0) m |= 2;
            if ((GetAsyncKeyState(0x10) & 0x8000) != 0) m |= 4;
            if ((GetAsyncKeyState(0x5B) & 0x8000) != 0 || (GetAsyncKeyState(0x5C) & 0x8000) != 0) m |= 8;
            return m;
        }

        public void Dispose()
        {
            UnregisterEscapeCancel();
            UnregisterAll();
            _src.Dispose();
        }

        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool RegisterHotKey(IntPtr hWnd, int id, uint fsModifiers, uint vk);
        [DllImport("user32.dll")]
        private static extern bool UnregisterHotKey(IntPtr hWnd, int id);
        [DllImport("user32.dll", SetLastError = true)]
        private static extern IntPtr SetWindowsHookEx(int idHook, LowLevelProc lpfn, IntPtr hMod, uint dwThreadId);
        [DllImport("user32.dll")]
        private static extern bool UnhookWindowsHookEx(IntPtr hhk);
        [DllImport("user32.dll")]
        private static extern IntPtr CallNextHookEx(IntPtr hhk, int nCode, IntPtr wParam, IntPtr lParam);
        [DllImport("user32.dll")]
        private static extern short GetAsyncKeyState(int vKey);
        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
        private static extern IntPtr GetModuleHandle(string lpModuleName);
    }
}
