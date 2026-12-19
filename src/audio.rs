use std::sync::{
    atomic::{AtomicBool, AtomicI32, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

pub const SAMPLE_RATE: u32 = 16_000;
const SPEECH_PEAK_THRESHOLD: i32 = 1200;
const MAX_DURATION: Duration = Duration::from_secs(180);
const BUFFERS: usize = 3;
const BUFFER_MS: u32 = 200;
const BUFFER_BYTES: usize = (SAMPLE_RATE * 2 * BUFFER_MS / 1000) as usize;

#[derive(Debug, Clone)]
pub struct MicDevice {
    pub index: i32,
    pub name: String,
}

#[inline]
pub fn peak_i16(sample: i16) -> i32 {
    if sample == i16::MIN {
        32768
    } else {
        (sample as i32).abs()
    }
}

pub fn trim_silence(pcm: &[u8]) -> Vec<u8> {
    let frame_samples = (SAMPLE_RATE / 50) as usize;
    let margin_samples = (SAMPLE_RATE / 4) as usize;
    let total_samples = pcm.len() / 2;
    if total_samples < frame_samples {
        return pcm.to_vec();
    }

    let mut first_loud: Option<usize> = None;
    let mut last_loud: usize = 0;

    let mut f = 0usize;
    while f * frame_samples < total_samples {
        let start = f * frame_samples;
        let end = (start + frame_samples).min(total_samples);
        let mut peak = 0i32;
        for i in start..end {
            let s = i16::from_le_bytes([pcm[i * 2], pcm[i * 2 + 1]]);
            let v = peak_i16(s);
            if v > peak {
                peak = v;
            }
        }
        if peak > 700 {
            if first_loud.is_none() {
                first_loud = Some(start);
            }
            last_loud = end;
        }
        f += 1;
    }

    let Some(first) = first_loud else {
        return Vec::new();
    };
    let from = first.saturating_sub(margin_samples);
    let to = (last_loud + margin_samples).min(total_samples);
    pcm[from * 2..to * 2].to_vec()
}

pub fn build_wav(pcm: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32 + pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // Mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

pub struct AudioService {
    pub device_id: i32,
    pub silence_ms: i32,
    shared: Arc<SharedState>,
    #[cfg(windows)]
    handle: usize,
    #[cfg(windows)]
    headers: Vec<*mut windows_sys::Win32::Media::Audio::WAVEHDR>,
    #[cfg(windows)]
    buffers: Vec<Vec<u8>>,
    #[cfg(windows)]
    _ctx: Option<Box<CallbackCtx>>,
}

unsafe impl Send for AudioService {}

struct SharedState {
    active: AtomicBool,
    closing: AtomicBool,
    in_callback: AtomicI32,
    silence_ms: AtomicI32,
    pcm: Mutex<Vec<u8>>,
    level: Mutex<f32>,
    speech_seen: AtomicBool,
    auto_stop_fired: AtomicBool,
    started_at: Mutex<Instant>,
    last_loud_at: Mutex<Instant>,
    on_level: Mutex<Option<Box<dyn Fn(f32) + Send + Sync>>>,
    on_silence_timeout: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
}

#[cfg(windows)]
struct CallbackCtx {
    shared: Arc<SharedState>,
}

impl AudioService {
    pub fn new() -> Self {
        Self {
            device_id: -1,
            silence_ms: 1200,
            shared: Arc::new(SharedState {
                active: AtomicBool::new(false),
                closing: AtomicBool::new(false),
                in_callback: AtomicI32::new(0),
                silence_ms: AtomicI32::new(1200),
                pcm: Mutex::new(Vec::new()),
                level: Mutex::new(0.0),
                speech_seen: AtomicBool::new(false),
                auto_stop_fired: AtomicBool::new(false),
                started_at: Mutex::new(Instant::now()),
                last_loud_at: Mutex::new(Instant::now()),
                on_level: Mutex::new(None),
                on_silence_timeout: Mutex::new(None),
            }),
            #[cfg(windows)]
            handle: 0,
            #[cfg(windows)]
            headers: Vec::new(),
            #[cfg(windows)]
            buffers: Vec::new(),
            #[cfg(windows)]
            _ctx: None,
        }
    }

    pub fn set_on_level<F>(&self, f: F)
    where
        F: Fn(f32) + Send + Sync + 'static,
    {
        if let Ok(mut slot) = self.shared.on_level.lock() {
            *slot = Some(Box::new(f));
        }
    }

    pub fn set_on_silence_timeout<F>(&self, f: F)
    where
        F: Fn() + Send + Sync + 'static,
    {
        if let Ok(mut slot) = self.shared.on_silence_timeout.lock() {
            *slot = Some(Box::new(f));
        }
    }

    pub fn is_recording(&self) -> bool {
        self.shared.active.load(Ordering::SeqCst)
    }

    pub fn get_devices() -> Vec<MicDevice> {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Media::Audio::{
                waveInGetDevCapsW, waveInGetNumDevs, WAVEINCAPSW,
            };
            let mut list = Vec::new();
            unsafe {
                let count = waveInGetNumDevs();
                for i in 0..count {
                    let mut caps: WAVEINCAPSW = std::mem::zeroed();
                    let r = waveInGetDevCapsW(
                        i as usize,
                        &mut caps,
                        std::mem::size_of::<WAVEINCAPSW>() as u32,
                    );
                    let name = if r == 0 {
                        let sz_pname = std::ptr::addr_of!(caps.szPname).read_unaligned();
                        let end = sz_pname
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(sz_pname.len());
                        let s = String::from_utf16_lossy(&sz_pname[..end]).trim().to_string();
                        if s.is_empty() {
                            format!("Microphone {}", i + 1)
                        } else {
                            s
                        }
                    } else {
                        format!("Microphone {}", i + 1)
                    };
                    list.push(MicDevice {
                        index: i as i32,
                        name,
                    });
                }
            }
            list
        }
        #[cfg(not(windows))]
        {
            Vec::new()
        }
    }

    #[cfg(windows)]
    pub fn start(&mut self) -> Result<(), String> {
        use std::mem::size_of;
        use windows_sys::Win32::Media::Audio::{
            waveInAddBuffer, waveInOpen, waveInPrepareHeader, waveInStart, CALLBACK_FUNCTION,
            HWAVEIN, WAVEFORMATEX, WAVEHDR, WAVE_FORMAT_PCM, WAVE_MAPPER,
        };

        if self.is_recording() {
            return Ok(());
        }

        if let Ok(mut pcm) = self.shared.pcm.lock() {
            pcm.clear();
        }
        self.shared.silence_ms.store(self.silence_ms, Ordering::SeqCst);
        self.shared.speech_seen.store(false, Ordering::SeqCst);
        self.shared.auto_stop_fired.store(false, Ordering::SeqCst);
        let now = Instant::now();
        if let Ok(mut s) = self.shared.started_at.lock() {
            *s = now;
        }
        if let Ok(mut l) = self.shared.last_loud_at.lock() {
            *l = now;
        }

        let fmt = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };

        let ctx = Box::new(CallbackCtx {
            shared: Arc::clone(&self.shared),
        });
        let ctx_ptr = &*ctx as *const CallbackCtx as usize;

        let mut h_in: HWAVEIN = std::ptr::null_mut();
        let dev_id = if self.device_id < 0 {
            WAVE_MAPPER
        } else {
            self.device_id as u32
        };

        let mut r = unsafe {
            waveInOpen(
                &mut h_in,
                dev_id,
                &fmt,
                wave_in_callback as *const () as usize,
                ctx_ptr,
                CALLBACK_FUNCTION,
            )
        };
        if r != 0 && self.device_id >= 0 {
            crate::logger::write(&format!(
                "mic device {} open failed: {r}, using default device",
                self.device_id
            ));
            r = unsafe {
                waveInOpen(
                    &mut h_in,
                    WAVE_MAPPER,
                    &fmt,
                    wave_in_callback as *const () as usize,
                    ctx_ptr,
                    CALLBACK_FUNCTION,
                )
            };
        }
        if r != 0 {
            return Err(format!("waveInOpen failed: {r}"));
        }

        self.handle = h_in as usize;
        self._ctx = Some(ctx);
        self.headers.clear();
        self.buffers.clear();

        for _ in 0..BUFFERS {
            let mut buf = vec![0u8; BUFFER_BYTES];
            let hdr = Box::into_raw(Box::new(WAVEHDR {
                lpData: buf.as_mut_ptr(),
                dwBufferLength: BUFFER_BYTES as u32,
                dwBytesRecorded: 0,
                dwUser: 0,
                dwFlags: 0,
                dwLoops: 0,
                lpNext: std::ptr::null_mut(),
                reserved: 0,
            }));
            unsafe {
                waveInPrepareHeader(h_in, hdr, size_of::<WAVEHDR>() as u32);
                waveInAddBuffer(h_in, hdr, size_of::<WAVEHDR>() as u32);
            }
            self.buffers.push(buf);
            self.headers.push(hdr);
        }

        self.shared.closing.store(false, Ordering::SeqCst);
        let sr = unsafe { waveInStart(h_in) };
        if sr != 0 {
            self.close_internal();
            return Err(format!("waveInStart failed: {sr}"));
        }
        self.shared.active.store(true, Ordering::SeqCst);
        Ok(())
    }

    #[cfg(not(windows))]
    pub fn start(&mut self) -> Result<(), String> {
        Err("Audio capture requires Windows (waveIn API)".into())
    }

    #[cfg(windows)]
    pub fn stop(&mut self) -> Vec<u8> {
        use windows_sys::Win32::Media::Audio::{waveInReset, waveInStop, HWAVEIN};

        let was_active = self.shared.active.swap(false, Ordering::SeqCst);
        self.shared.closing.store(true, Ordering::SeqCst);
        if !was_active {
            return Vec::new();
        }

        let h_in = self.handle as HWAVEIN;
        if !h_in.is_null() {
            unsafe {
                waveInStop(h_in);
                waveInReset(h_in);
            }
        }

        let deadline = Instant::now() + Duration::from_secs(2);
        while self.shared.in_callback.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }

        let raw = self
            .shared
            .pcm
            .lock()
            .map(|p| p.clone())
            .unwrap_or_default();
        self.close_internal();

        let trimmed = trim_silence(&raw);
        if trimmed.len() != raw.len() {
            crate::logger::write(&format!(
                "audio trim: {} -> {} bytes",
                raw.len(),
                trimmed.len()
            ));
        }
        trimmed
    }

    #[cfg(not(windows))]
    pub fn stop(&mut self) -> Vec<u8> {
        Vec::new()
    }

    #[cfg(windows)]
    fn close_internal(&mut self) {
        use std::mem::size_of;
        use windows_sys::Win32::Media::Audio::{
            waveInClose, waveInStop, waveInUnprepareHeader, HWAVEIN, WAVEHDR,
        };

        let h_in = self.handle as HWAVEIN;
        if !h_in.is_null() {
            unsafe {
                waveInStop(h_in);
                for &hdr in &self.headers {
                    waveInUnprepareHeader(h_in, hdr, size_of::<WAVEHDR>() as u32);
                }
                waveInClose(h_in);
            }
            self.handle = 0;
        }
        for hdr in self.headers.drain(..) {
            unsafe {
                drop(Box::from_raw(hdr));
            }
        }
        self.buffers.clear();
        self._ctx = None;
    }
}

