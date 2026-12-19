use crate::audio::build_wav;
use crate::logger;
use crate::models::{AppSettings, DEFAULT_GEMINI_MODEL, DEFAULT_OPENAI_MODEL};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use reqwest::blocking::{multipart, Client};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const GROQ_MODEL: &str = "whisper-large-v3-turbo";
const DEEPGRAM_MODEL: &str = "nova-3";
const GEMINI_FALLBACK_MODEL: &str = "gemini-3.5-transcribe";
const ALL_PROVIDERS: &[&str] = &["gemini", "groq", "deepgram", "openai"];

#[derive(Debug, Clone)]
pub struct TranscriptionResult {
    pub text: String,
    pub provider_used: String,
    pub notice: String,
}

#[derive(Debug, Clone)]
pub struct UpdateCheckResult {
    pub has_update: bool,
    pub latest_version: String,
    pub url: String,
    pub message: String,
}

fn http_client(timeout_secs: u64) -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

pub fn transcribe_with_fallback(
    settings: &mut AppSettings,
    pcm: &[u8],
    cancel: &Arc<AtomicBool>,
) -> Result<TranscriptionResult, String> {
    if pcm.is_empty() {
        return Err("No audio was captured".to_string());
    }
    if settings.active_api_key().trim().is_empty() {
        return Err(format!(
            "Add your {} API key in Settings",
            settings.provider_name()
        ));
    }

    let mut primary = settings.provider.trim().to_lowercase();
    if !ALL_PROVIDERS.contains(&primary.as_str()) {
        primary = "gemini".to_string();
    }

    let mut order = vec![primary.clone()];
    if settings.auto_fallback {
        for &p in ALL_PROVIDERS {
            if p != primary && !settings.key_for_provider(p).trim().is_empty() {
                order.push(p.to_string());
            }
        }
    }

    let mut first_error: Option<String> = None;
    for (i, prov) in order.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            return Err("Cancelled".to_string());
        }
        let is_fallback = i > 0;
        match transcribe_single_provider(prov, settings, pcm, cancel) {
            Ok(text) => {
                let notice = if is_fallback {
                    let reason = first_error
                        .as_deref()
                        .map(short_reason)
                        .unwrap_or("error");
                    logger::write(&format!(
                        "fallback succeeded: {primary} -> {prov} ({reason})"
                    ));
                    format!("Switched to {} ({reason})", AppSettings::display_name(prov))
                } else {
                    String::new()
                };
                return Ok(TranscriptionResult {
                    text,
                    provider_used: prov.clone(),
                    notice,
                });
            }
            Err(err) => {
                if cancel.load(Ordering::SeqCst) || err == "Cancelled" {
                    return Err("Cancelled".to_string());
                }
                if settings.auto_fallback && i < order.len() - 1 && is_fallback_eligible(&err) {
                    logger::write(&format!(
                        "provider {prov} failed ({}), trying next configured provider",
                        short_reason(&err)
                    ));
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                    continue;
                }
                return Err(err);
            }
        }
    }

    Err(first_error.unwrap_or_else(|| "Transcription failed".to_string()))
}

fn transcribe_single_provider(
    provider: &str,
    settings: &mut AppSettings,
    pcm: &[u8],
    cancel: &Arc<AtomicBool>,
) -> Result<String, String> {
    if provider == "gemini" {
        return transcribe_gemini(settings, pcm, cancel);
    }

    let mut last_err = String::from("Transcription failed");
    for attempt in 1..=3 {
        if cancel.load(Ordering::SeqCst) {
            return Err("Cancelled".to_string());
        }
        let res = match provider {
            "deepgram" => transcribe_deepgram(settings, pcm),
            "openai" => transcribe_openai(settings, pcm),
            _ => transcribe_groq(settings, pcm),
        };
        match res {
            Ok(text) => return Ok(text),
            Err(err) => {
                if attempt < 3 && is_transient(&err) {
                    logger::write(&format!("retry {attempt}/3 ({provider}) after: {err}"));
                    last_err = err;
                    std::thread::sleep(Duration::from_millis(600 * attempt as u64));
                    continue;
                }
                return Err(err);
            }
        }
    }
    Err(last_err)
}

