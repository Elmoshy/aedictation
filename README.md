<div align="center">
  <img src="Assets/icon_256.png" width="112" height="112" alt="AEDictation app icon" />

  <h1>AEDictation</h1>
  <p><strong>Speak naturally. Type instantly.</strong></p>
  <p>A lightweight, native Windows dictation companion for Arabic and English — available wherever you can type.</p>

  <p>
    <a href="https://github.com/Elmoshy/aedictation/releases/latest"><img src="https://img.shields.io/github/v/release/Elmoshy/aedictation?style=for-the-badge&color=0F766E&label=LATEST%20RELEASE" alt="Latest release" /></a>
    <a href="https://github.com/Elmoshy/aedictation/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/Elmoshy/aedictation/build.yml?style=for-the-badge&label=BUILD" alt="Build status" /></a>
    <a href="LICENSE"><img src="https://img.shields.io/github/license/Elmoshy/aedictation?style=for-the-badge&color=2563EB" alt="MIT license" /></a>
  </p>
  <p>
    <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?style=flat-square&logo=windows" alt="Windows 10 and 11" />
    <img src="https://img.shields.io/badge/.NET-8%20WPF-512BD4?style=flat-square&logo=dotnet" alt=".NET 8 WPF" />
    <img src="https://img.shields.io/badge/Architecture-x64-64748B?style=flat-square" alt="x64" />
    <img src="https://img.shields.io/badge/Languages-Arabic%20%7C%20English-0F766E?style=flat-square" alt="Arabic and English" />
  </p>
  <p>
    <a href="#-why-aedictation">Why AEDictation</a> ·
    <a href="#-features">Features</a> ·
    <a href="#-speech-providers">Providers</a> ·
    <a href="#-installation">Installation</a> ·
    <a href="#-privacy--security">Privacy</a> ·
    <a href="#-development">Development</a>
  </p>
</div>

---

## 🎙️ Why AEDictation?

AEDictation turns your voice into text without tying you to a single application. Activate dictation with a global hotkey, speak in your chosen language, and the recognized text is inserted at your current cursor position.

Built as a native Windows utility with a compact desktop footprint, AEDictation is not an always-open browser tab or a heavyweight Electron application. Speech recognition is handled by the cloud provider you select, so there are no large speech models to download or keep running on your PC.

**Designed around three principles:**

- **Your workflow comes first** — dictate into the app you are already using.
- **Language means language** — choose Arabic, English, or bilingual mode instead of relying on unwanted automatic translation.
- **Your provider, your choice** — use your own API key and switch between supported speech engines.

## ✨ Features

### System-wide voice typing
- Global hotkey activation from almost any Windows application.
- Recognized text is pasted at the current cursor position.
- Floating **Glacial Frost** indicator with waveform, recording timer, and processing/error states.
- Instant cancellation with `Escape` while recording or transcribing.
- The transcript is written to the Windows clipboard natively, checked before Ctrl+V (and written again if another app replaced it), then pasted; your previous clipboard text is restored afterwards when it is still unchanged.

### Arabic and English control
- Three language modes: **Arabic**, **English**, and **Arabic + English**.
- Strict single-language handling across supported providers.
- Provider-specific language parameters and transcription instructions.
- Bilingual mode for natural Arabic-English speech without requesting translation.

### Audio capture and processing
- Select a microphone or use the Windows default input device.
- Refresh the available microphone list from Settings.
- Configurable silence auto-stop: 0.8, 1.2, 1.8, or 2.5 seconds, or turn it off.
- Auto-stop waits for speech first, so a quiet room does not end the recording before you start talking.
- A recording stops at three minutes even if you keep speaking.
- Leading and trailing silence trimming before upload.

### Productivity shortcuts
- Add custom shortcuts for launching applications, files, and URLs.
- Calculator shortcut.
- Media controls.
- Keep dictation and everyday actions close to the keyboard.
- If another app already owns a shortcut, the app falls back to a low-level keyboard hook and shows the state of each shortcut. Reserved combinations such as Win+L are refused.

### Tray and startup
- Start with Windows, from Settings or from the installer's startup task.
- Tray menu with Settings, copy the last transcript, retry the last recording, open the log file, and exit.
- Single instance: launching the app again does not start a second copy. Start it with `--settings` to open Settings directly.

