//! Wootility v5 design tokens, egui visuals, and Win32 dark title-bar integration.

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Visuals};

use crate::config::KeycapTheme;

// Exact Wootility v5 Dark Palette
pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0D, 0x11);
pub const RAIL: Color32 = Color32::from_rgb(0x10, 0x13, 0x19);
pub const RAIL_BORDER: Color32 = Color32::from_rgb(0x1E, 0x23, 0x30);
pub const SURFACE: Color32 = Color32::from_rgb(0x15, 0x19, 0x22);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x1B, 0x20, 0x2C);
pub const SURFACE_BORDER: Color32 = Color32::from_rgb(0x23, 0x29, 0x38);
pub const WELL: Color32 = Color32::from_rgb(0x0D, 0x10, 0x16);

pub const CHASSIS: Color32 = Color32::from_rgb(0x12, 0x15, 0x1D);
pub const PLATE: Color32 = Color32::from_rgb(0x09, 0x0B, 0x0F);
pub const KEY_SKIRT: Color32 = Color32::from_rgb(0x1C, 0x21, 0x2E);
pub const KEY_FACE: Color32 = Color32::from_rgb(0x23, 0x29, 0x38);

pub const YELLOW: Color32 = Color32::from_rgb(0xFA, 0xCC, 0x15);
pub const YELLOW_INK: Color32 = Color32::from_rgb(0x0B, 0x0D, 0x11);
pub const YELLOW_SOFT: Color32 = Color32::from_rgb(0x2B, 0x25, 0x12);

pub const CYAN: Color32 = Color32::from_rgb(0x38, 0xBD, 0xF8);
pub const CYAN_SOFT: Color32 = Color32::from_rgb(0x12, 0x26, 0x33);

pub const PURPLE: Color32 = Color32::from_rgb(0xA8, 0x55, 0xF7);
pub const PURPLE_SOFT: Color32 = Color32::from_rgb(0x24, 0x17, 0x34);

pub const GREEN: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
pub const GREEN_SOFT: Color32 = Color32::from_rgb(0x11, 0x29, 0x1C);

pub const RED: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
pub const RED_SOFT: Color32 = Color32::from_rgb(0x2F, 0x14, 0x18);

pub const TEXT1: Color32 = Color32::from_rgb(0xF3, 0xF4, 0xF6);
pub const TEXT2: Color32 = Color32::from_rgb(0x9C, 0xA3, 0xAF);
pub const TEXT3: Color32 = Color32::from_rgb(0x4B, 0x55, 0x63);

#[derive(Clone, Copy, Debug)]
pub struct KeycapPalette {
    pub skirt: Color32,
    pub face: Color32,
    pub mod_skirt: Color32,
    pub mod_face: Color32,
    pub accent: Color32,
}

pub fn keycap_palette(theme: KeycapTheme, custom_accent: Color32) -> KeycapPalette {
    match theme {
        KeycapTheme::ObsidianStealth => KeycapPalette {
            skirt: KEY_SKIRT,
            face: KEY_FACE,
            mod_skirt: Color32::from_rgb(0x16, 0x1A, 0x24),
            mod_face: Color32::from_rgb(0x1D, 0x22, 0x30),
            accent: custom_accent,
        },
        KeycapTheme::CyberYellow => KeycapPalette {
            skirt: Color32::from_rgb(0x1E, 0x22, 0x2C),
            face: Color32::from_rgb(0x28, 0x2E, 0x3C),
            mod_skirt: Color32::from_rgb(0x6E, 0x57, 0x0B),
            mod_face: Color32::from_rgb(0xD4, 0xA9, 0x10),
            accent: YELLOW,
        },
        KeycapTheme::GmkRedSamurai => KeycapPalette {
            skirt: Color32::from_rgb(0x4A, 0x17, 0x1D),
            face: Color32::from_rgb(0x66, 0x20, 0x28),
            mod_skirt: Color32::from_rgb(0x1A, 0x1A, 0x22),
            mod_face: Color32::from_rgb(0x25, 0x25, 0x30),
            accent: Color32::from_rgb(0xE8, 0xC1, 0x70),
        },
        KeycapTheme::KarusCrimson => KeycapPalette {
            skirt: Color32::from_rgb(0x3B, 0x12, 0x1A),
            face: Color32::from_rgb(0x52, 0x19, 0x24),
            mod_skirt: Color32::from_rgb(0x24, 0x14, 0x28),
            mod_face: Color32::from_rgb(0x34, 0x1C, 0x3B),
            accent: RED,
        },
        KeycapTheme::ElMoradBlue => KeycapPalette {
            skirt: Color32::from_rgb(0x13, 0x29, 0x4B),
            face: Color32::from_rgb(0x1B, 0x3A, 0x6B),
            mod_skirt: Color32::from_rgb(0x10, 0x1E, 0x34),
            mod_face: Color32::from_rgb(0x16, 0x2C, 0x4C),
            accent: CYAN,
        },
    }
}

