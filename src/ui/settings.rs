use crate::audio::{AudioService, MicDevice};
use crate::hotkeys::validate_actions;
use crate::models::{
    ActionItem, ActionType, AppSettings, TranscriptEntry, GEMINI_MODELS, OPENAI_MODELS,
};
use crate::stt::{self, UpdateCheckResult};
use crate::system;
use crate::ui::theme::Palette;
use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};
use std::sync::mpsc::{self, Receiver};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    Provider,
    Language,
    Audio,
    Shortcuts,
    History,
    About,
}

pub enum SettingsAction {
    SaveAndApply,
    CopyTranscript(String),
    OpenLog,
}

pub struct SettingsView {
    pub open: bool,
    page: SettingsPage,
    sidebar_compact: bool,
    mask_key: bool,
    mics: Vec<MicDevice>,
    key_test_rx: Option<Receiver<(bool, String)>>,
    key_test_status: Option<(bool, String)>,
    update_rx: Option<Receiver<UpdateCheckResult>>,
    update_status: Option<UpdateCheckResult>,
}

impl SettingsView {
    pub fn new(start_open: bool) -> Self {
        Self {
            open: start_open,
            page: SettingsPage::Provider,
            sidebar_compact: false,
            mask_key: true,
            mics: AudioService::get_devices(),
            key_test_rx: None,
            key_test_status: None,
            update_rx: None,
            update_status: None,
        }
    }

    pub fn refresh_mics(&mut self) {
        self.mics = AudioService::get_devices();
    }

    pub fn poll_async(&mut self) {
        if let Some(ref rx) = self.key_test_rx {
            if let Ok(res) = rx.try_recv() {
                self.key_test_status = Some(res);
                self.key_test_rx = None;
            }
        }
        if let Some(ref rx) = self.update_rx {
            if let Ok(res) = rx.try_recv() {
                self.update_status = Some(res);
                self.update_rx = None;
            }
        }
    }