### Desktop experience
- Native Windows system-tray workflow.
- Frameless interface with dark and light themes.
- Compact, collapsible settings sidebar.
- Atomic, crash-safe settings writes.
- Last 10 transcripts kept in the app's own local history, with one-click copying and Copy Last that still works after a restart.

### Reliability and diagnostics
- Test an API key from Settings without performing a transcription.
- Check GitHub Releases for available updates.
- Optional automatic provider fallback when a provider is unavailable, rate-limited, overloaded, or times out.
- Brief status notice when fallback is used.
- Transient network errors and 429/5xx responses are retried up to three times before the app switches provider.
- If the selected Gemini model is retired or busy, the app retries with `gemini-3.5-transcribe` and keeps that model.
- **Retry Last Recording** — each recording is saved to `%APPDATA%\AEDictation\last-recording.wav` before the network call. If transcription fails, is cancelled, or the app restarts, the tray menu re-transcribes that recording without speaking again and pastes it into the window you were using. The file is deleted once a transcription succeeds.
- The diagnostic log rotates at 512 KB, keeping one previous file next to it.

## ☁️ Speech providers

Choose a provider in **Settings → Provider**. Each provider has its own API-key field, so you can keep credentials for multiple services and switch whenever you need.

| Provider | Supported model / mode | Best suited for |
|---|---|---|
| **Google Gemini** | `gemini-transcribe-1` | Flexible transcription with a free-tier offering, subject to Google's limits |
| **Groq** | `whisper-large-v3-turbo` | Low-latency transcription |
| **Deepgram** | `nova-3` | Speech recognition with Egyptian Arabic language support |
| **OpenAI** | `gpt-transcribe` | High-quality multilingual transcription |

Provider models, availability, pricing, and free-tier limits can change. Check each provider's current documentation before choosing a model or estimating usage costs.

### Provider notes

- **Gemini** — uses language-specific transcription instructions for Arabic and English. The application includes fallback handling for selected unavailable or temporarily failing model responses.
- **Groq** — uses the Whisper-compatible language parameter to guide transcription.
- **Deepgram** — supports Arabic (including Egyptian Arabic), English, and multilingual modes through its language settings.
- **OpenAI** — supports the transcription models exposed by the application, including `gpt-transcribe`, `gpt-4o-mini-transcribe`, `gpt-4o-transcribe`, and `whisper-1`.

### Automatic provider fallback

Enable **Automatic provider fallback** in Settings to make dictation more resilient.

If the selected provider encounters a supported failure — such as a rate limit, temporary overload, unavailable model, or timeout — AEDictation can try the next configured provider that has a saved API key.

Fallback requires valid credentials for another supported provider. It does not make cloud services or their free tiers unlimited.

## 🌐 Strict language lock

Choose how AEDictation should interpret your speech:

| Mode | Behavior |
|---|---|
| **Arabic** | Requests Arabic transcription rather than translating Arabic speech into English |
| **English** | Requests English transcription |
| **Arabic + English** | Allows both languages in the same spoken input |

Language handling is adapted to each provider. Some engines accept an explicit language parameter, while others use a transcription instruction.

> **Important:** Speech recognition is probabilistic. Language locking guides the provider; it cannot guarantee a perfect transcript in every recording or prevent every recognition error.

### Why provider settings differ

Whisper-based endpoints can behave differently when given an English instruction prompt. In project testing, an English prompt caused Arabic speech to be translated into English in some cases. AEDictation therefore uses the language parameter without that prompt for the relevant Groq and OpenAI modes, helping preserve the spoken language.

## 🚀 Installation

### 1. Download

