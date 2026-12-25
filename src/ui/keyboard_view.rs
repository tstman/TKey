//! Wootility v5 67-key 65% mechanical keyboard widget rendered with `egui::Painter`.
//!
//! Centered `#12151D` chassis (12 px corners, recessed plate), dual-layer keycaps
//! (`#1C212E` skirt + `#232938` raised face), `#FACC15` selection glow, marquee
//! selection, and contextual overlays for Performance, Lighting, Remap, and Live.

use std::collections::{BTreeSet, HashSet};

use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

use crate::config::profile::{Lighting, Performance, RemapAction};
use crate::config::Keymap;
use crate::ui::theme::{
    self, KeycapPalette, CHASSIS, CYAN, PLATE, PURPLE, RED, SURFACE_BORDER, TEXT1, TEXT2, TEXT3,
    YELLOW,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeckMode {
    Performance,
    Lighting,
    Remap { fn_layer: bool },
    Live,
    ProfilePreview,
}

#[derive(Clone, Debug, Default)]
pub struct Selection {
    pub keys: BTreeSet<u8>,
    pub anchor: Option<u8>,
}

impl Selection {
    pub fn contains(&self, idx: u8) -> bool {
        self.keys.contains(&idx)
    }

    pub fn clear(&mut self) {
        self.keys.clear();
        self.anchor = None;
    }

    pub fn only(&mut self, idx: u8) {
        self.keys.clear();
        self.keys.insert(idx);
        self.anchor = Some(idx);
    }

    pub fn set_group(&mut self, indices: &[u8]) {
        self.keys.clear();
        for &idx in indices {
            self.keys.insert(idx);
        }
        self.anchor = indices.first().copied();
    }

    pub fn matches_group(&self, indices: &[u8]) -> bool {
        self.keys.len() == indices.len() && indices.iter().all(|i| self.keys.contains(i))
    }

    pub fn insert(&mut self, idx: u8) {
        self.keys.insert(idx);
    }

    pub fn toggle(&mut self, idx: u8) {
        if !self.keys.remove(&idx) {
            self.keys.insert(idx);
        }
        self.anchor = Some(idx);
    }

    pub fn sorted(&self) -> Vec<u8> {
        self.keys.iter().copied().collect()
    }

    pub fn label_summary(&self, keymap: &Keymap, max_items: usize) -> String {
        if self.keys.is_empty() {
            return "Tuş seçilmedi".into();
        }
        let mut labels: Vec<String> = self
            .keys
            .iter()
            .map(|i| keymap.label_for(Some(*i)))
            .collect();
        let extra = labels.len().saturating_sub(max_items);
        labels.truncate(max_items);
        if extra > 0 {
            format!("{} +{extra} tuş", labels.join(", "))
        } else {
            labels.join(", ")
        }
    }
}

pub struct KeyboardState<'a> {
    pub keymap: &'a Keymap,
    pub perf: &'a Performance,
    pub live: &'a [u16],
    pub colors: &'a [[u8; 3]],
    pub light: &'a Lighting,
    pub keymap_actions: &'a [[u8; 4]],
    pub fn_actions: &'a [[u8; 4]],
    pub selected: &'a mut Selection,
    pub drag_origin: &'a mut Option<u8>,
    pub risky: &'a HashSet<u8>,
    pub pending: &'a HashSet<u8>,
    pub os_pressed: &'a HashSet<u8>,
    pub keycap_palette: KeycapPalette,
    pub heatmap: Option<&'a [u32]>,
    pub preview_colors: Option<&'a [[u8; 3]]>,
    pub reactive_levels: Option<&'a [f32]>,
    pub scan_focus: Option<&'a HashSet<u8>>,
    pub brush_mode: bool,
    pub mode: DeckMode,
    pub live_active: bool,
    pub compact: bool,
    pub show_ko_badges: bool,
}

#[derive(Clone, Debug, Default)]
pub struct KeyboardResponse {
    pub clicked: Option<u8>,
    pub double_clicked: Option<u8>,
    pub hovered: Option<u8>,
    pub hovered_mm: Option<f32>,
    pub painted: Vec<u8>,
}

