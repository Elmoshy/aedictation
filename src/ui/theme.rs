use eframe::egui::{Color32, Rounding, Stroke, Visuals};

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub shell_bg: Color32,
    pub top_bar_bg: Color32,
    pub sidebar_bg: Color32,
    pub card_bg: Color32,
    pub card_border: Color32,
    pub field_bg: Color32,
    pub divider: Color32,
    pub fg: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_tint: Color32,
    pub danger: Color32,
    pub danger_bg: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub pill_bg: Color32,
    pub pill_border: Color32,
}

impl Palette {
    pub fn for_theme(dark: bool) -> Self {
        if dark {
            Self {
                dark: true,
                shell_bg: Color32::from_rgb(0x10, 0x14, 0x15),
                top_bar_bg: Color32::from_rgb(0x18, 0x1C, 0x1D),
                sidebar_bg: Color32::from_rgb(0x18, 0x1C, 0x1D),
                card_bg: Color32::from_rgb(0x1C, 0x20, 0x21),
                card_border: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x14),
                field_bg: Color32::from_rgb(0x14, 0x18, 0x19),
                divider: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x14),
                fg: Color32::from_rgb(0xE0, 0xE3, 0xE4),
                muted: Color32::from_rgb(0x88, 0x92, 0x95),
                accent: Color32::from_rgb(0x87, 0xD2, 0xE1),
                accent_tint: Color32::from_rgba_unmultiplied(0x87, 0xD2, 0xE1, 0x26),
                danger: Color32::from_rgb(0xFF, 0x5A, 0x5C),
                danger_bg: Color32::from_rgba_unmultiplied(0xFF, 0x5A, 0x5C, 0x28),
                ok: Color32::from_rgb(0x2E, 0xCC, 0x71),
                warn: Color32::from_rgb(0xF5, 0xA6, 0x23),
                pill_bg: Color32::from_rgba_unmultiplied(0x18, 0x1C, 0x1D, 0xF0),
                pill_border: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x18),
            }
        } else {
            Self {
                dark: false,
                shell_bg: Color32::from_rgb(0xF2, 0xF7, 0xF7),
                top_bar_bg: Color32::from_rgb(0xF7, 0xFA, 0xFA),
                sidebar_bg: Color32::from_rgb(0xEE, 0xF4, 0xF5),
                card_bg: Color32::from_rgb(0xFF, 0xFF, 0xFF),
                card_border: Color32::from_rgba_unmultiplied(0xBE, 0xC8, 0xCB, 0x80),
                field_bg: Color32::from_rgb(0xF5, 0xF8, 0xF9),
                divider: Color32::from_rgba_unmultiplied(0xBE, 0xC8, 0xCB, 0x55),
                fg: Color32::from_rgb(0x18, 0x1C, 0x1D),
                muted: Color32::from_rgb(0x6F, 0x79, 0x7B),
                accent: Color32::from_rgb(0x00, 0x51, 0x5C),
                accent_tint: Color32::from_rgba_unmultiplied(0x00, 0x51, 0x5C, 0x1F),
                danger: Color32::from_rgb(0xBA, 0x1A, 0x1A),
                danger_bg: Color32::from_rgba_unmultiplied(0xBA, 0x1A, 0x1A, 0x18),
                ok: Color32::from_rgb(0x0F, 0x76, 0x6E),
                warn: Color32::from_rgb(0xB4, 0x53, 0x09),
                pill_bg: Color32::from_rgba_unmultiplied(0xF7, 0xFA, 0xFA, 0xF5),
                pill_border: Color32::from_rgba_unmultiplied(0xBE, 0xC8, 0xCB, 0x66),
            }
        }
    }

    pub fn apply_to_ctx(&self, ctx: &eframe::egui::Context) {
        let mut visuals = if self.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.panel_fill = self.shell_bg;
        visuals.window_fill = self.card_bg;
        visuals.window_rounding = Rounding::same(12.0);
        visuals.window_stroke = Stroke::new(1.0_f32, self.card_border);
        visuals.widgets.noninteractive.bg_fill = self.card_bg;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.fg);
        visuals.widgets.inactive.bg_fill = self.field_bg;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.fg);
        visuals.widgets.inactive.rounding = Rounding::same(8.0);
        visuals.widgets.hovered.bg_fill = self.accent_tint;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.accent);
        visuals.widgets.hovered.rounding = Rounding::same(8.0);
        visuals.widgets.active.bg_fill = self.accent;
        visuals.widgets.active.fg_stroke = Stroke::new(
            1.0_f32,
            if self.dark {
                Color32::from_rgb(0x0B, 0x0F, 0x10)
            } else {
                Color32::WHITE
            },
        );
        visuals.widgets.active.rounding = Rounding::same(8.0);
        visuals.selection.bg_fill = self.accent_tint;
        visuals.selection.stroke = Stroke::new(1.0_f32, self.accent);
        ctx.set_visuals(visuals);
    }
}
