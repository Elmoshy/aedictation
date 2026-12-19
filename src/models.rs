use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

pub const DEFAULT_GEMINI_MODEL: &str = "gemini-transcribe-1";
pub const DEFAULT_OPENAI_MODEL: &str = "gpt-transcribe";

pub const GEMINI_MODELS: &[&str] = &[
    "gemini-transcribe-1",
    "gemini-3.5-transcribe",
    "gemini-3.5-flash-lite",
    "gemini-3.6-flash",
    "gemini-flash-lite-latest",
    "gemini-3.5-flash",
];

pub const OPENAI_MODELS: &[&str] = &[
    "gpt-transcribe",
    "gpt-4o-mini-transcribe",
    "gpt-4o-transcribe",
    "whisper-1",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionType {
    Record,
    Calculator,
    Open,
    Media,
}

impl ActionType {
    pub fn as_index(self) -> usize {
        match self {
            ActionType::Record => 0,
            ActionType::Calculator => 1,
            ActionType::Open => 2,
            ActionType::Media => 3,
        }
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            0 => ActionType::Record,
            1 => ActionType::Calculator,
            2 => ActionType::Open,
            _ => ActionType::Media,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ActionType::Record => "Voice dictation",
            ActionType::Calculator => "Calculator",
            ActionType::Open => "Open app / file / URL",
            ActionType::Media => "Media key",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            ActionType::Record => {
                "Press once to start dictation and again to stop. Silence also stops recording."
            }
            ActionType::Calculator => "Opens Windows Calculator.",
            ActionType::Open => "Opens the selected file, app, or URL.",
            ActionType::Media => "Sends a media key such as play, next track, or volume.",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TranscriptEntry {
    pub time: DateTime<Local>,
    pub provider: String,
    pub language: String,
    pub text: String,
}

impl TranscriptEntry {
    pub fn meta_text(&self) -> String {
        format!(
            "{}  ·  {}  ·  {}",
            self.time.format("%H:%M:%S"),
            self.provider,
            self.language
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ActionItem {
    #[serde(default = "new_id")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_action_type")]
    pub r#type: ActionType,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub vk: i32,
    #[serde(default)]
    pub mods: i32,

    #[serde(skip)]
    pub is_capturing: bool,
    #[serde(skip)]
    pub status: String,
    #[serde(skip)]
    pub status_kind: String,
}

fn new_id() -> String {
    Uuid::new_v4().simple().to_string()
}

fn default_action_type() -> ActionType {
    ActionType::Record
}

impl ActionItem {
    pub fn new(name: impl Into<String>, action_type: ActionType, vk: i32, mods: i32) -> Self {
        Self {
            id: new_id(),
            name: name.into(),
            r#type: action_type,
            target: if action_type == ActionType::Media {
                "PlayPause".to_string()
            } else {
                String::new()
            },
            vk,
            mods,
            is_capturing: false,
            status: String::new(),
            status_kind: String::new(),
        }
    }

    pub fn shortcut_text(&self) -> String {
        if self.is_capturing {
            "Press shortcut now...".to_string()
        } else {
            describe_shortcut(self.vk, self.mods)
        }
    }
}

pub fn describe_shortcut(vk: i32, mods: i32) -> String {
    let mut parts = Vec::new();
    if (mods & 2) != 0 {
        parts.push("Ctrl".to_string());
    }
    if (mods & 1) != 0 {
        parts.push("Alt".to_string());
    }
    if (mods & 4) != 0 {
        parts.push("Shift".to_string());
    }
    if (mods & 8) != 0 {
        parts.push("Win".to_string());
    }
    parts.push(if vk == 0 {
        "(not set)".to_string()
    } else {
        vk_name(vk)
    });
    parts.join(" + ")
}

fn vk_name(vk: i32) -> String {
    match vk {
        0xB7 => "Calculator".into(),
        0xB6 => "Launch App 1".into(),
        0xB4 => "Mail".into(),
        0xAC => "Browser Home".into(),
        0xB3 => "Play/Pause".into(),
        0xB0 => "Next Track".into(),
        0xB1 => "Prev Track".into(),
        0xB2 => "Stop".into(),
        0xAD => "Mute".into(),
        0xAE => "Volume Down".into(),
        0xAF => "Volume Up".into(),
        0x08 => "Backspace".into(),
        0x09 => "Tab".into(),
        0x0D => "Enter".into(),
        0x1B => "Esc".into(),
        0x20 => "Space".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x23 => "End".into(),
        0x24 => "Home".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        0x2D => "Insert".into(),
        0x2E => "Delete".into(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0xBA => ";".into(),
        0xBB => "=".into(),
        0xBC => ",".into(),
        0xBD => "-".into(),
        0xBE => ".".into(),
        0xBF => "/".into(),
        0xC0 => "`".into(),
        0xDB => "[".into(),
        0xDC => "\\".into(),
        0xDD => "]".into(),
        0xDE => "'".into(),
        _ => format!("0x{vk:X}"),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub gemini_api_key: String,
    #[serde(default = "default_gemini_model")]
    pub gemini_model: String,
    #[serde(default)]
    pub groq_api_key: String,
    #[serde(default)]
    pub deepgram_api_key: String,
    #[serde(default)]
    pub openai_api_key: String,
    #[serde(default = "default_openai_model")]
    pub openai_model: String,
    #[serde(default)]
    pub language: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_true")]
    pub auto_fallback: bool,

    #[serde(default = "default_silence_ms")]
    pub silence_ms: i32,
    #[serde(default = "default_mic_device")]
    pub mic_device: i32,
    #[serde(default)]
    pub log_transcripts: bool,

    // Legacy migration fields
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub gemini_language: String,

    #[serde(default)]
    pub start_with_windows: bool,
    #[serde(default = "default_legacy_vk")]
    pub hotkey_vk: i32,
    #[serde(default)]
    pub actions: Vec<ActionItem>,

    #[serde(skip)]
    pub key_decrypt_warning: bool,
}

fn default_gemini_model() -> String {
    DEFAULT_GEMINI_MODEL.to_string()
}
fn default_openai_model() -> String {
    DEFAULT_OPENAI_MODEL.to_string()
}
fn default_theme() -> String {
    "light".to_string()
}
fn default_true() -> bool {
    true
}
fn default_silence_ms() -> i32 {
    1200
}
fn default_mic_device() -> i32 {
    -1
}
fn default_legacy_vk() -> i32 {
    0xB7
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            provider: "gemini".to_string(),
            gemini_api_key: String::new(),
            gemini_model: DEFAULT_GEMINI_MODEL.to_string(),
            groq_api_key: String::new(),
            deepgram_api_key: String::new(),
            openai_api_key: String::new(),
            openai_model: DEFAULT_OPENAI_MODEL.to_string(),
            language: "ar-en".to_string(),
            theme: "light".to_string(),
            auto_fallback: true,
            silence_ms: 1200,
            mic_device: -1,
            log_transcripts: false,
            api_key: String::new(),
            model: String::new(),
            gemini_language: String::new(),
            start_with_windows: false,
            hotkey_vk: 0xB7,
            actions: vec![ActionItem::new("Voice dictation", ActionType::Record, 0xB7, 0)],
            key_decrypt_warning: false,
        }
    }
}

impl AppSettings {
    pub fn dir() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("AEDictation")
    }

    pub fn file_path() -> PathBuf {
        Self::dir().join("settings.json")
    }

    pub fn key_for_provider(&self, provider: &str) -> &str {
        match provider {
            "gemini" => &self.gemini_api_key,
            "deepgram" => &self.deepgram_api_key,
            "openai" => &self.openai_api_key,
            _ => &self.groq_api_key,
        }
    }

    pub fn set_key_for_provider(&mut self, provider: &str, key: String) {
        match provider {
            "gemini" => self.gemini_api_key = key,
            "deepgram" => self.deepgram_api_key = key,
            "openai" => self.openai_api_key = key,
            _ => self.groq_api_key = key,
        }
    }

    pub fn active_api_key(&self) -> &str {
        self.key_for_provider(&self.provider)
    }

    pub fn provider_name(&self) -> &'static str {
        Self::display_name(&self.provider)
    }

    pub fn display_name(provider: &str) -> &'static str {
        match provider {
            "gemini" => "Google Gemini",
            "deepgram" => "Deepgram Nova-3",
            "openai" => "OpenAI",
            _ => "Groq Whisper",
        }
    }

    pub fn load() -> Self {
        let path = Self::file_path();
        let mut s = match fs::read_to_string(&path) {
            Ok(content) => serde_json::from_str::<AppSettings>(&content).unwrap_or_else(|e| {
                crate::logger::write(&format!("settings load failed: {e}"));
                AppSettings::default()
            }),
            Err(_) => AppSettings::default(),
        };

        let plain_keys = crate::secret::needs_protection(&s.gemini_api_key)
            || crate::secret::needs_protection(&s.groq_api_key)
            || crate::secret::needs_protection(&s.deepgram_api_key)
            || crate::secret::needs_protection(&s.openai_api_key);

        let (gk, f1) = crate::secret::unprotect(&s.gemini_api_key);
        let (qk, f2) = crate::secret::unprotect(&s.groq_api_key);
        let (dk, f3) = crate::secret::unprotect(&s.deepgram_api_key);
        let (ok, f4) = crate::secret::unprotect(&s.openai_api_key);
        s.gemini_api_key = gk;
        s.groq_api_key = qk;
        s.deepgram_api_key = dk;
        s.openai_api_key = ok;
        s.key_decrypt_warning = f1 || f2 || f3 || f4;

        // Migrate legacy fields from older single-provider builds
        if s.gemini_api_key.trim().is_empty() && !s.api_key.trim().is_empty() {
            s.gemini_api_key = s.api_key.trim().to_string();
        }
        if s.gemini_model.trim().is_empty() {
            s.gemini_model = if s.model.trim().is_empty() {
                DEFAULT_GEMINI_MODEL.to_string()
            } else {
                s.model.trim().to_string()
            };
        }
        // Retired Gemini models -> default
        if matches!(
            s.gemini_model.as_str(),
            "gemini-2.0-flash-lite"
                | "gemini-2.0-flash"
                | "gemini-2.5-flash-lite"
                | "gemini-2.5-flash"
                | "gemini-3.1-flash-lite"
        ) {
            s.gemini_model = DEFAULT_GEMINI_MODEL.to_string();
        }

        if s.openai_model.trim().is_empty() {
            s.openai_model = DEFAULT_OPENAI_MODEL.to_string();
        }

        s.provider = s.provider.trim().to_lowercase();
        if !matches!(s.provider.as_str(), "groq" | "deepgram" | "gemini" | "openai") {
            s.provider = "gemini".to_string();
        }

        if s.language.trim().is_empty() {
            s.language = if s.gemini_language == "ar" {
                "ar".to_string()
            } else {
                "ar-en".to_string()
            };
        }
        if !matches!(s.language.as_str(), "ar" | "en" | "ar-en") {
            s.language = "ar-en".to_string();
        }

        if s.theme != "dark" && s.theme != "light" {
            s.theme = "light".to_string();
        }

        if !(0..=10000).contains(&s.silence_ms) {
            s.silence_ms = 1200;
        }
        if s.mic_device < -1 {
            s.mic_device = -1;
        }

        if s.actions.is_empty() {
            let vk = if s.hotkey_vk == 0 {
                0xB7
            } else {
                s.hotkey_vk & 0xFFFF
            };
            s.actions
                .push(ActionItem::new("Voice dictation", ActionType::Record, vk, 0));
        }

        s.api_key.clear();
        s.model.clear();
        s.gemini_language.clear();

        if plain_keys || crate::secret::needs_protection(&s.gemini_api_key) {
            s.save();
        }

        s
    }

    pub fn save(&self) {
        let dir = Self::dir();
        if let Err(e) = fs::create_dir_all(&dir) {
            crate::logger::write(&format!("settings dir create failed: {e}"));
            return;
        }

        let mut to_save = self.clone();
        to_save.gemini_api_key = crate::secret::protect(&self.gemini_api_key);
        to_save.groq_api_key = crate::secret::protect(&self.groq_api_key);
        to_save.deepgram_api_key = crate::secret::protect(&self.deepgram_api_key);
        to_save.openai_api_key = crate::secret::protect(&self.openai_api_key);

        let json = match serde_json::to_string_pretty(&to_save) {
            Ok(j) => j,
            Err(e) => {
                crate::logger::write(&format!("settings serialize failed: {e}"));
                return;
            }
        };

        let path = Self::file_path();
        let tmp = dir.join("settings.json.tmp");
        let bak = dir.join("settings.json.bak");

        if let Err(e) = fs::write(&tmp, json) {
            crate::logger::write(&format!("settings tmp write failed: {e}"));
            return;
        }

        if path.exists() {
            let _ = fs::remove_file(&bak);
            let _ = fs::rename(&path, &bak);
        }
        if let Err(e) = fs::rename(&tmp, &path) {
            crate::logger::write(&format!("settings rename failed: {e}"));
            let _ = fs::copy(&tmp, &path);
            let _ = fs::remove_file(&tmp);
        }
    }
}