pub fn show(ui: &mut egui::Ui, state: KeyboardState<'_>) -> KeyboardResponse {
    let mut output = KeyboardResponse::default();
    let avail_w = ui.available_width().max(440.0);
    let screen_h = ui.ctx().screen_rect().height();
    let max_unit = if state.compact {
        if screen_h >= 1000.0 {
            56.0
        } else if screen_h >= 900.0 {
            50.0
        } else {
            45.0
        }
    } else if screen_h >= 1000.0 {
        66.0
    } else {
        58.0
    };
    let bezel = if state.compact { 12.0 } else { 16.0 };
    let plate_pad = if state.compact { 6.0 } else { 8.0 };
    let unit = ((avail_w - (bezel + plate_pad) * 2.0 - 16.0) / 16.0).clamp(24.0, max_unit);
    let deck_w = unit * 16.0 + (bezel + plate_pad) * 2.0;
    let key_h = unit * 0.94;
    let row_pitch = unit * 1.03;
    let deck_h = row_pitch * 5.0 - (row_pitch - key_h) + (bezel + plate_pad) * 2.0;

    let (deck_resp, painter) = ui.allocate_painter(Vec2::new(avail_w, deck_h), Sense::drag());
    let deck_min = Pos2::new(
        deck_resp.rect.left() + ((avail_w - deck_w) * 0.5).max(0.0),
        deck_resp.rect.top(),
    );
    let chassis_rect = Rect::from_min_size(deck_min, Vec2::new(deck_w, deck_h));
    let plate_rect = chassis_rect.shrink(bezel * 0.65);

    // CNC anodized 65% chassis (#12151D, 12px radius, brushed top chamfer + recessed FR4 plate)
    painter.rect_filled(
        chassis_rect.translate(Vec2::new(0.0, 3.0)),
        13.0,
        Color32::from_black_alpha(125),
    );
    painter.rect_filled(chassis_rect, 12.0, CHASSIS);
    painter.line_segment(
        [
            Pos2::new(chassis_rect.left() + 14.0, chassis_rect.top() + 1.2),
            Pos2::new(chassis_rect.right() - 14.0, chassis_rect.top() + 1.2),
        ],
        Stroke::new(1.0_f32, Color32::from_white_alpha(20)),
    );
    painter.rect_stroke(
        chassis_rect,
        12.0,
        Stroke::new(1.1_f32, SURFACE_BORDER),
        StrokeKind::Inside,
    );
    painter.rect_filled(plate_rect, 9.0, PLATE);
    painter.rect_stroke(
        plate_rect,
        9.0,
        Stroke::new(1.0_f32, Color32::from_black_alpha(165)),
        StrokeKind::Inside,
    );
    // Corner machined standoff accents
    let screw_inset = 7.5_f32;
    for sp in [
        Pos2::new(chassis_rect.left() + screw_inset, chassis_rect.top() + screw_inset),
        Pos2::new(chassis_rect.right() - screw_inset, chassis_rect.top() + screw_inset),
        Pos2::new(chassis_rect.left() + screw_inset, chassis_rect.bottom() - screw_inset),
        Pos2::new(chassis_rect.right() - screw_inset, chassis_rect.bottom() - screw_inset),
    ] {
        painter.circle_filled(sp, 1.8, Color32::from_white_alpha(18));
    }

    let origin = chassis_rect.min + Vec2::splat(bezel + plate_pad);

    let mut rects: Vec<(u8, Rect)> = Vec::with_capacity(state.keymap.keys.len());
    for key in &state.keymap.keys {
        let Some(idx) = key.idx else { continue };
        let gap = 2.0;
        let x = origin.x + key.x * unit + gap;
        let y = origin.y + key.row as f32 * row_pitch + gap;
        let w = key.w * unit - gap * 2.0;
        let h = key_h - gap * 2.0;
        rects.push((idx, Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))));
    }

    let modifiers = ui.input(|i| i.modifiers);
    let pointer_down = ui.input(|i| i.pointer.primary_down());
    let pointer = ui.input(|i| i.pointer.hover_pos());

    for (idx, rect) in &rects {
        let response = ui.interact(
            *rect,
            ui.id().with(("kb900l-key", *idx)),
            Sense::click_and_drag(),
        );
        if response.hovered() {
            output.hovered = Some(*idx);
            let mm = state.live.get(*idx as usize).copied().unwrap_or(0) as f32 / 100.0;
            output.hovered_mm = Some(mm);
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if response.double_clicked() && !state.brush_mode {
            state.selected.only(*idx);
            output.double_clicked = Some(*idx);
        } else if response.clicked() {
            if state.brush_mode {
                output.painted.push(*idx);
            } else if modifiers.shift {
                let anchor = state.selected.anchor.unwrap_or(*idx);
                range_select(
                    state.keymap,
                    &mut state.selected.keys,
                    anchor,
                    *idx,
                    modifiers.ctrl || modifiers.command,
                );
                state.selected.anchor = Some(*idx);
            } else if modifiers.ctrl || modifiers.command {
                state.selected.toggle(*idx);
            } else if !state.selected.contains(*idx) || state.selected.keys.len() == 1 {
                state.selected.only(*idx);
            } else {
                state.selected.anchor = Some(*idx);
            }
            output.clicked = Some(*idx);
        }
        if response.drag_started() {
            *state.drag_origin = Some(*idx);
            if state.brush_mode {
                output.painted.push(*idx);
            } else if !modifiers.ctrl && !modifiers.shift {
                state.selected.only(*idx);
            } else {
                state.selected.insert(*idx);
                state.selected.anchor = Some(*idx);
            }
        }
    }

    if pointer_down {
        if state.brush_mode {
            if let Some(ptr) = pointer {
                for (idx, rect) in &rects {
                    if rect.contains(ptr) {
                        output.painted.push(*idx);
                    }
                }
            }
        } else if let (Some(_origin), Some(ptr)) = (*state.drag_origin, pointer) {
            for (idx, rect) in &rects {
                if rect.contains(ptr) && !state.selected.contains(*idx) {
                    state.selected.insert(*idx);
                }
            }
        }
    } else if state.drag_origin.is_some() {
        *state.drag_origin = None;
    }

    // Marquee box selection
    let mut marquee: Option<Rect> = None;
    if !state.brush_mode && deck_resp.dragged() && state.drag_origin.is_none() {
        if let (Some(start), Some(cur)) = (
            ui.input(|i| i.pointer.press_origin()),
            ui.input(|i| i.pointer.interact_pos()),
        ) {
            let box_rect = Rect::from_two_pos(start, cur);
            if box_rect.width() > 6.0 || box_rect.height() > 6.0 {
                marquee = Some(box_rect);
                if !modifiers.ctrl && !modifiers.shift {
                    state.selected.clear();
                }
                for (idx, rect) in &rects {
                    if box_rect.intersects(*rect) {
                        state.selected.insert(*idx);
                    }
                }
            }
        }
    }

    let max_heat = state
        .heatmap
        .and_then(|h| h.iter().copied().max())
        .unwrap_or(0);

    // Dual-layer Wootility / VIA keycap render pass
    for (idx, rect) in &rects {
        let Some(key) = state.keymap.key(*idx) else { continue };
        let selected = state.selected.contains(*idx);
        let hovered = output.hovered == Some(*idx);
        let risky = state.risky.contains(idx);
        let is_pending = state.pending.contains(idx);
        let is_mod = key.w > 1.15
            || matches!(idx, 1 | 71 | 85 | 86 | 87 | 88 | 77 | 82 | 83 | 89);
        let base_skirt = if is_mod {
            state.keycap_palette.mod_skirt
        } else {
            state.keycap_palette.skirt
        };
        let base_face = if is_mod {
            state.keycap_palette.mod_face
        } else {
            state.keycap_palette.face
        };
        let rt_on = state
            .perf
            .mode
            .get(*idx as usize)
            .map(|m| *m & 0x80 != 0)
            .unwrap_or(false);
        let live_raw = state.live.get(*idx as usize).copied().unwrap_or(0);
        let live_mm = live_raw as f32 / 100.0;
        let act = state
            .perf
            .actuation
            .get(*idx as usize)
            .copied()
            .unwrap_or(200);
        let os_held = state.os_pressed.contains(idx);
        let hw_held = state.live_active && live_raw >= act.clamp(15, 25);
        let pressed = hw_held || os_held;

        let base_glow = if let Some(prev) = state.preview_colors {
            let rgb = prev.get(*idx as usize).copied().unwrap_or([0, 0, 0]);
            Color32::from_rgb(rgb[0], rgb[1], rgb[2])
        } else {
            key_glow(*idx, state.light, state.colors)
        };
        let is_reactive_hw = state.preview_colors.is_none()
            && matches!(state.light.effect, 5 | 8 | 19);
        let glow = if is_reactive_hw {
            let r_lvl = state
                .reactive_levels
                .and_then(|v| v.get(*idx as usize).copied())
                .unwrap_or(0.0)
                .clamp(0.0, 1.0);
            base_glow.gamma_multiply(0.08 + 0.92 * r_lvl)
        } else {
            base_glow
        };

        // Lighting mode translucent switch-plate underglow bloom + pressed cyan highlight
        if matches!(state.mode, DeckMode::Lighting)
            && (state.preview_colors.is_some() || (state.light.bright > 0 && state.light.effect != 0))
        {
            let strength = if state.preview_colors.is_some() {
                0.28
            } else {
                0.15 + 0.075 * state.light.bright.min(4) as f32
            };
            painter.rect_filled(rect.expand(4.5), 10.0, glow.gamma_multiply(strength * 0.45));
            painter.rect_filled(rect.expand(2.2), 8.0, glow.gamma_multiply(strength));
        } else if pressed {
            painter.rect_filled(rect.expand(2.8), 8.5, CYAN.gamma_multiply(0.28));
        } else if selected {
            painter.rect_filled(
                rect.expand(2.2),
                8.5,
                state.keycap_palette.accent.gamma_multiply(0.20),
            );
        }

        // Outer keycap skirt + bottom depth lip
        painter.rect_filled(rect.translate(Vec2::new(0.0, 1.0)), 6.5, Color32::from_black_alpha(75));
        painter.rect_filled(*rect, 6.5, base_skirt);

        // Slightly upward-shifted inner key face
        let press_shift = if state.live_active && live_raw > 0 {
            (live_mm / 3.5).clamp(0.0, 1.0) * 2.2
        } else if os_held {
            1.6
        } else {
            0.0
        };
        let face_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 3.0, rect.top() + 1.8 + press_shift),
            Pos2::new(rect.right() - 3.0, rect.bottom() - 5.2 + press_shift),
        );
        let mut face_fill = base_face;
        if matches!(state.mode, DeckMode::Lighting)
            && (state.preview_colors.is_some() || (state.light.bright > 0 && state.light.effect != 0))
        {
            let mix = if state.preview_colors.is_some() {
                0.52
            } else {
                0.22 + 0.06 * state.light.bright.min(4) as f32
            };
            face_fill = blend(base_face, glow, mix);
        } else if max_heat > 0 {
            if let Some(hm) = state.heatmap {
                let cnt = hm.get(*idx as usize).copied().unwrap_or(0);
                if cnt > 0 {
                    let ratio = (cnt as f32 / max_heat as f32).clamp(0.0, 1.0);
                    let heat_col = if ratio < 0.5 {
                        blend(CYAN, YELLOW, ratio * 2.0)
                    } else {
                        blend(YELLOW, RED, (ratio - 0.5) * 2.0)
                    };
                    face_fill = blend(base_face, heat_col, 0.25 + ratio * 0.45);
                }
            }
        }
        if selected {
            face_fill = blend(face_fill, state.keycap_palette.accent, 0.16);
        }
        if pressed {
            face_fill = blend(face_fill, CYAN, 0.26);
        }
        painter.rect_filled(face_rect, 5.0, face_fill);
        let _ = theme::BG;

        // Live travel mode bottom-to-top depth meter (fast 2-pass render, zero excess quads)
        if (matches!(state.mode, DeckMode::Live) || state.live_active) && live_raw > 0 {
            let frac = (live_mm / 3.5).clamp(0.0, 1.0);
            let fill_h = (face_rect.height() - 2.0) * frac;
            let fill_rect = Rect::from_min_max(
                Pos2::new(face_rect.left() + 1.5, face_rect.bottom() - 1.0 - fill_h),
                Pos2::new(face_rect.right() - 1.5, face_rect.bottom() - 1.0),
            );
            let col = blend(YELLOW, CYAN, frac).gamma_multiply(if pressed { 0.58 } else { 0.36 });
            painter.rect_filled(fill_rect, 2.5, col);
            painter.line_segment(
                [
                    Pos2::new(fill_rect.left() + 1.0, fill_rect.top()),
                    Pos2::new(fill_rect.right() - 1.0, fill_rect.top()),
                ],
                Stroke::new(1.5_f32, if pressed { CYAN } else { YELLOW }),
            );
        }

        // Top subtle specular highlight
        painter.line_segment(
            [
                Pos2::new(face_rect.left() + 4.0, face_rect.top() + 0.8),
                Pos2::new(face_rect.right() - 4.0, face_rect.top() + 0.8),
            ],
            Stroke::new(1.0_f32, Color32::from_white_alpha(18)),
        );

        // Outer border (pressed cyan takes immediate visual precedence so live taps pop even on selected keys)
        let border = if pressed {
            Stroke::new(2.0_f32, CYAN)
        } else if selected {
            Stroke::new(1.8_f32, YELLOW)
        } else if hovered {
            Stroke::new(1.4_f32, TEXT2)
        } else if matches!(state.mode, DeckMode::Remap { fn_layer: true }) {
            Stroke::new(1.0_f32, PURPLE.gamma_multiply(0.55))
        } else {
            Stroke::new(1.0_f32, SURFACE_BORDER)
        };
        painter.rect(*rect, 6.5, Color32::TRANSPARENT, border, StrokeKind::Inside);
        if state.scan_focus.is_some_and(|s| s.contains(idx)) {
            painter.rect(
                face_rect.expand(0.5),
                5.5,
                Color32::TRANSPARENT,
                Stroke::new(1.2_f32, PURPLE.gamma_multiply(0.85)),
                StrokeKind::Inside,
            );
        }

        let clipped = painter.with_clip_rect(face_rect.shrink(2.0));
        match state.mode {
            DeckMode::Performance | DeckMode::ProfilePreview => {
                // Top-left key label, top-right KO role badge (if any), bottom-right monospace mm value
                let label_font = FontId::proportional((unit * 0.21).clamp(9.0, 12.0));
                clipped.text(
                    Pos2::new(face_rect.left() + 4.5, face_rect.top() + 3.2),
                    Align2::LEFT_TOP,
                    &key.label,
                    label_font,
                    if selected { YELLOW } else { TEXT1 },
                );
                if state.show_ko_badges && unit >= 34.0 {
                    if let Some((badge, badge_col)) = ko_role_badge(*idx) {
                        let badge_pos = Pos2::new(face_rect.right() - 3.5, face_rect.top() + 3.0);
                        let badge_w = (badge.len() as f32 * 4.8 + 4.5).max(13.0);
                        let badge_rect = Rect::from_min_max(
                            Pos2::new(badge_pos.x - badge_w, badge_pos.y - 0.5),
                            Pos2::new(badge_pos.x + 1.5, badge_pos.y + 9.5),
                        );
                        painter.rect_filled(badge_rect, 3.0, badge_col.gamma_multiply(0.18));
                        clipped.text(
                            badge_pos,
                            Align2::RIGHT_TOP,
                            badge,
                            FontId::monospace((unit * 0.145).clamp(7.0, 8.5)),
                            badge_col,
                        );
                    }
                }
                if unit >= 32.0 {
                    let mm_str = if act % 10 == 0 {
                        format!("{:.1}", act as f32 / 100.0)
                    } else {
                        format!("{:.2}", act as f32 / 100.0)
                    };
                    let mm_col = if is_pending {
                        YELLOW
                    } else if rt_on {
                        CYAN
                    } else {
                        TEXT2
                    };
                    clipped.text(
                        Pos2::new(face_rect.right() - 3.5, face_rect.bottom() - 4.2),
                        Align2::RIGHT_BOTTOM,
                        mm_str,
                        FontId::monospace((unit * 0.175).clamp(8.0, 10.0)),
                        mm_col,
                    );
                }
                // Proportional Actuation Speed strip + #38BDF8 ice-blue Rapid Trigger bar
                if rt_on {
                    let rt_bar = Rect::from_min_max(
                        Pos2::new(face_rect.left() + 5.0, face_rect.bottom() - 2.4),
                        Pos2::new(face_rect.right() - 5.0, face_rect.bottom() - 0.6),
                    );
                    painter.rect_filled(rt_bar, 1.0, CYAN);
                } else {
                    let speed_frac = (1.0 - (act.clamp(10, 350) as f32 - 10.0) / 340.0).clamp(0.18, 1.0);
                    let w = (face_rect.width() - 10.0) * speed_frac;
                    let act_bar = Rect::from_min_max(
                        Pos2::new(face_rect.left() + 5.0, face_rect.bottom() - 2.2),
                        Pos2::new(face_rect.left() + 5.0 + w, face_rect.bottom() - 0.8),
                    );
                    painter.rect_filled(act_bar, 1.0, YELLOW.gamma_multiply(0.55));
                }
            }
            DeckMode::Lighting => {
                clipped.text(
                    face_rect.center(),
                    Align2::CENTER_CENTER,
                    &key.label,
                    FontId::proportional((unit * 0.21).clamp(9.0, 12.5)),
                    TEXT1,
                );
            }
            DeckMode::Live => {
                clipped.text(
                    Pos2::new(face_rect.left() + 4.5, face_rect.top() + 3.2),
                    Align2::LEFT_TOP,
                    &key.label,
                    FontId::proportional((unit * 0.20).clamp(8.5, 11.5)),
                    if selected { YELLOW } else { TEXT1 },
                );
                let show_live_mm = live_raw > 0 || os_held;
                let bottom_txt = if show_live_mm {
                    format!("{live_mm:.2}")
                } else if act % 10 == 0 {
                    format!("{:.1}", act as f32 / 100.0)
                } else {
                    format!("{:.2}", act as f32 / 100.0)
                };
                let bottom_col = if pressed || show_live_mm {
                    CYAN
                } else if rt_on {
                    CYAN.gamma_multiply(0.85)
                } else {
                    TEXT2
                };
                clipped.text(
                    Pos2::new(face_rect.right() - 3.5, face_rect.bottom() - 4.2),
                    Align2::RIGHT_BOTTOM,
                    bottom_txt,
                    FontId::monospace((unit * 0.165).clamp(7.5, 9.5)),
                    bottom_col,
                );
                if rt_on {
                    let rt_bar = Rect::from_min_max(
                        Pos2::new(face_rect.left() + 5.0, face_rect.bottom() - 2.4),
                        Pos2::new(face_rect.right() - 5.0, face_rect.bottom() - 0.6),
                    );
                    painter.rect_filled(rt_bar, 1.0, CYAN);
                } else {
                    let speed_frac = (1.0 - (act.clamp(10, 350) as f32 - 10.0) / 340.0).clamp(0.18, 1.0);
                    let w = (face_rect.width() - 10.0) * speed_frac;
                    let act_bar = Rect::from_min_max(
                        Pos2::new(face_rect.left() + 5.0, face_rect.bottom() - 2.2),
                        Pos2::new(face_rect.left() + 5.0 + w, face_rect.bottom() - 0.8),
                    );
                    painter.rect_filled(act_bar, 1.0, YELLOW.gamma_multiply(0.45));
                }
            }
            DeckMode::Remap { fn_layer } => {
                let row = if fn_layer {
                    state.fn_actions.get(*idx as usize).copied().unwrap_or([0; 4])
                } else {
                    state.keymap_actions.get(*idx as usize).copied().unwrap_or([0; 4])
                };
                let target = short_action_label(RemapAction::from_four(row));
                clipped.text(
                    Pos2::new(face_rect.left() + 4.5, face_rect.top() + 3.5),
                    Align2::LEFT_TOP,
                    &key.label,
                    FontId::proportional((unit * 0.19).clamp(8.5, 11.5)),
                    TEXT2,
                );
                if !target.is_empty() {
                    let is_fn_mod = *idx == state.keymap.fn_index();
                    let t_col = if is_fn_mod || fn_layer {
                        PURPLE
                    } else {
                        CYAN
                    };
                    clipped.text(
                        Pos2::new(face_rect.right() - 4.5, face_rect.bottom() - 3.5),
                        Align2::RIGHT_BOTTOM,
                        if is_fn_mod { "FN".into() } else { target },
                        FontId::monospace((unit * 0.15).clamp(7.5, 9.5)),
                        t_col,
                    );
                }
            }
        }

        // Red #EF4444 wobble/health warning dot
        if risky {
            painter.circle_filled(Pos2::new(face_rect.right() - 5.0, face_rect.top() + 5.5), 2.7, RED);
        }
    }

    if let Some(m) = marquee {
        painter.rect_filled(m, 4.0, YELLOW.gamma_multiply(0.14));
        painter.rect_stroke(m, 4.0, Stroke::new(1.2_f32, YELLOW), StrokeKind::Inside);
    }

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if let Some(idx) = output.hovered {
            let label = state.keymap.label_for(Some(idx));
            ui.label(egui::RichText::new(format!("{label} · #{idx}")).strong().color(TEXT1));
            if let Some(mm) = output.hovered_mm {
                ui.label(egui::RichText::new(format!("{mm:.2} mm")).monospace().color(CYAN));
            }
            if let Some(&a) = state.perf.actuation.get(idx as usize) {
                ui.label(egui::RichText::new(format!("Act {:.2} mm", a as f32 / 100.0)).small().color(YELLOW));
            }
            if let Some(&r) = state.perf.release.get(idx as usize) {
                ui.label(egui::RichText::new(format!("Rel {:.2} mm", r as f32 / 100.0)).small().color(TEXT2));
            }
            if state
                .perf
                .mode
                .get(idx as usize)
                .map(|m| *m & 0x80 != 0)
                .unwrap_or(false)
            {
                ui.colored_label(CYAN, "RT Aktif");
            }
        } else {
            let mut active_keys: Vec<u8> = state
                .keymap
                .indices()
                .into_iter()
                .filter(|&idx| {
                    let lr = state.live.get(idx as usize).copied().unwrap_or(0);
                    state.os_pressed.contains(&idx) || (state.live_active && lr >= 25)
                })
                .collect();
            active_keys.sort_by_key(|&idx| std::cmp::Reverse(state.live.get(idx as usize).copied().unwrap_or(0)));
            if !active_keys.is_empty() {
                let names: Vec<String> = active_keys
                    .iter()
                    .take(5)
                    .map(|&idx| {
                        let lr = state.live.get(idx as usize).copied().unwrap_or(0);
                        if lr > 0 {
                            format!("{} (#{idx} · {:.2} mm)", state.keymap.label_for(Some(idx)), lr as f32 / 100.0)
                        } else {
                            format!("{} (#{idx})", state.keymap.label_for(Some(idx)))
                        }
                    })
                    .collect();
                ui.label(
                    egui::RichText::new(format!("⌨ Basılı: {}", names.join("  +  ")))
                        .small()
                        .strong()
                        .color(CYAN),
                );
            } else {
                ui.label(
                    egui::RichText::new("Tıkla · Ctrl+Tık çoklu · Shift+Tık aralık · Sürükle (Marquee)")
                        .small()
                        .color(TEXT3),
                );
            }
        }
    });
    output
}