    pub fn render(
        &mut self,
        ctx: &egui::Context,
        settings: &mut AppSettings,
        history: &[TranscriptEntry],
        palette: &Palette,
    ) -> Vec<SettingsAction> {
        self.poll_async();
        let mut actions = Vec::new();
        let mut dirty = false;

        // Top bar
        egui::TopBottomPanel::top("top_bar")
            .exact_height(48.0)
            .frame(
                egui::Frame::none()
                    .fill(palette.top_bar_bg)
                    .inner_margin(egui::Margin::symmetric(16.0, 8.0))
                    .stroke(Stroke::new(1.0_f32, palette.divider)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .small_button(if self.sidebar_compact { "»" } else { "«" })
                        .on_hover_text("Toggle compact sidebar")
                        .clicked()
                    {
                        self.sidebar_compact = !self.sidebar_compact;
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("AEDictation")
                            .size(16.0)
                            .strong()
                            .color(palette.fg),
                    );
                    ui.label(
                        RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                            .size(11.0)
                            .color(palette.muted),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let is_dark = settings.theme != "light";
                        if ui
                            .selectable_label(is_dark, "Dark")
                            .clicked()
                            && !is_dark
                        {
                            settings.theme = "dark".into();
                            dirty = true;
                        }
                        if ui
                            .selectable_label(!is_dark, "Light")
                            .clicked()
                            && is_dark
                        {
                            settings.theme = "light".into();
                            dirty = true;
                        }
                        ui.add_space(8.0);
                        let key_ok = !settings.active_api_key().trim().is_empty();
                        let chip_color = if key_ok { palette.ok } else { palette.warn };
                        let chip_text = if key_ok { "Key configured" } else { "Key missing" };
                        ui.label(RichText::new(chip_text).size(11.5).color(chip_color));
                    });
                });
            });

        // Sidebar
        let sidebar_w = if self.sidebar_compact { 56.0 } else { 176.0 };
        egui::SidePanel::left("sidebar")
            .exact_width(sidebar_w)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(palette.sidebar_bg)
                    .inner_margin(egui::Margin::symmetric(8.0, 12.0))
                    .stroke(Stroke::new(1.0_f32, palette.divider)),
            )
            .show(ctx, |ui| {
                let nav_items = [
                    (SettingsPage::Provider, "☁", "Provider"),
                    (SettingsPage::Language, "🌐", "Language"),
                    (SettingsPage::Audio, "🎙", "Audio"),
                    (SettingsPage::Shortcuts, "⌨", "Shortcuts"),
                    (SettingsPage::History, "🕘", "History"),
                    (SettingsPage::About, "ℹ", "About"),
                ];
                for (page, icon, label) in nav_items {
                    let selected = self.page == page;
                    let text = if self.sidebar_compact {
                        icon.to_string()
                    } else {
                        format!("{icon}  {label}")
                    };
                    let btn = egui::Button::new(
                        RichText::new(text)
                            .size(13.5)
                            .color(if selected { palette.accent } else { palette.fg }),
                    )
                    .fill(if selected {
                        palette.accent_tint
                    } else {
                        Color32::TRANSPARENT
                    })
                    .min_size(Vec2::new(ui.available_width(), 34.0))
                    .rounding(Rounding::same(8.0));
                    if ui.add(btn).clicked() {
                        self.page = page;
                    }
                    ui.add_space(3.0);
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    if !self.sidebar_compact {
                        let save_btn = egui::Button::new(
                            RichText::new("Save & Close")
                                .size(13.0)
                                .strong()
                                .color(if palette.dark {
                                    Color32::from_rgb(0x0B, 0x0F, 0x10)
                                } else {
                                    Color32::WHITE
                                }),
                        )
                        .fill(palette.accent)
                        .min_size(Vec2::new(ui.available_width(), 34.0))
                        .rounding(Rounding::same(8.0));
                        if ui.add(save_btn).clicked() {
                            actions.push(SettingsAction::SaveAndApply);
                            self.open = false;
                        }
                    }
                });
            });

        // Main content
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(palette.shell_bg)
                    .inner_margin(egui::Margin::same(20.0)),
            )
            .show(ctx, |ui| {
                if settings.key_decrypt_warning {
                    card(ui, palette, |ui| {
                        ui.label(
                            RichText::new(
                                "⚠ Some saved API keys could not be decrypted. Please re-enter them below.",
                            )
                            .color(palette.warn),
                        );
                    });
                    ui.add_space(10.0);
                }

                egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                    SettingsPage::Provider => {
                        dirty |= self.render_provider(ui, settings, palette);
                    }
                    SettingsPage::Language => {
                        dirty |= self.render_language(ui, settings, palette);
                    }
                    SettingsPage::Audio => {
                        dirty |= self.render_audio(ui, settings, palette);
                    }
                    SettingsPage::Shortcuts => {
                        dirty |= self.render_shortcuts(ui, settings, palette);
                    }
                    SettingsPage::History => {
                        self.render_history(ui, history, palette, &mut actions);
                    }
                    SettingsPage::About => {
                        dirty |= self.render_about(ui, settings, palette, &mut actions);
                    }
                });
            });

        if dirty {
            validate_actions(&mut settings.actions);
            actions.push(SettingsAction::SaveAndApply);
        }

        actions
    }

    fn render_provider(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut AppSettings,
        p: &Palette,
    ) -> bool {
        let mut dirty = false;
        ui.heading(RichText::new("Speech provider").color(p.fg));
        ui.label(
            RichText::new("Choose your cloud transcription engine and enter your API key.")
                .color(p.muted),
        );
        ui.add_space(12.0);

        card(ui, p, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (id, label) in [
                    ("gemini", "Google Gemini"),
                    ("groq", "Groq Whisper"),
                    ("deepgram", "Deepgram Nova-3"),
                    ("openai", "OpenAI"),
                ] {
                    if ui
                        .selectable_label(s.provider == id, label)
                        .clicked()
                        && s.provider != id
                    {
                        s.provider = id.to_string();
                        self.key_test_status = None;
                        dirty = true;
                    }
                }
            });

            ui.add_space(12.0);
            ui.label(RichText::new(format!("{} API key", s.provider_name())).strong());
            let mut key = s.active_api_key().to_string();
            ui.horizontal(|ui| {
                let edit = egui::TextEdit::singleline(&mut key)
                    .password(self.mask_key)
                    .desired_width(340.0)
                    .hint_text("Paste API key here…");
                if ui.add(edit).changed() {
                    let prov = s.provider.clone();
                    s.set_key_for_provider(&prov, key.clone());
                    self.key_test_status = None;
                    dirty = true;
                }
                if ui
                    .button(if self.mask_key { "Show" } else { "Hide" })
                    .clicked()
                {
                    self.mask_key = !self.mask_key;
                }
                let testing = self.key_test_rx.is_some();
                if ui
                    .add_enabled(!testing, egui::Button::new(if testing { "Testing…" } else { "Test Key" }))
                    .clicked()
                {
                    let (tx, rx) = mpsc::channel();
                    let prov = s.provider.clone();
                    let k = s.active_api_key().to_string();
                    self.key_test_rx = Some(rx);
                    self.key_test_status = None;
                    std::thread::spawn(move || {
                        let res = stt::test_connection(&prov, &k);
                        let _ = tx.send(res);
                    });
                }
            });

            if let Some((ok, ref msg)) = self.key_test_status {
                ui.add_space(4.0);
                ui.label(RichText::new(msg).color(if ok { p.ok } else { p.danger }));
            }

            if s.provider == "gemini" {
                ui.add_space(10.0);
                ui.label(RichText::new("Gemini model").strong());
                egui::ComboBox::from_id_salt("gemini_model")
                    .selected_text(&s.gemini_model)
                    .show_ui(ui, |ui| {
                        for &m in GEMINI_MODELS {
                            if ui.selectable_label(s.gemini_model == m, m).clicked() {
                                s.gemini_model = m.to_string();
                                dirty = true;
                            }
                        }
                    });
            } else if s.provider == "openai" {
                ui.add_space(10.0);
                ui.label(RichText::new("OpenAI model").strong());
                egui::ComboBox::from_id_salt("openai_model")
                    .selected_text(&s.openai_model)
                    .show_ui(ui, |ui| {
                        for &m in OPENAI_MODELS {
                            if ui.selectable_label(s.openai_model == m, m).clicked() {
                                s.openai_model = m.to_string();
                                dirty = true;
                            }
                        }
                    });
            }

            ui.add_space(10.0);
            if ui
                .checkbox(
                    &mut s.auto_fallback,
                    "Automatic provider fallback when a provider is busy, rate-limited, or times out",
                )
                .changed()
            {
                dirty = true;
            }
        });

        ui.add_space(10.0);
        card(ui, p, |ui| {
            let (name, url) = match s.provider.as_str() {
                "gemini" => ("Get a Gemini API key (Google AI Studio)", "https://aistudio.google.com/apikey"),
                "groq" => ("Get a Groq API key (Groq Console)", "https://console.groq.com/keys"),
                "deepgram" => ("Get a Deepgram API key (Deepgram Console)", "https://console.deepgram.com/"),
                _ => ("Get an OpenAI API key (OpenAI Platform)", "https://platform.openai.com/api-keys"),
            };
            ui.hyperlink_to(name, url);
            ui.label(
                RichText::new("Keys are encrypted locally with Windows DPAPI in %APPDATA%\\AEDictation\\settings.json.")
                    .size(11.5)
                    .color(p.muted),
            );
        });

        dirty
    }

    fn render_language(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut AppSettings,
        p: &Palette,
    ) -> bool {
        let mut dirty = false;
        ui.heading(RichText::new("Dictation language").color(p.fg));
        ui.label(
            RichText::new("Strict language lock prevents unwanted translation across providers.")
                .color(p.muted),
        );
        ui.add_space(12.0);

        card(ui, p, |ui| {
            for (code, title, desc) in [
                ("ar", "Arabic only", "Transcribes in Arabic script (Egyptian dialect supported). Does not translate to English."),
                ("en", "English only", "Transcribes strictly in English."),
                ("ar-en", "Arabic + English", "Bilingual mode: keeps Arabic words in Arabic and English words in English."),
            ] {
                let selected = s.language == code;
                ui.horizontal(|ui| {
                    if ui.radio(selected, RichText::new(title).strong()).clicked() {
                        s.language = code.to_string();
                        dirty = true;
                    }
                });
                ui.indent(code, |ui| {
                    ui.label(RichText::new(desc).size(12.0).color(p.muted));
                });
                ui.add_space(6.0);
            }
        });

        dirty
    }

    fn render_audio(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut AppSettings,
        p: &Palette,
    ) -> bool {
        let mut dirty = false;
        ui.heading(RichText::new("Audio capture").color(p.fg));
        ui.label(
            RichText::new("Configure your microphone input and automatic silence stop.")
                .color(p.muted),
        );
        ui.add_space(12.0);

        card(ui, p, |ui| {
            ui.label(RichText::new("Microphone").strong());
            ui.horizontal(|ui| {
                let current_name = if s.mic_device < 0 {
                    "System default".to_string()
                } else {
                    self.mics
                        .iter()
                        .find(|m| m.index == s.mic_device)
                        .map(|m| m.name.clone())
                        .unwrap_or_else(|| format!("Microphone {}", s.mic_device + 1))
                };
                egui::ComboBox::from_id_salt("mic_device")
                    .selected_text(current_name)
                    .width(280.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(s.mic_device == -1, "System default")
                            .clicked()
                        {
                            s.mic_device = -1;
                            dirty = true;
                        }
                        for m in &self.mics {
                            if ui
                                .selectable_label(s.mic_device == m.index, &m.name)
                                .clicked()
                            {
                                s.mic_device = m.index;
                                dirty = true;
                            }
                        }
                    });
                if ui.button("Refresh").clicked() {
                    self.refresh_mics();
                }
            });

            ui.add_space(12.0);
            ui.label(RichText::new("Silence auto-stop").strong());
            let silence_opts = [
                (0, "Off (press hotkey to stop)"),
                (800, "0.8 seconds"),
                (1200, "1.2 seconds (default)"),
                (1800, "1.8 seconds"),
                (2500, "2.5 seconds"),
            ];
            let current_label = silence_opts
                .iter()
                .find(|(ms, _)| *ms == s.silence_ms)
                .map(|(_, l)| *l)
                .unwrap_or("1.2 seconds (default)");
            egui::ComboBox::from_id_salt("silence_ms")
                .selected_text(current_label)
                .show_ui(ui, |ui| {
                    for (ms, label) in silence_opts {
                        if ui.selectable_label(s.silence_ms == ms, label).clicked() {
                            s.silence_ms = ms;
                            dirty = true;
                        }
                    }
                });

            ui.add_space(10.0);
            if ui
                .checkbox(&mut s.start_with_windows, "Start AEDictation with Windows")
                .changed()
            {
                system::set_startup_enabled(s.start_with_windows);
                dirty = true;
            }
        });

        dirty
    }

    fn render_shortcuts(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut AppSettings,
        p: &Palette,
    ) -> bool {
        let mut dirty = false;
        let mut remove_idx: Option<usize> = None;

        ui.horizontal(|ui| {
            ui.heading(RichText::new("Shortcuts & actions").color(p.fg));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("+ Add Shortcut").clicked() {
                    s.actions.push(ActionItem::new("New action", ActionType::Open, 0, 0));
                    dirty = true;
                }
            });
        });
        ui.label(
            RichText::new("Global hotkeys work from almost any Windows application.")
                .color(p.muted),
        );
        ui.add_space(12.0);

        let action_count = s.actions.len();
        for (idx, item) in s.actions.iter_mut().enumerate() {
            card(ui, p, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::TextEdit::singleline(&mut item.name).desired_width(180.0))
                        .changed()
                    {
                        dirty = true;
                    }
                    egui::ComboBox::from_id_salt(format!("act_type_{idx}"))
                        .selected_text(item.r#type.label())
                        .show_ui(ui, |ui| {
                            for t in [
                                ActionType::Record,
                                ActionType::Calculator,
                                ActionType::Open,
                                ActionType::Media,
                            ] {
                                if ui.selectable_label(item.r#type == t, t.label()).clicked() {
                                    item.r#type = t;
                                    if t == ActionType::Media && item.target.is_empty() {
                                        item.target = "PlayPause".into();
                                    }
                                    dirty = true;
                                }
                            }
                        });
                    ui.label(RichText::new(item.shortcut_text()).monospace().color(p.accent));
                    if action_count > 1 && ui.small_button("Remove").clicked() {
                        remove_idx = Some(idx);
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("VK (hex):").size(11.5).color(p.muted));
                    let mut vk_str = format!("0x{:X}", item.vk);
                    if ui
                        .add(egui::TextEdit::singleline(&mut vk_str).desired_width(68.0))
                        .changed()
                    {
                        let clean = vk_str.trim().trim_start_matches("0x").trim_start_matches("0X");
                        if let Ok(parsed) = i32::from_str_radix(clean, 16) {
                            item.vk = parsed;
                            dirty = true;
                        }
                    }
                    let mut ctrl = (item.mods & 2) != 0;
                    let mut alt = (item.mods & 1) != 0;
                    let mut shift = (item.mods & 4) != 0;
                    let mut win = (item.mods & 8) != 0;
                    if ui.checkbox(&mut ctrl, "Ctrl").changed()
                        | ui.checkbox(&mut alt, "Alt").changed()
                        | ui.checkbox(&mut shift, "Shift").changed()
                        | ui.checkbox(&mut win, "Win").changed()
                    {
                        item.mods = (if alt { 1 } else { 0 })
                            | (if ctrl { 2 } else { 0 })
                            | (if shift { 4 } else { 0 })
                            | (if win { 8 } else { 0 });
                        dirty = true;
                    }
                });

                if item.r#type == ActionType::Open {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Target:").size(11.5).color(p.muted));
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut item.target)
                                    .desired_width(300.0)
                                    .hint_text("Path, app name, or URL"),
                            )
                            .changed()
                        {
                            dirty = true;
                        }
                    });
                } else if item.r#type == ActionType::Media {
                    egui::ComboBox::from_id_salt(format!("media_{idx}"))
                        .selected_text(&item.target)
                        .show_ui(ui, |ui| {
                            for m in ["PlayPause", "Next", "Prev", "Stop", "Mute", "VolDown", "VolUp"] {
                                if ui.selectable_label(item.target == m, m).clicked() {
                                    item.target = m.to_string();
                                    dirty = true;
                                }
                            }
                        });
                }

                ui.label(RichText::new(item.r#type.hint()).size(11.5).color(p.muted));
                if !item.status.is_empty() {
                    let c = match item.status_kind.as_str() {
                        "ok" => p.ok,
                        "bad" => p.danger,
                        _ => p.warn,
                    };
                    ui.label(RichText::new(&item.status).size(11.5).color(c));
                }
            });
            ui.add_space(8.0);
        }

        if let Some(i) = remove_idx {
            s.actions.remove(i);
            dirty = true;
        }
        dirty
    }

    fn render_history(
        &mut self,
        ui: &mut egui::Ui,
        history: &[TranscriptEntry],
        p: &Palette,
        actions: &mut Vec<SettingsAction>,
    ) {
        ui.heading(RichText::new("Session history").color(p.fg));
        ui.label(
            RichText::new("Last 10 transcripts kept in memory only. Cleared when you exit.")
                .color(p.muted),
        );
        ui.add_space(12.0);

        if history.is_empty() {
            card(ui, p, |ui| {
                ui.label(RichText::new("No transcripts yet in this session.").color(p.muted));
            });
            return;
        }

        for entry in history {
            card(ui, p, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(entry.meta_text()).size(11.5).color(p.muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Copy").clicked() {
                            actions.push(SettingsAction::CopyTranscript(entry.text.clone()));
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(RichText::new(&entry.text).color(p.fg));
            });
            ui.add_space(6.0);
        }
    }

    fn render_about(
        &mut self,
        ui: &mut egui::Ui,
        s: &mut AppSettings,
        p: &Palette,
        actions: &mut Vec<SettingsAction>,
    ) -> bool {
        let mut dirty = false;
        ui.heading(RichText::new("About AEDictation (Rust)").color(p.fg));
        ui.label(
            RichText::new(format!(
                "Version {}  ·  100% Native Rust  ·  MIT License",
                env!("CARGO_PKG_VERSION")
            ))
            .color(p.muted),
        );
        ui.add_space(12.0);

        card(ui, p, |ui| {
            if ui
                .checkbox(
                    &mut s.log_transcripts,
                    "Write transcript text to dictate.log (off by default for privacy)",
                )
                .changed()
            {
                dirty = true;
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Open Log File").clicked() {
                    actions.push(SettingsAction::OpenLog);
                }
                let checking = self.update_rx.is_some();
                if ui
                    .add_enabled(
                        !checking,
                        egui::Button::new(if checking { "Checking…" } else { "Check for Updates" }),
                    )
                    .clicked()
                {
                    let (tx, rx) = mpsc::channel();
                    self.update_rx = Some(rx);
                    self.update_status = None;
                    let ver = env!("CARGO_PKG_VERSION").to_string();
                    std::thread::spawn(move || {
                        let res = stt::check_latest_update(&ver);
                        let _ = tx.send(res);
                    });
                }
            });

            if let Some(ref upd) = self.update_status {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(&upd.message).color(if upd.has_update { p.ok } else { p.muted }),
                );
                if upd.has_update {
                    ui.hyperlink_to("Open Release Page", &upd.url);
                }
            }
        });

        dirty
    }
}

fn card(ui: &mut egui::Ui, p: &Palette, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(p.card_bg)
        .rounding(Rounding::same(12.0))
        .stroke(Stroke::new(1.0_f32, p.card_border))
        .inner_margin(egui::Margin::same(14.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui);
        });
}
