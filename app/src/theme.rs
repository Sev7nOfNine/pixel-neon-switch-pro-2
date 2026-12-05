//! Steady Frame's seven themes and its style (src/app/main.cpp, THEMES and ApplyTheme),
//! same names, same colours, same sizes.

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke, TextStyle};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

pub struct Theme {
    pub name: &'static str,
    pub bg: u32,
    pub panel: u32,
    pub panel_hi: u32,
    pub panel_act: u32,
    /// The second word of the title.
    pub title: u32,
    /// The names of the blocks.
    pub section: u32,
    /// Section titles of SETTINGS, the live drawing, GAMES and MAPPINGS.
    pub accent: u32,
    /// Check marks, radio dots.
    pub check: u32,
    /// Waiting (no controller, paused).
    pub warn: u32,
    /// Remapping live.
    pub ok: u32,
    pub text: u32,
    pub dim: u32,
    pub border: u32,
    pub border_lt: u32,
    /// The background of the live drawing.
    pub graph: u32,
    /// The Windows title bar and window frame.
    pub caption: u32,
    pub frame: u32,
    /// The neon contour around the blocks.
    pub glow: u32,
    /// The controller's drawing (the window frame colour, except NEON's turquoise).
    pub pad: u32,
    /// A pressed button, on the drawing and its label: the theme's own accent, the second colour
    /// of its DUO icon (Mel, 05/12/2026: NEON pink, EXPANSE orange...).
    pub press: u32,
    pub light: bool,
}

#[rustfmt::skip]
pub const THEMES: [Theme; 7] = [
    Theme { name: "EXPANSE", bg: 0x101418, panel: 0x161B22, panel_hi: 0x1D242D, panel_act: 0x232C37, title: 0x5FD7FF, section: 0x6E7681, accent: 0x5FD7FF, check: 0x5FD7FF, warn: 0xE8A23A, ok: 0xE87722,
            text: 0xC9D1D9, dim: 0x6E7681, border: 0x2A3038, border_lt: 0x22282F, graph: 0x0C1013, caption: 0x0D1114, frame: 0x5FD7FF, glow: 0x2A3038, pad: 0x5FD7FF, press: 0xE87722, light: false },
    // NEON is Steady Frame's NEON, pink, one turquoise only (Mel, 05/12/2026): the controller's
    // drawing and the contours of the blocks and boxes are turquoise, no blue.
    Theme { name: "NEON", bg: 0x15122B, panel: 0x241F45, panel_hi: 0x2C2650, panel_act: 0x3A2350, title: 0xFF5FB8, section: 0xFF5FB8, accent: 0x4FF0D8, check: 0x4FF0D8, warn: 0xFFC257, ok: 0x4FF0D8,
            text: 0xE9E4F7, dim: 0xA79FC4, border: 0xA1468A, border_lt: 0x2C2650, graph: 0x08071A, caption: 0x15122B, frame: 0xFF5FB8, glow: 0x4FF0D8, pad: 0x4FF0D8, press: 0xFF5FB8, light: false },
    Theme { name: "LCARS", bg: 0x000000, panel: 0x0E0B12, panel_hi: 0x1B1622, panel_act: 0x272030, title: 0xFF9900, section: 0x9A7FA8, accent: 0xFF9900, check: 0xCC99CC, warn: 0xFF6633, ok: 0x9999FF,
            text: 0xFFCC99, dim: 0x9A7FA8, border: 0x6E4E70, border_lt: 0x261C2C, graph: 0x050407, caption: 0x000000, frame: 0xFF9900, glow: 0x6E4E70, pad: 0xFF9900, press: 0x9999FF, light: false },
    Theme { name: "BORG", bg: 0x050805, panel: 0x0B120B, panel_hi: 0x112011, panel_act: 0x172B17, title: 0x39FF6A, section: 0x4F7A58, accent: 0x39FF6A, check: 0x39FF6A, warn: 0xD9C83F, ok: 0x39FF6A,
            text: 0xB8F5C4, dim: 0x4F7A58, border: 0x1F4A2A, border_lt: 0x132613, graph: 0x030503, caption: 0x050805, frame: 0x39FF6A, glow: 0x1F4A2A, pad: 0x39FF6A, press: 0xD9C83F, light: false },
    Theme { name: "SLATE", bg: 0x2E3440, panel: 0x3B4252, panel_hi: 0x434C5E, panel_act: 0x4C566A, title: 0x88C0D0, section: 0x88C0D0, accent: 0x88C0D0, check: 0xA3BE8C, warn: 0xEBCB8B, ok: 0xA3BE8C,
            text: 0xECEFF4, dim: 0x9AA3B5, border: 0x4C566A, border_lt: 0x3E4656, graph: 0x272C36, caption: 0x2E3440, frame: 0x88C0D0, glow: 0x4C566A, pad: 0x88C0D0, press: 0xEBCB8B, light: false },
    Theme { name: "SOFT", bg: 0xD9D6CF, panel: 0xE4E1DA, panel_hi: 0xCFCBC2, panel_act: 0xC4BFB5, title: 0xB4532A, section: 0x7A5A9A, accent: 0xB4532A, check: 0xB4532A, warn: 0xA87A1E, ok: 0xB4532A,
            text: 0x2A2824, dim: 0x6E6A62, border: 0xB3AEA4, border_lt: 0xC9C5BC, graph: 0xE4E1DA, caption: 0xD9D6CF, frame: 0xB4532A, glow: 0xB3AEA4, pad: 0xB4532A, press: 0x7A5A9A, light: true },
    Theme { name: "DAYLIGHT", bg: 0xF4F6F8, panel: 0xFFFFFF, panel_hi: 0xE8EDF2, panel_act: 0xDCE4EC, title: 0x0A7BD6, section: 0x0A7BD6, accent: 0x0A7BD6, check: 0x0A7BD6, warn: 0xC8561A, ok: 0x1F9D4C,
            text: 0x1D2733, dim: 0x6B7785, border: 0xC9D2DC, border_lt: 0xE3E8EE, graph: 0xFFFFFF, caption: 0xF4F6F8, frame: 0x0A7BD6, glow: 0xC9D2DC, pad: 0x0A7BD6, press: 0x1F9D4C, light: true },
];