fn ko_role_badge(idx: u8) -> Option<(&'static str, Color32)> {
    match idx {
        7 => Some(("R", PURPLE)),
        13 => Some(("SKL", PURPLE)),
        19 => Some(("3x", YELLOW)),
        25 => Some(("5x", YELLOW)),
        31 => Some(("LF", CYAN)),
        37 => Some(("LUP", CYAN)),
        43 => Some(("MNR", YELLOW)),
        49 => Some(("HP", YELLOW)),
        55 => Some(("MP", PURPLE)),
        _ => None,
    }
}

fn short_action_label(action: RemapAction) -> String {
    match action {
        RemapAction::Key(h) => match h {
            58..=69 => format!("F{}", h - 57),
            79 => "→".into(),
            80 => "←".into(),
            81 => "↓".into(),
            82 => "↑".into(),
            76 => "DEL".into(),
            70 => "PRTSC".into(),
            73 => "INS".into(),
            74 => "HOME".into(),
            77 => "END".into(),
            75 => "PGUP".into(),
            78 => "PGDN".into(),
            41 => "ESC".into(),
            4..=29 => ((b'A' + (h - 4)) as char).to_string(),
            30..=38 => ((b'1' + (h - 30)) as char).to_string(),
            39 => "0".into(),
            _ => format!("H{h}"),
        },
        RemapAction::Media(m) => match m {
            233 => "VOL+".into(),
            234 => "VOL-".into(),
            226 => "MUTE".into(),
            205 => "PLAY".into(),
            181 => "NEXT".into(),
            182 => "PREV".into(),
            _ => format!("M{m}"),
        },
        RemapAction::Macro { slot, .. } => format!("MC{}", slot + 1),
        RemapAction::Disabled => "OFF".into(),
        RemapAction::Raw(_) => "RAW".into(),
    }
}

fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let inv = 1.0 - t;
    Color32::from_rgb(
        (a.r() as f32 * inv + b.r() as f32 * t) as u8,
        (a.g() as f32 * inv + b.g() as f32 * t) as u8,
        (a.b() as f32 * inv + b.b() as f32 * t) as u8,
    )
}

fn range_select(
    keymap: &Keymap,
    selection: &mut BTreeSet<u8>,
    anchor: u8,
    target: u8,
    additive: bool,
) {
    let order: Vec<u8> = keymap.keys.iter().filter_map(|k| k.idx).collect();
    let (Some(a), Some(b)) = (
        order.iter().position(|i| *i == anchor),
        order.iter().position(|i| *i == target),
    ) else {
        selection.insert(target);
        return;
    };
    if !additive {
        selection.clear();
    }
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    for idx in &order[lo..=hi] {
        selection.insert(*idx);
    }
}

fn key_glow(idx: u8, light: &Lighting, colors: &[[u8; 3]]) -> Color32 {
    let rgb = if light.effect == 13 {
        colors
            .get(idx as usize)
            .copied()
            .unwrap_or([0xFA, 0xCC, 0x15])
    } else if light.rainbow {
        hsv_to_rgb((idx as f32 / 89.0 * 330.0) % 360.0, 0.80, 1.0)
    } else {
        light.rgb
    };
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as u32 {
        0..=59 => (c, x, 0.0),
        60..=119 => (x, c, 0.0),
        120..=179 => (0.0, c, x),
        180..=239 => (0.0, x, c),
        240..=299 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_summary_mentions_extra() {
        let keymap: Keymap =
            serde_json::from_str(include_str!("../../assets/keymap_kb900l.json")).unwrap();
        let mut sel = Selection::default();
        for idx in [4u8, 5, 6, 7] {
            sel.insert(idx);
        }
        let summary = sel.label_summary(&keymap, 2);
        assert!(summary.contains("+2"));
    }

    #[test]
    fn range_selection_is_physical_order() {
        let keymap: Keymap =
            serde_json::from_str(include_str!("../../assets/keymap_kb900l.json")).unwrap();
        let mut sel = BTreeSet::new();
        range_select(&keymap, &mut sel, 4, 7, false);
        assert!(sel.contains(&4));
        assert!(sel.len() >= 2);
    }

    #[test]
    fn hsv_red_is_red() {
        assert_eq!(hsv_to_rgb(0.0, 1.0, 1.0), [255, 0, 0]);
    }
}
