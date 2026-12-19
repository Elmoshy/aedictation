#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod hotkeys;
mod logger;
mod models;
mod secret;
mod stt;
mod system;
mod tray;
mod ui;

use audio::AudioService;
use chrono::Local;
use eframe::egui;
use hotkeys::{validate_actions, HotkeyEvent, HotkeyService};
use models::{ActionItem, ActionType, AppSettings, TranscriptEntry};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tray::{TrayEvent, TrayIcon};
use ui::indicator::IndicatorOverlay;
use ui::settings::{SettingsAction, SettingsView};
use ui::theme::Palette;

enum WorkerMsg {
    Level(f32),
    SilenceTimeout,
    TranscriptionDone {
        result: Result<stt::TranscriptionResult, String>,
        recorded_ms: u128,
        audio_sec: usize,
        audio_kb: usize,
        lang: String,
    },
}

struct AeDictationApp {
    settings: AppSettings,
    audio: AudioService,
    hotkeys: HotkeyService,
    _tray: TrayIcon,
    indicator: IndicatorOverlay,
    settings_view: SettingsView,
    history: Vec<TranscriptEntry>,
    has_history: Arc<AtomicBool>,
    hk_rx: Receiver<HotkeyEvent>,
    tray_rx: Receiver<TrayEvent>,
    worker_rx: Receiver<WorkerMsg>,
    worker_tx: mpsc::Sender<WorkerMsg>,
    busy: bool,
    stopping: bool,
    cancel_flag: Option<Arc<AtomicBool>>,
    rec_started_at: Option<Instant>,
    _single_instance: Option<SingleInstance>,
}

