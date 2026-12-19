use crate::ui::theme::Palette;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use std::time::{Duration, Instant};

const BARS: usize = 18;

#[derive(Debug, Clone)]
pub enum IndicatorState {
    Hidden,
    Recording { started_at: Instant },
    Processing { started_at: Instant },
    Done { text: String, hide_at: Instant },
    Error { msg: String, started_at: Instant, hide_at: Instant },
}

pub struct IndicatorOverlay {
    pub state: IndicatorState,
    peak: f32,
    hist: [f32; BARS],
    disp: [f32; BARS],
    last_tick: Instant,
    tick_count: u64,
}

impl IndicatorOverlay {
    pub fn new() -> Self {
        Self {
            state: IndicatorState::Hidden,
            peak: 0.0,
            hist: [0.0; BARS],
            disp: [0.0; BARS],
            last_tick: Instant::now(),
            tick_count: 0,
        }
    }

    pub fn push_level(&mut self, level: f32) {
        if level > self.peak {
            self.peak = level;
        }
    }

    pub fn show_recording(&mut self) {
        self.hist = [0.0; BARS];
        self.disp = [0.0; BARS];
        self.peak = 0.0;
        self.tick_count = 0;
        self.last_tick = Instant::now();
        self.state = IndicatorState::Recording {
            started_at: Instant::now(),
        };
    }

    pub fn show_processing(&mut self) {
        self.state = IndicatorState::Processing {
            started_at: Instant::now(),
        };
    }

    pub fn show_done(&mut self, text: String) {
        let short = truncate_display(&text, 34);
        self.state = IndicatorState::Done {
            text: short,
            hide_at: Instant::now() + Duration::from_millis(1400),
        };
    }

    pub fn show_error(&mut self, msg: String) {
        let short = truncate_display(&msg, 34);
        let now = Instant::now();
        self.state = IndicatorState::Error {
            msg: short,
            started_at: now,
            hide_at: now + Duration::from_millis(2400),
        };
    }

    pub fn hide(&mut self) {
        self.state = IndicatorState::Hidden;
    }

    pub fn is_visible(&self) -> bool {
        !matches!(self.state, IndicatorState::Hidden)
    }

    pub fn tick(&mut self) {
        let now = Instant::now();
        match self.state {
            IndicatorState::Done { hide_at, .. } | IndicatorState::Error { hide_at, .. } => {
                if now >= hide_at {
                    self.state = IndicatorState::Hidden;
                }
            }
            IndicatorState::Recording { .. } => {
                if now.duration_since(self.last_tick) >= Duration::from_millis(50) {
                    self.last_tick = now;
                    let v = self.peak;
                    self.peak *= 0.5;
                    if (self.tick_count & 1) == 0 {
                        self.hist.rotate_left(1);
                        self.hist[BARS - 1] = v;
                    }
                    self.tick_count = self.tick_count.wrapping_add(1);
                    for i in 0..BARS {
                        self.disp[i] += (self.hist[i] - self.disp[i]) * 0.38;
                    }
                }
            }
            _ => {}
        }
    }