/// EXPANSE first, like Steady Frame.
static THEME: AtomicUsize = AtomicUsize::new(0);

pub fn th() -> &'static Theme {
    &THEMES[THEME.load(Ordering::Relaxed).min(THEMES.len() - 1)]
}

pub fn index() -> usize {
    THEME.load(Ordering::Relaxed).min(THEMES.len() - 1)
}

pub fn set(i: usize) {
    THEME.store(i.min(THEMES.len() - 1), Ordering::SeqCst);
}

pub fn set_by_name(name: &str) {
    // The short-lived "PIXEL NEON" of an earlier build is NEON now.
    let name = if name.trim().eq_ignore_ascii_case("PIXEL NEON") { "NEON" } else { name };
    if let Some(i) = THEMES.iter().position(|t| t.name.eq_ignore_ascii_case(name.trim())) {
        set(i);
    }
}

pub fn c(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// A colour with transparency, blended like Dear ImGui does (in gamma space), so a 2 % white
/// stays a 2 % white.
pub fn ca(rgb: u32, alpha: u8) -> Color32 {
    let m = |v: u32| ((v & 0xFF) * alpha as u32 / 255) as u8;
    Color32::from_rgba_premultiplied(m(rgb >> 16), m(rgb >> 8), m(rgb), alpha)
}

/// Steady Frame's font size and its title size, in points.
pub const BODY: f32 = 16.0;
pub const TITLE: f32 = 24.0;
/// ImGui's frame: the font plus FramePadding.y (5) on each side.
pub const FRAME_H: f32 = 26.0;
pub const PAD: f32 = 12.0;

pub fn body() -> FontId {
    FontId::proportional(BODY)
}

pub fn load_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "share_tech_mono".into(),
        Arc::new(FontData::from_static(include_bytes!("../assets/fonts/ShareTechMono-Regular.ttf"))),
    );
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.entry(fam).or_default().insert(0, "share_tech_mono".into());
    }
    ctx.set_fonts(fonts);
}

/// ApplyTheme of Steady Frame: rounding 3/2, borders 1, padding 12, frame padding (8, 5),
/// item spacing (8, 7), scrollbar 10.
pub fn apply(ctx: &egui::Context) {
    let t = th();
    let mut st = (*ctx.style()).clone();
    st.text_styles = [
        (TextStyle::Heading, FontId::proportional(TITLE)),
        (TextStyle::Body, FontId::proportional(BODY)),
        (TextStyle::Monospace, FontId::monospace(BODY)),
        (TextStyle::Button, FontId::proportional(BODY)),
        (TextStyle::Small, FontId::proportional(13.0)),
    ]
    .into();
    st.spacing.item_spacing = egui::vec2(8.0, 7.0);
    st.spacing.button_padding = egui::vec2(8.0, 5.0);
    st.spacing.interact_size = egui::vec2(40.0, FRAME_H);
    st.spacing.window_margin = Margin::same(12);
    st.spacing.menu_margin = Margin::same(6);
    st.spacing.scroll.bar_width = 10.0;
    st.spacing.scroll.floating = false;
    // The grab in the panel colours, like Steady Frame's ScrollbarGrab, not in the text colour.
    st.spacing.scroll.foreground_color = false;
    st.spacing.combo_height = 300.0;
    st.interaction.tooltip_delay = 0.25;

    let v = &mut st.visuals;
    *v = if t.light { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.override_text_color = Some(c(t.text));
    v.panel_fill = c(t.bg);
    v.window_fill = ca(t.panel, 250);
    v.extreme_bg_color = c(t.panel);
    v.faint_bg_color = if t.light { ca(0x000000, 8) } else { ca(0xFFFFFF, 5) };
    v.code_bg_color = c(t.graph);
    v.hyperlink_color = c(t.accent);
    v.warn_fg_color = c(t.warn);
    v.error_fg_color = c(0xFF3B3B);
    v.selection.bg_fill = ca(t.accent, 64);
    v.selection.stroke = Stroke::new(1.0, c(t.accent));
    v.window_stroke = Stroke::new(1.0, c(t.border));
    v.window_corner_radius = CornerRadius::same(3);
    v.menu_corner_radius = CornerRadius::same(3);
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.popup_shadow = egui::epaint::Shadow::NONE;
    v.text_cursor.stroke = Stroke::new(2.0, c(t.text));
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = c(t.bg);
    w.noninteractive.weak_bg_fill = c(t.bg);
    w.noninteractive.bg_stroke = Stroke::new(1.0, c(t.border));
    w.noninteractive.fg_stroke = Stroke::new(1.0, c(t.text));
    for (wv, fill) in [(&mut w.inactive, t.panel_hi), (&mut w.hovered, t.panel_act), (&mut w.active, t.border), (&mut w.open, t.panel_act)] {
        wv.bg_fill = c(fill);
        wv.weak_bg_fill = c(fill);
        wv.corner_radius = CornerRadius::same(2);
        wv.fg_stroke = Stroke::new(1.0, c(t.text));
        wv.bg_stroke = Stroke::new(1.0, c(t.border));
        wv.expansion = 0.0;
    }
    ctx.set_style(st);
}