impl Drop for AudioService {
    fn drop(&mut self) {
        if self.is_recording() {
            let _ = self.stop();
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn wave_in_callback(
    h_in: windows_sys::Win32::Media::Audio::HWAVEIN,
    u_msg: u32,
    dw_instance: usize,
    dw_param1: usize,
    _dw_param2: usize,
) {
    use std::mem::size_of;
    use windows_sys::Win32::Media::Audio::{waveInAddBuffer, WAVEHDR};
    const WIM_DATA: u32 = 0x3C0;

    if u_msg != WIM_DATA || dw_instance == 0 || dw_param1 == 0 {
        return;
    }

    let ctx = &*(dw_instance as *const CallbackCtx);
    let shared = &ctx.shared;
    if !shared.active.load(Ordering::SeqCst) {
        return;
    }

    shared.in_callback.fetch_add(1, Ordering::SeqCst);
    let hdr_ptr = dw_param1 as *mut WAVEHDR;
    let hdr = &*hdr_ptr;

    if hdr.dwBytesRecorded > 0 && !hdr.lpData.is_null() {
        let chunk = std::slice::from_raw_parts(hdr.lpData, hdr.dwBytesRecorded as usize);
        let pcm_count = if let Ok(mut pcm) = shared.pcm.lock() {
            pcm.extend_from_slice(chunk);
            pcm.len()
        } else {
            0
        };

        let mut peak = 0i32;
        let mut i = 0;
        while i + 1 < chunk.len() {
            let sample = i16::from_le_bytes([chunk[i], chunk[i + 1]]);
            let v = peak_i16(sample);
            if v > peak {
                peak = v;
            }
            i += 2;
        }
        let level = (peak as f32 / 32768.0 * 2.4).min(1.0);
        if let Ok(mut l) = shared.level.lock() {
            *l = level;
        }
        if let Ok(cb) = shared.on_level.lock() {
            if let Some(ref f) = *cb {
                f(level);
            }
        }

        let now = Instant::now();
        let silence_ms = shared.silence_ms.load(Ordering::SeqCst);
        if peak > SPEECH_PEAK_THRESHOLD {
            shared.speech_seen.store(true, Ordering::SeqCst);
            if let Ok(mut l) = shared.last_loud_at.lock() {
                *l = now;
            }
        } else if !shared.auto_stop_fired.load(Ordering::SeqCst)
            && shared.speech_seen.load(Ordering::SeqCst)
            && silence_ms > 0
            && pcm_count > SAMPLE_RATE as usize
        {
            let elapsed_ms = shared
                .last_loud_at
                .lock()
                .map(|l| now.duration_since(*l).as_millis() as i32)
                .unwrap_or(0);
            if elapsed_ms >= silence_ms {
                shared.auto_stop_fired.store(true, Ordering::SeqCst);
                if let Ok(cb) = shared.on_silence_timeout.lock() {
                    if let Some(ref f) = *cb {
                        f();
                    }
                }
            }
        } else if !shared.auto_stop_fired.load(Ordering::SeqCst) {
            let elapsed = shared
                .started_at
                .lock()
                .map(|s| now.duration_since(*s))
                .unwrap_or_default();
            if elapsed >= MAX_DURATION {
                shared.auto_stop_fired.store(true, Ordering::SeqCst);
                if let Ok(cb) = shared.on_silence_timeout.lock() {
                    if let Some(ref f) = *cb {
                        f();
                    }
                }
            }
        }
    }

    if shared.active.load(Ordering::SeqCst) && !shared.closing.load(Ordering::SeqCst) {
        waveInAddBuffer(h_in, hdr_ptr, size_of::<WAVEHDR>() as u32);
    }
    shared.in_callback.fetch_sub(1, Ordering::SeqCst);
}