    pub fn render(&self, ctx: &egui::Context, palette: &Palette) {
        if !self.is_visible() {
            return;
        }

        let (pill_w, shake_x) = match &self.state {
            IndicatorState::Recording { .. } => (168.0, 0.0),
            IndicatorState::Processing { .. } => (134.0, 0.0),
            IndicatorState::Done { text, .. } => {
                ((64.0 + text.chars().count() as f32 * 6.5).clamp(112.0, 260.0), 0.0)
            }
            IndicatorState::Error { msg, started_at, .. } => {
                let t = started_at.elapsed().as_secs_f32();
                let shake = if t < 0.42 {
                    (t * 48.0).sin() * 5.0 * (1.0 - t / 0.42)
                } else {
                    0.0
                };
                ((64.0 + msg.chars().count() as f32 * 6.5).clamp(112.0, 260.0), shake)
            }
            IndicatorState::Hidden => return,
        };

        let viewport_id = egui::ViewportId::from_hash_of("aedictation_indicator_pill");
        let builder = egui::ViewportBuilder::default()
            .with_title("AEDictation Indicator")
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_inner_size([pill_w + 16.0, 48.0]);

        ctx.show_viewport_immediate(viewport_id, builder, |ctx, _class| {
            let panel_frame = egui::Frame::none().fill(Color32::TRANSPARENT);
            egui::CentralPanel::default()
                .frame(panel_frame)
                .show(ctx, |ui| {
                    let avail = ui.max_rect();
                    let center = Pos2::new(avail.center().x + shake_x, avail.center().y);
                    let pill_rect = Rect::from_center_size(center, Vec2::new(pill_w, 34.0));
                    let painter = ui.painter();

                    painter.rect(
                        pill_rect,
                        Rounding::same(17.0),
                        palette.pill_bg,
                        Stroke::new(1.0_f32, palette.pill_border),
                    );

                    match &self.state {
                        IndicatorState::Recording { started_at } => {
                            let t = started_at.elapsed().as_secs_f32();
                            let pulse = 0.25 + 0.75 * (0.5 + 0.5 * (t * 4.5).sin());
                            let dot_c = Pos2::new(pill_rect.left() + 18.0, pill_rect.center().y);
                            painter.circle_filled(
                                dot_c,
                                6.5,
                                Color32::from_rgba_unmultiplied(0xFF, 0x5A, 0x5C, (pulse * 70.0) as u8),
                            );
                            painter.circle_filled(
                                dot_c,
                                3.6,
                                Color32::from_rgba_unmultiplied(0xFF, 0x5A, 0x5C, (pulse * 255.0) as u8),
                            );

                            // 18-bar waveform
                            let wave_left = pill_rect.left() + 34.0;
                            let wave_w = 78.0;
                            let bar_w = 2.4;
                            let gap = (wave_w - BARS as f32 * bar_w) / (BARS as f32 - 1.0);
                            for i in 0..BARS {
                                let lvl = self.disp[i].clamp(0.0, 1.0);
                                let h = 2.5 + lvl * 14.0;
                                let x = wave_left + i as f32 * (bar_w + gap);
                                let y = pill_rect.center().y - h / 2.0;
                                let alpha = ((0.45 + 0.55 * lvl) * 255.0) as u8;
                                let col = Color32::from_rgba_unmultiplied(
                                    palette.accent.r(),
                                    palette.accent.g(),
                                    palette.accent.b(),
                                    alpha,
                                );
                                painter.rect_filled(
                                    Rect::from_min_size(Pos2::new(x, y), Vec2::new(bar_w, h)),
                                    Rounding::same(1.2),
                                    col,
                                );
                            }

                            let secs = started_at.elapsed().as_secs();
                            let timer = format!("{}:{:02}", secs / 60, secs % 60);
                            painter.text(
                                Pos2::new(pill_rect.right() - 14.0, pill_rect.center().y),
                                Align2::RIGHT_CENTER,
                                timer,
                                FontId::monospace(11.5),
                                palette.fg,
                            );
                        }
                        IndicatorState::Processing { started_at } => {
                            let angle = started_at.elapsed().as_secs_f32() * 6.5;
                            let c = Pos2::new(pill_rect.left() + 20.0, pill_rect.center().y);
                            let r = 6.5;
                            let steps = 10;
                            for s in 0..steps {
                                let a0 = angle + (s as f32 / steps as f32) * std::f32::consts::TAU * 0.72;
                                let a1 = angle + ((s + 1) as f32 / steps as f32) * std::f32::consts::TAU * 0.72;
                                let p0 = Pos2::new(c.x + a0.cos() * r, c.y + a0.sin() * r);
                                let p1 = Pos2::new(c.x + a1.cos() * r, c.y + a1.sin() * r);
                                let alpha = ((s + 1) as f32 / steps as f32 * 255.0) as u8;
                                let col = Color32::from_rgba_unmultiplied(
                                    palette.accent.r(),
                                    palette.accent.g(),
                                    palette.accent.b(),
                                    alpha,
                                );
                                painter.line_segment([p0, p1], Stroke::new(2.0_f32, col));
                            }
                            painter.text(
                                Pos2::new(pill_rect.left() + 36.0, pill_rect.center().y),
                                Align2::LEFT_CENTER,
                                "Transcribing…",
                                FontId::proportional(12.5),
                                palette.fg,
                            );
                        }
                        IndicatorState::Done { text, .. } => {
                            let c = Pos2::new(pill_rect.left() + 18.0, pill_rect.center().y);
                            painter.circle_filled(c, 9.0, palette.accent_tint);
                            painter.text(
                                c,
                                Align2::CENTER_CENTER,
                                "✓",
                                FontId::proportional(11.5),
                                palette.accent,
                            );
                            painter.text(
                                Pos2::new(pill_rect.left() + 34.0, pill_rect.center().y),
                                Align2::LEFT_CENTER,
                                text,
                                FontId::proportional(12.0),
                                palette.fg,
                            );
                        }
                        IndicatorState::Error { msg, .. } => {
                            let c = Pos2::new(pill_rect.left() + 18.0, pill_rect.center().y);
                            painter.circle_filled(c, 9.0, palette.danger_bg);
                            painter.text(
                                c,
                                Align2::CENTER_CENTER,
                                "!",
                                FontId::proportional(12.0),
                                palette.danger,
                            );
                            painter.text(
                                Pos2::new(pill_rect.left() + 34.0, pill_rect.center().y),
                                Align2::LEFT_CENTER,
                                msg,
                                FontId::proportional(12.0),
                                palette.fg,
                            );
                        }
                        IndicatorState::Hidden => {}
                    }
                });
        });
    }
}

fn truncate_display(s: &str, max_chars: usize) -> String {
    let clean = s.replace(['\r', '\n'], " ");
    let count = clean.chars().count();
    if count > max_chars {
        let mut t: String = clean.chars().take(max_chars).collect();
        t.push_str("...");
        t
    } else {
        clean
    }
}