pub fn parse_hex_color(hex: &str) -> Color32 {
    let trimmed = hex.trim().trim_start_matches('#');
    if trimmed.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&trimmed[0..2], 16),
            u8::from_str_radix(&trimmed[2..4], 16),
            u8::from_str_radix(&trimmed[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    YELLOW
}

pub fn apply_visuals_with(ctx: &egui::Context, dark: bool, accent: Color32) {
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let soft = accent.gamma_multiply(0.18);
    if dark {
        visuals.panel_fill = BG;
        visuals.window_fill = SURFACE;
        visuals.extreme_bg_color = WELL;
        visuals.faint_bg_color = SURFACE_HOVER;
        visuals.widgets.noninteractive.bg_fill = SURFACE;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, SURFACE_BORDER);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT1);
        visuals.widgets.inactive.bg_fill = SURFACE_HOVER;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, SURFACE_BORDER);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT2);
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x23, 0x29, 0x38);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT1);
    } else {
        visuals.panel_fill = Color32::from_rgb(0xEE, 0xF2, 0xF7);
        visuals.window_fill = Color32::from_rgb(0xF8, 0xFA, 0xFC);
        visuals.extreme_bg_color = Color32::from_rgb(0xE2, 0xE8, 0xF0);
    }
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.bg_fill = soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.selection.bg_fill = soft;
    visuals.selection.stroke = Stroke::new(1.2_f32, accent);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(8);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size = egui::vec2(32.0, 28.0);
    ctx.set_style(style);
}

/// Integrate the Windows 11 native title bar with dark or light chrome.
pub fn apply_win11_titlebar(dark: bool) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
        };
        use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return;
        }
        let flag: i32 = if dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &flag as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        // COLORREF is 0x00BBGGRR -> #101319 dark or #EFF2F7 light
        let caption_bgr: u32 = if dark { 0x0019_1310 } else { 0x00F7_F2EF };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption_bgr as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

pub fn card() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, SURFACE_BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(15, 13))
}

/// Flagship CNC-beveled stage frame (Wootility v5 + Synapse 4 hero deck wrapper).
pub fn hero_card(accent: Color32) -> Frame {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.1_f32, accent.gamma_multiply(0.24)))
        .corner_radius(CornerRadius::same(11))
        .inner_margin(Margin::symmetric(16, 12))
}

pub fn subcard() -> Frame {
    Frame::new()
        .fill(WELL)
        .stroke(Stroke::new(1.0_f32, RAIL_BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 9))
}

/// Full-width card wrapper so grid columns always stretch to 100% of allocated width.
pub fn card_full<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    let w = ui.available_width();
    card().show(ui, |ui| {
        ui.set_min_width((w - 30.0).max(120.0));
        add_contents(ui)
    })
}

/// Full-width hero stage wrapper.
pub fn hero_card_full<R>(
    ui: &mut egui::Ui,
    accent: Color32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let w = ui.available_width();
    hero_card(accent).show(ui, |ui| {
        ui.set_min_width((w - 32.0).max(120.0));
        add_contents(ui)
    })
}

/// Full-width nested subcard wrapper.
pub fn subcard_full<R>(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
    let w = ui.available_width();
    subcard().show(ui, |ui| {
        ui.set_min_width((w - 24.0).max(100.0));
        add_contents(ui)
    })
}

/// Crisp telemetry pill with leading status dot (SteelSeries GG / Razer Synapse style).
pub fn metric_badge(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    Frame::new()
        .fill(WELL)
        .stroke(Stroke::new(1.0_f32, accent.gamma_multiply(0.32)))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(9, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (dot, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 3.0, accent);
                ui.label(RichText::new(label).size(10.5).color(TEXT2));
                ui.label(RichText::new(value).monospace().size(11.0).strong().color(accent));
            });
        });
}

pub fn note_frame(bg: Color32, border: Color32) -> Frame {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(12, 8))
}

pub fn eyebrow(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text.to_ascii_uppercase())
            .size(10.0)
            .strong()
            .color(TEXT3),
    );
}

pub fn pill(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, fg.gamma_multiply(0.32)))
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(9, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).strong().color(fg));
        });
}

pub fn chip(ui: &mut egui::Ui, label: &str, active: bool, accent: Color32) -> egui::Response {
    let fill = if active {
        accent.gamma_multiply(0.18)
    } else {
        SURFACE_HOVER
    };
    let stroke = if active { accent } else { SURFACE_BORDER };
    let fg = if active { accent } else { TEXT2 };
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).strong().color(fg))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, stroke))
            .corner_radius(CornerRadius::same(8))
            .min_size(egui::vec2(0.0, 28.0)),
    )
}

pub fn primary_yellow_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(12.5).strong().color(YELLOW_INK))
            .fill(YELLOW)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(egui::vec2(0.0, 30.0)),
    )
}

pub fn ghost_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).strong().color(TEXT2))
            .fill(SURFACE_HOVER)
            .stroke(Stroke::new(1.0_f32, SURFACE_BORDER))
            .corner_radius(CornerRadius::same(8))
            .min_size(egui::vec2(0.0, 30.0)),
    )
}