fn is_transient(msg: &str) -> bool {
    msg.contains("API 429") || msg.contains("API 5") || msg.starts_with("Network error")
}

fn is_fallback_eligible(msg: &str) -> bool {
    msg.contains("API 429")
        || msg.contains("API 503")
        || msg.contains("API 502")
        || msg.contains("API 504")
        || msg.contains("API 500")
        || msg.contains("API 404")
        || msg.starts_with("Request timed out")
        || msg.starts_with("Network error")
}

fn short_reason(msg: &str) -> &'static str {
    if msg.contains("API 429") {
        "rate limit 429"
    } else if msg.contains("API 503") {
        "busy 503"
    } else if msg.contains("API 404") {
        "model 404"
    } else if msg.starts_with("Request timed out") {
        "timeout"
    } else if msg.starts_with("Network error") {
        "network"
    } else {
        "unavailable"
    }
}

fn map_reqwest_err(e: reqwest::Error) -> String {
    if e.is_timeout() {
        "Request timed out. Check the connection and try again.".to_string()
    } else {
        format!("Network error: {e}")
    }
}

fn ensure_success(status: u16, reason: &str, body: &str, provider: &str) -> Result<(), String> {
    if (200..300).contains(&status) {
        return Ok(());
    }
    let mut detail = body.to_string();
    if let Ok(v) = serde_json::from_str::<Value>(body) {
        if let Some(err) = v.get("error") {
            if let Some(m) = err.get("message").and_then(|x| x.as_str()) {
                detail = m.to_string();
            } else {
                detail = err.to_string();
            }
        } else if let Some(err_msg) = v.get("err_msg").and_then(|x| x.as_str()) {
            detail = err_msg.to_string();
        }
    }
    if detail.trim().is_empty() {
        detail = reason.to_string();
    }
    if detail.len() > 220 {
        detail.truncate(220);
    }
    Err(format!("{provider} API {status}: {detail}"))
}

// ---------- Groq Whisper ----------

fn transcribe_groq(s: &AppSettings, pcm: &[u8]) -> Result<String, String> {
    let client = http_client(30)?;
    let wav = build_wav(pcm);
    let file_part = multipart::Part::bytes(wav)
        .file_name("dictation.wav")
        .mime_str("audio/wav")
        .map_err(|e| e.to_string())?;

    // Strict language lock: send ISO-639-1 code without an English prompt.
    let mut form = multipart::Form::new()
        .part("file", file_part)
        .text("model", GROQ_MODEL)
        .text("response_format", "json");
    if s.language == "ar" {
        form = form.text("language", "ar");
    } else if s.language == "en" {
        form = form.text("language", "en");
    }

    let sw = Instant::now();
    let resp = client
        .post("https://api.groq.com/openai/v1/audio/transcriptions")
        .bearer_auth(s.groq_api_key.trim())
        .multipart(form)
        .send()
        .map_err(map_reqwest_err)?;

    let status = resp.status().as_u16();
    let reason = resp.status().canonical_reason().unwrap_or("Error").to_string();
    let body = resp.text().unwrap_or_default();
    logger::write(&format!(
        "timing groq: model={GROQ_MODEL} lang={} audioKB={} total={}ms",
        s.language,
        pcm.len() / 1024,
        sw.elapsed().as_millis()
    ));
    ensure_success(status, &reason, &body, "Groq")?;
    let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    Ok(v.get("text")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .trim()
        .to_string())
}

// ---------- OpenAI ----------

