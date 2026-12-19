# AEDictation (100% Native Rust)

A lightweight, **100% pure Rust** port of [Elmoshy/aedictation](https://github.com/Elmoshy/aedictation) — native Windows tray dictation for **Arabic and English** with **zero .NET runtime required**.

## Features Ported 1:1
- **Speech Providers**: Google Gemini (`gemini-transcribe-1` + fallback), Groq Whisper (`whisper-large-v3-turbo`), Deepgram Nova-3 (`nova-3`), OpenAI (`gpt-transcribe`, `gpt-4o-mini-transcribe`, `gpt-4o-transcribe`, `whisper-1`).
- **Strict Language Lock**: `ar` (Arabic only / Egyptian dialect), `en` (English only), `ar-en` (bilingual).
- **Automatic Provider Fallback**: Retries transient failures and falls back across configured providers.
- **Audio Capture (`src/audio.rs`)**: Windows `waveIn` 16 kHz mono 16-bit PCM capture, device enumeration, peak meter, configurable silence auto-stop (0.8 / 1.2 / 1.8 / 2.5s / Off), leading & trailing silence trimming, WAV header builder.
- **Global Hotkeys (`src/hotkeys.rs`)**: Win32 `RegisterHotKey` message-only window with automatic `WH_KEYBOARD_LL` fallback hook and transient `Escape` cancel hotkey.
- **Clipboard Pasting & Media Controls (`src/system.rs`)**: Saves & restores clipboard text around `Ctrl+V`, sends media keys, launches apps/files/URLs via `ShellExecuteW`, manages Windows startup registry key.
- **DPAPI Security & Atomic Settings (`src/secret.rs`, `src/models.rs`)**: 100% backwards-compatible with `%APPDATA%\AEDictation\settings.json` (`dpapi:` encryption via Windows `crypt32`, atomic `.tmp`/`.bak` writes, legacy field migration).
- **System Tray (`src/tray.rs`)**: Native Win32 `Shell_NotifyIconW` tray icon with right-click popup menu (Copy Last Transcript, Open Settings, Open Log File, Exit).
- **Glacial Frost UI (`src/ui/`)**: `egui`/`eframe` dark & light themes, floating click-through 18-bar waveform pill indicator (recording, timer, spinner, done, error shake), collapsible Settings sidebar (Provider, Language, Audio, Shortcuts, History, About, Test Key, Update Check).

## Build on Windows

Prerequisites: [Rust](https://rustup.rs/) (MSVC toolchain) on Windows 10/11.

```powershell
cargo build --release --target x86_64-pc-windows-msvc
```

The standalone executable will be generated at:
`target\x86_64-pc-windows-msvc\release\AEDictation.exe`

You can run it with `AEDictation.exe --settings` to open the Settings window immediately.

## Build Installer (Inno Setup 6)

```powershell
Copy-Item "target\x86_64-pc-windows-msvc\release\AEDictation.exe" "out\AEDictation.exe" -Force
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" "installer\aedictation.iss"
```

## License

MIT License (same as upstream `Elmoshy/aedictation`).