Open the [latest GitHub Release](https://github.com/Elmoshy/aedictation/releases/latest) and choose one of the available Windows builds.

| Package | Description |
|---|---|
| **AEDictation Setup** | Recommended installer. Adds Start Menu shortcuts and offers optional desktop and startup shortcuts, with an uninstaller |
| **Portable ZIP** | Extract the archive and run `AEDictation.exe` without using the installer |

### 2. Install the .NET runtime

Both packages are framework-dependent and require the **.NET 8 Desktop Runtime (x64)**.

[Download .NET 8 Desktop Runtime](https://dotnet.microsoft.com/en-us/download/dotnet/8.0)

### 3. Configure your provider

1. Launch AEDictation.
2. Open **Settings** from the system-tray icon.
3. Select **Provider**.
4. Choose Gemini, Groq, Deepgram, or OpenAI.
5. Open the provider's API-key page using the links below.
6. Paste your key and select **Test Key**.
7. Choose your dictation language.

### 4. Start dictating

Place the cursor in any text field, activate your configured dictation hotkey, speak, and let AEDictation insert the transcription.

## 🔑 Provider API keys

Create and manage API keys directly with the provider you choose:

| Provider | API key | Documentation |
|---|---|---|
| Google Gemini | [Google AI Studio](https://aistudio.google.com/apikey) | [Gemini API documentation](https://ai.google.dev/gemini-api/docs) |
| Groq | [Groq Console](https://console.groq.com/keys) | [Speech-to-text documentation](https://console.groq.com/docs/speech-to-text) |
| Deepgram | [Deepgram Console](https://console.deepgram.com/) | [Speech-to-text documentation](https://developers.deepgram.com/docs/speech-to-text) |
| OpenAI | [OpenAI Platform](https://platform.openai.com/api-keys) | [Audio API documentation](https://platform.openai.com/docs/guides/speech-to-text) |

API access, billing, rate limits, and free-tier availability are controlled by each provider. An API key is not included with AEDictation.

## 🔒 Privacy & security

AEDictation is designed to keep the application itself out of the business of collecting your data.

- **No application telemetry** — AEDictation does not include an application analytics or telemetry service.
- **Direct provider requests** — audio is sent from your PC to the speech provider you selected; AEDictation does not route it through its own transcription server.
- **Protected API keys** — credentials are encrypted using Windows Data Protection API (DPAPI) and stored in your user profile at `%APPDATA%\AEDictation\settings.json`.
- **Local transcript history** — the last 10 transcripts are kept in `%APPDATA%\AEDictation\history.json` so Copy Last works across restarts; **Clear history** in Settings deletes the file.
- **Local last recording** — the most recent recording is kept as `%APPDATA%\AEDictation\last-recording.wav` so it can be retried, and is deleted as soon as a transcription succeeds.
- **Private logs by default** — transcript text is not written to `dictate.log` unless you explicitly enable the relevant option under Settings → About.

### Understand the cloud processing flow

When you dictate, the audio must be transmitted to the provider you configured so that it can be transcribed. The provider's own privacy policy, retention terms, and data-processing settings apply to that request.

AEDictation does not claim that third-party providers never retain or process submitted audio. Review the provider's terms before sending sensitive information.

### API-key storage

DPAPI protects saved keys for the current Windows user context. A settings file copied to another Windows account or PC will not, by itself, make those encrypted credentials usable there.

## 🖥️ Compatibility

| Requirement | Support |
|---|---|
| Operating system | Windows 10 / Windows 11 |
| Architecture | x64 |
| Runtime | .NET 8 Desktop Runtime |
| Application UI | WPF |
| Network | Internet connection required for cloud transcription |
| Microphone | Any input device available to Windows |

## 🛠️ Development

AEDictation is a .NET 8 WPF application.

### Prerequisites

- Windows 10 or Windows 11.
- .NET 8 SDK.
- Git.

### Clone the repository

```powershell
git clone https://github.com/Elmoshy/aedictation.git
cd aedictation
```

### Publish the Windows application

```powershell
dotnet publish AEDictation.csproj -c Release -r win-x64 -o out
```

### Build the installer

The installer is built with **Inno Setup 6**. After publishing the application, install Inno Setup 6 and run:

```powershell
& "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" "installer\aedictation.iss"
```

### Continuous integration

GitHub Actions handles automated builds. A push to `main` or `master`, a tag matching `v*`, or a manual run starts the workflow. The version in `AEDictation.csproj` drives the build, and a release tag must match it:

[View the build workflow](https://github.com/Elmoshy/aedictation/actions/workflows/build.yml)

## 🧭 Project status

The release page is the source of truth for published builds and version-specific changes.

- [Releases](https://github.com/Elmoshy/aedictation/releases)
- [Build history](https://github.com/Elmoshy/aedictation/actions)
- [Issues and bug reports](https://github.com/Elmoshy/aedictation/issues)

Found a bug or have an idea? Open an issue with your Windows version, the selected provider, and the steps needed to reproduce the problem. **Do not include API keys, access tokens, or private audio recordings in public reports.**

## 📄 License

AEDictation is released under the [MIT License](LICENSE).

---

<div align="center">
  <p><strong>AEDictation</strong></p>
  <p>Less typing. More doing.</p>
  <sub>Built for a faster, more natural desktop workflow.</sub>
</div>