fn transcribe_openai(s: &AppSettings, pcm: &[u8]) -> Result<String, String> {
    let client = http_client(30)?;
    let model = if s.openai_model.trim().is_empty() {
        DEFAULT_OPENAI_MODEL
    } else {
        s.openai_model.trim()
    };
    let wav = build_wav(pcm);
    let file_part = multipart::Part::bytes(wav)
        .file_name("dictation.wav")
        .mime_str("audio/wav")
        .map_err(|e| e.to_string())?;

    let mut form = multipart::Form::new()
        .part("file", file_part)
        .text("model", model.to_string())
        .text("response_format", "json");
    if s.language == "ar" {
        form = form.text("language", "ar");
    } else if s.language == "en" {
        form = form.text("language", "en");
    }

    let sw = Instant::now();
    let resp = client
        .post("https://api.openai.com/v1/audio/transcriptions")
        .bearer_auth(s.openai_api_key.trim())
        .multipart(form)
        .send()
        .map_err(map_reqwest_err)?;

    let status = resp.status().as_u16();
    let reason = resp.status().canonical_reason().unwrap_or("Error").to_string();
    let body = resp.text().unwrap_or_default();
    logger::write(&format!(
        "timing openai: model={model} lang={} audioKB={} total={}ms",
        s.language,
        pcm.len() / 1024,
        sw.elapsed().as_millis()
    ));
    ensure_success(status, &reason, &body, "OpenAI")?;
    let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    Ok(v.get("text")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .trim()
        .to_string())
}

// ---------- Deepgram Nova-3 ----------

fn transcribe_deepgram(s: &AppSettings, pcm: &[u8]) -> Result<String, String> {
    let client = http_client(30)?;
    let lang = match s.language.as_str() {
        "ar" => "ar-EG",
        "en" => "en",
        _ => "multi",
    };
    let url = format!(
        "https://api.deepgram.com/v1/listen?model={DEEPGRAM_MODEL}&language={}&smart_format=true&punctuate=true",
        urlencoding::encode(lang)
    );

    let sw = Instant::now();
    let resp = client
        .post(&url)
        .header("Authorization", format!("Token {}", s.deepgram_api_key.trim()))
        .header("Content-Type", "audio/wav")
        .body(build_wav(pcm))
        .send()
        .map_err(map_reqwest_err)?;

    let status = resp.status().as_u16();
    let reason = resp.status().canonical_reason().unwrap_or("Error").to_string();
    let body = resp.text().unwrap_or_default();
    logger::write(&format!(
        "timing deepgram: model={DEEPGRAM_MODEL} language={lang} audioKB={} total={}ms",
        pcm.len() / 1024,
        sw.elapsed().as_millis()
    ));
    ensure_success(status, &reason, &body, "Deepgram")?;
    let v: Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let transcript = v
        .pointer("/results/channels/0/alternatives/0/transcript")
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(transcript)
}

// ---------- Google Gemini ----------

fn gemini_prompt(language: &str) -> &'static str {
    match language {
        "ar" => {
            "STRICT LANGUAGE LOCK: ARABIC ONLY. \
            Transcribe speech in Arabic script only, exactly as spoken (Egyptian dialect is fine). \
            Do NOT auto-detect another language. Do NOT translate into English or any other language. \
            If a non-Arabic word is spoken, transliterate it into Arabic script. \
            Return only the Arabic transcribed text with punctuation, no commentary."
        }
        "en" => {
            "STRICT LANGUAGE LOCK: ENGLISH ONLY. \
            Transcribe speech in English only, exactly as spoken. \
            Do NOT auto-detect another language. Do NOT translate from or into Arabic or any other language. \
            Return only the English transcribed text with punctuation, no commentary."
        }
        _ => {
            "Transcribe Arabic and English speech only, exactly as spoken \
            (Egyptian dialect is fine). Keep English words in English and Arabic words \
            in Arabic - do not translate. Ignore any other language. \
            Return only the transcribed text, with punctuation, no commentary."
        }
    }
}