impl AeDictationApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        open_settings_on_start: bool,
        single_instance: Option<SingleInstance>,
    ) -> Self {
        let mut settings = AppSettings::load();
        settings.start_with_windows = system::is_startup_enabled();
        validate_actions(&mut settings.actions);

        let palette = Palette::for_theme(settings.theme != "light");
        palette.apply_to_ctx(&cc.egui_ctx);

        let (hk_tx, hk_rx) = mpsc::channel();
        let (tray_tx, tray_rx) = mpsc::channel();
        let (worker_tx, worker_rx) = mpsc::channel();

        let audio = AudioService::new();
        {
            let tx = worker_tx.clone();
            audio.set_on_level(move |lvl| {
                let _ = tx.send(WorkerMsg::Level(lvl));
            });
        }
        {
            let tx = worker_tx.clone();
            audio.set_on_silence_timeout(move || {
                let _ = tx.send(WorkerMsg::SilenceTimeout);
            });
        }

        let hotkeys = HotkeyService::start(hk_tx);
        hotkeys.register_all(settings.actions.clone());

        let has_history = Arc::new(AtomicBool::new(false));
        let tray = TrayIcon::start(tray_tx, Arc::clone(&has_history));

        let mut indicator = IndicatorOverlay::new();
        if settings.key_decrypt_warning {
            indicator.show_error("Some saved API keys could not be decrypted. Re-enter them in Settings.".into());
        }

        logger::write(&format!("started v{} (rust)", env!("CARGO_PKG_VERSION")));

        Self {
            settings,
            audio,
            hotkeys,
            _tray: tray,
            indicator,
            settings_view: SettingsView::new(open_settings_on_start),
            history: Vec::new(),
            has_history,
            hk_rx,
            tray_rx,
            worker_rx,
            worker_tx,
            busy: false,
            stopping: false,
            cancel_flag: None,
            rec_started_at: None,
            _single_instance: single_instance,
        }
    }

    fn handle_action(&mut self, a: ActionItem) {
        match a.r#type {
            ActionType::Record => self.toggle_record(),
            ActionType::Calculator => {
                if let Err(e) = system::open_target("calc.exe") {
                    logger::write(&format!("action failed: {e}"));
                    self.indicator.show_error(format!("Failed: {e}"));
                }
            }
            ActionType::Open => {
                if !a.target.trim().is_empty() {
                    if let Err(e) = system::open_target(&a.target) {
                        logger::write(&format!("action failed: {e}"));
                        self.indicator.show_error(format!("Failed: {e}"));
                    }
                }
            }
            ActionType::Media => system::send_media(&a.target),
        }
    }

    fn handle_escape(&mut self) {
        if self.audio.is_recording() && !self.stopping {
            self.stopping = true;
            let _ = self.audio.stop();
            self.rec_started_at = None;
            self.stopping = false;
            self.hotkeys.unregister_escape_cancel();
            self.indicator.show_error("Cancelled".into());
            logger::write("recording cancelled by Escape");
            return;
        }
        if self.busy {
            if let Some(ref flag) = self.cancel_flag {
                flag.store(true, Ordering::SeqCst);
                logger::write("transcription cancel requested by Escape");
            }
        }
    }

    fn toggle_record(&mut self) {
        if self.busy {
            return;
        }
        if self.audio.is_recording() {
            self.stop_and_transcribe();
        } else {
            self.start_recording();
        }
    }

    fn start_recording(&mut self) {
        if self.settings.active_api_key().trim().is_empty() {
            self.indicator
                .show_error("Set your provider API key in Settings".into());
            self.settings_view.open = true;
            return;
        }
        self.audio.device_id = self.settings.mic_device;
        self.audio.silence_ms = self.settings.silence_ms;
        match self.audio.start() {
            Ok(()) => {
                self.rec_started_at = Some(Instant::now());
                self.hotkeys.register_escape_cancel();
                self.indicator.show_recording();
            }
            Err(e) => {
                self.hotkeys.unregister_escape_cancel();
                logger::write(&format!("mic failed: {e}"));
                self.indicator
                    .show_error("Could not open microphone".into());
            }
        }
    }

    fn stop_and_transcribe(&mut self) {
        if self.busy || self.stopping {
            return;
        }
        self.stopping = true;
        let pcm = self.audio.stop();
        let recorded_ms = self
            .rec_started_at
            .take()
            .map(|t| t.elapsed().as_millis())
            .unwrap_or(0);

        // Ignore clips under 0.5 seconds
        if pcm.len() < audio::SAMPLE_RATE as usize {
            self.hotkeys.unregister_escape_cancel();
            self.indicator.hide();
            self.stopping = false;
            return;
        }

        self.busy = true;
        self.stopping = false;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(Arc::clone(&cancel));
        self.indicator.show_processing();

        let tx = self.worker_tx.clone();
        let mut settings_clone = self.settings.clone();
        let lang = self.settings.language.clone();
        let audio_sec = pcm.len() / 2 / audio::SAMPLE_RATE as usize;
        let audio_kb = pcm.len() / 1024;

        std::thread::spawn(move || {
            let result = stt::transcribe_with_fallback(&mut settings_clone, &pcm, &cancel);
            let _ = tx.send(WorkerMsg::TranscriptionDone {
                result,
                recorded_ms,
                audio_sec,
                audio_kb,
                lang,
            });
        });
    }

    fn process_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.hk_rx.try_recv() {
            match ev {
                HotkeyEvent::Triggered(item) => self.handle_action(item),
                HotkeyEvent::EscapePressed => self.handle_escape(),
            }
        }

        while let Ok(ev) = self.tray_rx.try_recv() {
            match ev {
                TrayEvent::OpenSettings => {
                    self.settings_view.open = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayEvent::CopyLast => {
                    if let Some(first) = self.history.first() {
                        if system::set_clipboard_text(&first.text) {
                            self.indicator.show_done("Copied last transcript".into());
                        } else {
                            self.indicator.show_error("Could not copy transcript".into());
                        }
                    }
                }
                TrayEvent::OpenLog => {
                    let path = logger::log_path();
                    if !path.exists() {
                        let _ = std::fs::write(&path, "");
                    }
                    let _ = system::open_target(&path.to_string_lossy());
                }
                TrayEvent::Exit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

        while let Ok(msg) = self.worker_rx.try_recv() {
            match msg {
                WorkerMsg::Level(v) => self.indicator.push_level(v),
                WorkerMsg::SilenceTimeout => {
                    if !self.busy && !self.stopping && self.audio.is_recording() {
                        logger::write("auto-stop: silence after speech");
                        self.stop_and_transcribe();
                    }
                }
                WorkerMsg::TranscriptionDone {
                    result,
                    recorded_ms,
                    audio_sec,
                    audio_kb,
                    lang,
                } => {
                    self.hotkeys.unregister_escape_cancel();
                    self.busy = false;
                    self.cancel_flag = None;

                    match result {
                        Ok(res) => {
                            if res.text.trim().is_empty() {
                                self.indicator
                                    .show_error("No text detected. Try again.".into());
                            } else {
                                let text = res.text;
                                let paste_sw = Instant::now();
                                system::paste_text(&text);
                                let paste_ms = paste_sw.elapsed().as_millis();

                                self.history.insert(
                                    0,
                                    TranscriptEntry {
                                        time: Local::now(),
                                        provider: AppSettings::display_name(&res.provider_used)
                                            .to_string(),
                                        language: lang.clone(),
                                        text: text.clone(),
                                    },
                                );
                                if self.history.len() > 10 {
                                    self.history.pop();
                                }
                                self.has_history.store(true, Ordering::SeqCst);

                                let display = if res.notice.is_empty() {
                                    text.clone()
                                } else {
                                    format!("{} — {text}", res.notice)
                                };
                                self.indicator.show_done(display);

                                if self.settings.log_transcripts {
                                    logger::write(&format!("text: {text}"));
                                } else {
                                    logger::write(&format!(
                                        "text: {} chars (transcript not logged)",
                                        text.chars().count()
                                    ));
                                }
                                logger::write(&format!(
                                    "timing total: recorded={recorded_ms}ms audioSec={audio_sec} audioKB={audio_kb} engine={} lang={lang} paste={paste_ms}ms",
                                    AppSettings::display_name(&res.provider_used)
                                ));
                            }
                        }
                        Err(err) => {
                            if err == "Cancelled" {
                                self.indicator.show_error("Cancelled".into());
                            } else {
                                logger::write(&format!("transcribe failed: {err}"));
                                self.indicator.show_error(err);
                            }
                        }
                    }
                }
            }
        }
    }
}

impl eframe::App for AeDictationApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.process_events(ctx);
        self.indicator.tick();

        let palette = Palette::for_theme(self.settings.theme != "light");
        palette.apply_to_ctx(ctx);

        // Hide settings window when closed so the app stays resident in the tray
        if self.settings_view.open {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            let acts = self
                .settings_view
                .render(ctx, &mut self.settings, &self.history, &palette);
            for act in acts {
                match act {
                    SettingsAction::SaveAndApply => {
                        self.settings.save();
                        self.hotkeys.register_all(self.settings.actions.clone());
                    }
                    SettingsAction::CopyTranscript(text) => {
                        if system::set_clipboard_text(&text) {
                            self.indicator.show_done("Copied transcript".into());
                        }
                    }
                    SettingsAction::OpenLog => {
                        let path = logger::log_path();
                        if !path.exists() {
                            let _ = std::fs::write(&path, "");
                        }
                        let _ = system::open_target(&path.to_string_lossy());
                    }
                }
            }
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        // Floating pill indicator viewport
        self.indicator.render(ctx, &palette);

        // Fast repaint while recording/processing/animating, calm polling while idle
        if self.indicator.is_visible() || self.busy {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }
}

struct SingleInstance {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
}

impl SingleInstance {
    fn acquire(name: &str) -> Option<Self> {
        #[cfg(windows)]
        {
            use std::ptr;
            use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
            use windows_sys::Win32::System::Threading::CreateMutexW;

            let wide: Vec<u16> = format!("{name}\0").encode_utf16().collect();
            unsafe {
                let handle = CreateMutexW(ptr::null(), 1, wide.as_ptr());
                if handle.is_null() {
                    return None;
                }
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    windows_sys::Win32::Foundation::CloseHandle(handle);
                    return None;
                }
                Some(Self { handle })
            }
        }
        #[cfg(not(windows))]
        {
            let _ = name;
            Some(Self {})
        }
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::System::Threading::ReleaseMutex(self.handle);
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

fn load_app_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../Assets/icon_256.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let single = SingleInstance::acquire("AEDictation_SingleInstance");
    if single.is_none() {
        return Ok(());
    }

    let open_settings_on_start = std::env::args()
        .any(|a| a.eq_ignore_ascii_case("--settings") || a.eq_ignore_ascii_case("/settings"));

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AEDictation Settings")
        .with_inner_size([820.0, 580.0])
        .with_min_inner_size([640.0, 460.0])
        .with_visible(open_settings_on_start);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "AEDictation",
        options,
        Box::new(move |cc| Ok(Box::new(AeDictationApp::new(cc, open_settings_on_start, single)))),
    )
}