fn transcribe_gemini(
    s: &mut AppSettings,
    pcm: &[u8],
    cancel: &Arc<AtomicBool>,
) -> Result<String, String> {
    if cancel.load(Ordering::SeqCst) {
        return Err("Cancelled".to_string());
    }
    match transcribe_gemini_once(s, pcm, None) {
        Ok(text) => Ok(text),
        Err(err) if err.starts_with("Gemini API 404") && s.gemini_model != GEMINI_FALLBACK_MODEL => {
            logger::write(&format!(
                "gemini model retired ({}), falling back to {GEMINI_FALLBACK_MODEL}",
                s.gemini_model
            ));
            s.gemini_model = GEMINI_FALLBACK_MODEL.to_string();
            s.save();
            transcribe_gemini_once(s, pcm, Some(GEMINI_FALLBACK_MODEL))
        }
        Err(err)
            if (err.starts_with("Gemini API 503") || err.starts_with("Gemini API 429"))
                && s.gemini_model != GEMINI_FALLBACK_MODEL =>
        {
            let short = &err[..err.len().min(60)];
            logger::write(&format!(
                "gemini busy ({short}), retrying with {GEMINI_FALLBACK_MODEL}"
            ));
            transcribe_gemini_once(s, pcm, Some(GEMINI_FALLBACK_MODEL))
        }
        Err(err) => Err(err),
    }
}

fn transcribe_gemini_once(
    s: &AppSettings,
    pcm: &[u8],
    forced_model: Option<&str>,
) -> Result<String, String> {
    let client = http_client(30)?;
    let model = forced_model
        .filter(|m| !m.trim().is_empty())
        .or_else(|| {
            if s.gemini_model.trim().is_empty() {
                None
            } else {
                Some(s.gemini_model.trim())
            }
        })
        .unwrap_or(DEFAULT_GEMINI_MODEL);

    let b64 = BASE64.encode(build_wav(pcm));
    let m = model.to_lowercase();
    let gen_cfg = if m.contains("transcribe") || m.contains("tts") || m.contains("image") {
        json!({ "temperature": 0 })
    } else if m.contains("2.5") {
        json!({ "temperature": 0, "thinkingConfig": { "thinkingBudget": 0 } })
    } else if m.contains("3.") || m.contains("4.") || m.contains("latest") {
        json!({ "temperature": 0, "thinkingConfig": { "thinkingLevel": "MINIMAL" } })
    } else {
        json!({ "temperature": 0 })
    };

    let body = json!({
        "contents": [{
            "parts": [
                { "text": gemini_prompt(&s.language) },
                { "inline_data": { "mime_type": "audio/wav", "data": b64 } }
            ]
        }],
        "generationConfig": gen_cfg
    });

    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
        urlencoding::encode(model)
    );

    let sw = Instant::now();
    let resp = client
        .post(&url)
        .header("x-goog-api-key", s.gemini_api_key.trim())
        .header("Content-Type", "application/json")
        .json(&body)
        .send()
        .map_err(map_reqwest_err)?;

    let status = resp.status().as_u16();
    let reason = resp.status().canonical_reason().unwrap_or("Error").to_string();
    let text = resp.text().unwrap_or_default();
    logger::write(&format!(
        "timing gemini: model={model} lang={} audioKB={} total={}ms",
        s.language,
        pcm.len() / 1024,
        sw.elapsed().as_millis()
    ));
    ensure_success(status, &reason, &text, "Gemini")?;

    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut out = String::new();
    if let Some(parts) = v
        .pointer("/candidates/0/content/parts")
        .and_then(|p| p.as_array())
    {
        for p in parts {
            if let Some(t) = p.get("text").and_then(|x| x.as_str()) {
                out.push_str(t);
            }
        }
    }
    Ok(out.trim().to_string())
}

// ---------- Lightweight Key Verification ----------

pub fn test_connection(provider: &str, api_key: &str) -> (bool, String) {
    let key = api_key.trim();
    if key.is_empty() {
        return (false, "Paste an API key first".to_string());
    }
    let client = match http_client(15) {
        Ok(c) => c,
        Err(e) => return (false, e),
    };

    let req = match provider {
        "gemini" => client
            .get("https://generativelanguage.googleapis.com/v1beta/models?pageSize=1")
            .header("x-goog-api-key", key),
        "deepgram" => client
            .get("https://api.deepgram.com/v1/projects")
            .header("Authorization", format!("Token {key}")),
        "openai" => client
            .get("https://api.openai.com/v1/models")
            .bearer_auth(key),
        _ => client
            .get("https://api.groq.com/openai/v1/models")
            .bearer_auth(key),
    };

    let sw = Instant::now();
    match req.send() {
        Ok(resp) => {
            let code = resp.status().as_u16();
            let ms = sw.elapsed().as_millis();
            if resp.status().is_success() {
                (true, format!("Connected ({ms} ms)"))
            } else if code == 401 || code == 403 {
                (false, format!("Invalid or unauthorized key (HTTP {code})"))
            } else {
                (false, format!("Server responded HTTP {code}"))
            }
        }
        Err(e) if e.is_timeout() => (false, "Connection timed out".to_string()),
        Err(e) => (false, format!("Network error: {e}")),
    }
}

// ---------- GitHub Releases Update Checker ----------

pub fn check_latest_update(current_version: &str) -> UpdateCheckResult {
    let releases_url = "https://github.com/Elmoshy/aedictation/releases".to_string();
    let client = match http_client(12) {
        Ok(c) => c,
        Err(e) => {
            return UpdateCheckResult {
                has_update: false,
                latest_version: String::new(),
                url: releases_url,
                message: format!("Check failed: {e}"),
            }
        }
    };

    let resp = client
        .get("https://api.github.com/repos/Elmoshy/aedictation/releases/latest")
        .header("User-Agent", format!("AEDictation/{current_version}"))
        .header("Accept", "application/vnd.github+json")
        .send();

    match resp {
        Ok(r) if r.status().is_success() => {
            let body = r.text().unwrap_or_default();
            if let Ok(v) = serde_json::from_str::<Value>(&body) {
                let tag = v
                    .get("tag_name")
                    .and_then(|t| t.as_str())
                    .unwrap_or("")
                    .trim()
                    .trim_start_matches(['v', 'V']);
                let url = v
                    .get("html_url")
                    .and_then(|u| u.as_str())
                    .unwrap_or(&releases_url)
                    .to_string();
                let cur = current_version.trim().trim_start_matches(['v', 'V']);
                if let (Some(vl), Some(vc)) = (parse_semver(tag), parse_semver(cur)) {
                    if vl > vc {
                        return UpdateCheckResult {
                            has_update: true,
                            latest_version: tag.to_string(),
                            url,
                            message: format!("Update available: v{tag}"),
                        };
                    } else {
                        return UpdateCheckResult {
                            has_update: false,
                            latest_version: tag.to_string(),
                            url,
                            message: format!("You are up to date (v{cur})"),
                        };
                    }
                }
                return UpdateCheckResult {
                    has_update: false,
                    latest_version: tag.to_string(),
                    url,
                    message: if tag.is_empty() {
                        "No release version found".to_string()
                    } else {
                        format!("Latest release: v{tag}")
                    },
                };
            }
            UpdateCheckResult {
                has_update: false,
                latest_version: String::new(),
                url: releases_url,
                message: "Could not parse release info".to_string(),
            }
        }
        Ok(r) => UpdateCheckResult {
            has_update: false,
            latest_version: String::new(),
            url: releases_url,
            message: format!("Could not check releases (HTTP {})", r.status().as_u16()),
        },
        Err(e) => UpdateCheckResult {
            has_update: false,
            latest_version: String::new(),
            url: releases_url,
            message: format!("Check failed: {e}"),
        },
    }
}

fn parse_semver(s: &str) -> Option<(u32, u32, u32)> {
    let mut parts = s.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts
        .next()
        .unwrap_or("0")
        .split(['-', '+'])
        .next()?
        .parse()
        .ok()?;
    Some((major, minor, patch))
}
