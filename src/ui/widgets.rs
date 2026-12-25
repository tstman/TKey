//! Wootility v5 custom-painted widgets: thick modern track sliders with steppers,
//! toggle switch, segmented pill selectors, and animated vertical switch diagram.

use egui::{Align2, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::ui::theme::{self, CYAN, GREEN, PURPLE, RED, SURFACE, SURFACE_BORDER, SURFACE_HOVER, TEXT1, TEXT2, TEXT3, WELL, YELLOW};

/// Thick Wootility v5 range slider with crisp track, `−` / `+` fine-steppers,
/// and numeric monospace badge in millimeters.
pub fn woot_slider(
    ui: &mut egui::Ui,
    label: &str,
    centi_mm: &mut u16,
    min: u16,
    max: u16,
    step: u16,
    accent: Color32,
) -> bool {
    woot_slider_fmt(ui, label, centi_mm, min, max, step, accent, |v| {
        format!("{:.2} mm", v as f32 / 100.0)
    })
}

/// Smooth `0% – 100%` Wootility percentage slider (`1%` fine steppers + continuous drag).
pub fn woot_pct_slider(ui: &mut egui::Ui, label: &str, pct: &mut u8, accent: Color32) -> bool {
    let mut val = (*pct as u16).min(100);
    let changed = woot_slider_fmt(ui, label, &mut val, 0, 100, 1, accent, |v| {
        format!("{v}%")
    });
    if changed {
        *pct = val.min(100) as u8;
    }
    changed
}

pub fn woot_slider_fmt(
    ui: &mut egui::Ui,
    label: &str,
    val: &mut u16,
    min: u16,
    max: u16,
    step: u16,
    accent: Color32,
    fmt: impl Fn(u16) -> String,
) -> bool {
    let mut changed = false;
    let enabled = ui.is_enabled();

    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(label)
                    .size(12.5)
                    .strong()
                    .color(if enabled { TEXT1 } else { TEXT3 }),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if stepper_btn(ui, "+", enabled) && *val < max {
                    *val = (*val + step).min(max);
                    changed = true;
                }
                if stepper_btn(ui, "−", enabled) && *val > min {
                    *val = val.saturating_sub(step).max(min);
                    changed = true;
                }
                Frame::new()
                    .fill(WELL)
                    .stroke(Stroke::new(1.0_f32, SURFACE_BORDER))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(fmt(*val))
                                .monospace()
                                .size(12.0)
                                .strong()
                                .color(if enabled { accent } else { TEXT3 }),
                        );
                    });
            });
        });

        ui.add_space(3.0);
        let track_w = ui.available_width().max(120.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(track_w, 22.0), Sense::click_and_drag());
        let pad_x = 9.0_f32;
        let usable_w = (rect.width() - pad_x * 2.0).max(1.0);
        let left_x = rect.left() + pad_x;
        let cy = rect.center().y;

        if enabled && (resp.dragged() || resp.clicked()) {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = ((pos.x - left_x) / usable_w).clamp(0.0, 1.0);
                let raw = min as f32 + t * (max - min) as f32;
                let snapped = ((raw / step as f32).round() as u16 * step).clamp(min, max);
                if snapped != *val {
                    *val = snapped;
                    changed = true;
                }
            }
        }
        if resp.hovered() && enabled {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        let painter = ui.painter();
        let track_rect = Rect::from_min_max(
            Pos2::new(left_x, cy - 4.0),
            Pos2::new(left_x + usable_w, cy + 4.0),
        );
        painter.rect_filled(track_rect, 4.0, WELL);
        painter.rect_stroke(track_rect, 4.0, Stroke::new(1.0_f32, SURFACE_BORDER), egui::StrokeKind::Inside);

        // Recessed scale ticks (Wootility / iCUE precision ruler)
        for tick_i in 1..5 {
            let tx = left_x + usable_w * (tick_i as f32 / 5.0);
            painter.line_segment(
                [Pos2::new(tx, cy + 5.5), Pos2::new(tx, cy + 8.5)],
                Stroke::new(1.0_f32, SURFACE_BORDER),
            );
        }

        let frac = ((*val).clamp(min, max) - min) as f32 / (max - min).max(1) as f32;
        let thumb_x = left_x + usable_w * frac;
        let fill_color = if enabled { accent } else { TEXT3 };
        let fill_rect = Rect::from_min_max(
            Pos2::new(left_x, cy - 4.0),
            Pos2::new(thumb_x.max(left_x + 5.0), cy + 4.0),
        );
        painter.rect_filled(fill_rect, 4.0, fill_color);
        if enabled && thumb_x > left_x + 10.0 {
            painter.line_segment(
                [Pos2::new(left_x + 2.0, cy - 2.2), Pos2::new(thumb_x - 3.0, cy - 2.2)],
                Stroke::new(1.0_f32, Color32::from_white_alpha(65)),
            );
        }

        let thumb_pos = Pos2::new(thumb_x, cy);
        if enabled && (resp.hovered() || resp.dragged()) {
            painter.circle_filled(thumb_pos, 13.0, fill_color.gamma_multiply(0.24));
        }
        painter.circle_filled(thumb_pos, 7.5, if enabled { TEXT1 } else { TEXT3 });
        painter.circle_stroke(thumb_pos, 7.5, Stroke::new(2.2_f32, fill_color));
    });
    changed
}

fn stepper_btn(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).size(13.0).strong().color(TEXT2))
            .fill(SURFACE_HOVER)
            .stroke(Stroke::new(1.0_f32, SURFACE_BORDER))
            .corner_radius(CornerRadius::same(6))
            .min_size(Vec2::new(24.0, 22.0)),
    )
    .clicked()
}

/// Large modern Wootility-style toggle switch.
pub fn toggle_switch(ui: &mut egui::Ui, on: &mut bool, active_color: Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(46.0, 24.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let mut changed = false;
    if resp.clicked() {
        *on = !*on;
        changed = true;
    }
    let p = ui.painter();
    let track_bg = if *on {
        active_color.gamma_multiply(0.28)
    } else {
        WELL
    };
    let track_border = if *on { active_color } else { SURFACE_BORDER };
    p.rect_filled(rect, 12.0, track_bg);
    p.rect_stroke(rect, 12.0, Stroke::new(1.2_f32, track_border), egui::StrokeKind::Inside);

    let knob_x = if *on {
        rect.right() - 12.0
    } else {
        rect.left() + 12.0
    };
    let knob_color = if *on { active_color } else { TEXT2 };
    p.circle_filled(Pos2::new(knob_x, rect.center().y), 8.5, knob_color);
    changed
}

/// Wootility pill segmented selector.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    current: &mut T,
    options: &[(T, &str)],
    active_color: Color32,
) -> bool {
    let mut changed = false;
    Frame::new()
        .fill(WELL)
        .stroke(Stroke::new(1.0_f32, SURFACE_BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for &(val, label) in options {
                    let active = *current == val;
                    let fill = if active {
                        active_color.gamma_multiply(0.18)
                    } else {
                        Color32::TRANSPARENT
                    };
                    let stroke = if active {
                        Stroke::new(1.0_f32, active_color)
                    } else {
                        Stroke::NONE
                    };
                    let fg = if active { active_color } else { TEXT2 };
                    if ui
                        .add(
                            egui::Button::new(RichText::new(label).size(11.5).strong().color(fg))
                                .fill(fill)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(0.0, 24.0)),
                        )
                        .clicked()
                        && *current != val
                    {
                        *current = val;
                        changed = true;
                    }
                }
            });
        });
    changed
}

/// Interactive vertical magnetic switch cross-section visualizer (stem + magnet + spring + Hall sensor).
pub fn switch_animation(
    ui: &mut egui::Ui,
    actuation: u16,
    release: u16,
    rt_on: bool,
    rt_press: u16,
    rt_lift: u16,
    deadzone: u16,
    live_mm: Option<u16>,
) {
    switch_animation_ex(
        ui,
        actuation,
        release,
        rt_on,
        rt_press,
        rt_lift,
        deadzone,
        live_mm,
        114.0,
        None,
    );
}

pub fn switch_animation_ex(
    ui: &mut egui::Ui,
    actuation: u16,
    release: u16,
    rt_on: bool,
    rt_press: u16,
    rt_lift: u16,
    deadzone: u16,
    live_mm: Option<u16>,
    height: f32,
    active_key_badge: Option<&str>,
) {
    let width = ui.available_width().max(220.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let p = ui.painter();

    p.rect_filled(rect, 8.0, WELL);
    p.rect_stroke(rect, 8.0, Stroke::new(1.0_f32, theme::RAIL_BORDER), egui::StrokeKind::Inside);

    let pad_l = rect.left() + 10.0;
    let pad_t = rect.top() + 12.0;
    let travel_h = (rect.height() - 28.0).max(60.0);
    let housing_x = pad_l + 24.0;
    let housing_w = 54.0_f32;
    let shaft_x = housing_x + 12.0;
    let shaft_w = 30.0_f32;

    let y_for = |centi: u16| -> f32 {
        let frac = (centi as f32 / 350.0).clamp(0.0, 1.0);
        pad_t + frac * travel_h
    };

    for tick in [0u16, 100, 200, 350] {
        let ty = y_for(tick);
        p.line_segment(
            [Pos2::new(pad_l + 18.0, ty), Pos2::new(housing_x - 3.0, ty)],
            Stroke::new(1.0_f32, SURFACE_BORDER),
        );
        p.text(
            Pos2::new(pad_l, ty),
            Align2::LEFT_CENTER,
            format!("{:.1}", tick as f32 / 100.0),
            FontId::monospace(8.5),
            TEXT3,
        );
    }

    // Outer switch housing cutaway
    let housing = Rect::from_min_max(
        Pos2::new(housing_x, pad_t - 2.0),
        Pos2::new(housing_x + housing_w, pad_t + travel_h + 6.0),
    );
    p.rect_filled(housing, 6.0, SURFACE);
    p.rect_stroke(housing, 6.0, Stroke::new(1.0_f32, SURFACE_BORDER), egui::StrokeKind::Inside);

    // Inner travel channel
    let rail = Rect::from_min_max(
        Pos2::new(shaft_x, pad_t),
        Pos2::new(shaft_x + shaft_w, pad_t + travel_h),
    );
    p.rect_filled(rail, 4.0, theme::PLATE);

    if deadzone > 0 {
        let dz_start = 350u16.saturating_sub(deadzone);
        let dz_rect = Rect::from_min_max(
            Pos2::new(shaft_x + 1.0, y_for(dz_start)),
            Pos2::new(shaft_x + shaft_w - 1.0, pad_t + travel_h - 1.0),
        );
        p.rect_filled(dz_rect, 2.0, RED.gamma_multiply(0.24));
    }

    // Live or hover-animated depth
    let depth = if let Some(live) = live_mm {
        live
    } else if resp.hovered() {
        ui.ctx().request_repaint();
        let t = ui.input(|i| i.time) as f32;
        let wave = (t * 2.6).sin() * 0.5 + 0.5;
        (wave * 350.0) as u16
    } else {
        0
    };
    let py = y_for(depth);
    let pressed = depth >= actuation;

    // Return spring coils below magnet to Hall sensor PCB
    let spring_top = (py + 12.0).min(pad_t + travel_h - 4.0);
    let spring_bot = pad_t + travel_h + 1.0;
    if spring_bot > spring_top + 2.0 {
        let mid_x = shaft_x + shaft_w * 0.5;
        let mut prev = Pos2::new(mid_x - 6.0, spring_top);
        for seg in 1..=5 {
            let sy = spring_top + (spring_bot - spring_top) * (seg as f32 / 5.0);
            let sx = if seg % 2 == 0 { mid_x - 6.0 } else { mid_x + 6.0 };
            let next = Pos2::new(sx, sy);
            p.line_segment([prev, next], Stroke::new(1.2_f32, TEXT3));
            prev = next;
        }
    }

    // POM Stem + Embedded Magnet
    let stem = Rect::from_min_max(
        Pos2::new(shaft_x + 4.0, (py - 8.0).max(pad_t - 4.0)),
        Pos2::new(shaft_x + shaft_w - 4.0, (py + 4.0).min(pad_t + travel_h)),
    );
    p.rect_filled(stem, 2.5, if pressed { CYAN } else { YELLOW });
    let magnet = Rect::from_min_max(
        Pos2::new(shaft_x + 7.0, (py + 3.0).min(pad_t + travel_h - 6.0)),
        Pos2::new(shaft_x + shaft_w - 7.0, (py + 11.0).min(pad_t + travel_h)),
    );
    p.rect_filled(magnet, 1.5, PURPLE);

    // Bottom Hall IC Sensor + magnetic flux rays from magnet
    let sensor = Rect::from_min_max(
        Pos2::new(shaft_x + 5.0, pad_t + travel_h + 1.0),
        Pos2::new(shaft_x + shaft_w - 5.0, pad_t + travel_h + 6.0),
    );
    let flux_alpha = (0.15 + (depth as f32 / 350.0) * 0.55).clamp(0.15, 0.75);
    let mid_x = shaft_x + shaft_w * 0.5;
    p.line_segment(
        [Pos2::new(mid_x - 6.0, (py + 11.0).min(pad_t + travel_h)), Pos2::new(mid_x - 4.0, pad_t + travel_h)],
        Stroke::new(1.0_f32, PURPLE.gamma_multiply(flux_alpha)),
    );
    p.line_segment(
        [Pos2::new(mid_x + 6.0, (py + 11.0).min(pad_t + travel_h)), Pos2::new(mid_x + 4.0, pad_t + travel_h)],
        Stroke::new(1.0_f32, PURPLE.gamma_multiply(flux_alpha)),
    );
    if pressed {
        p.rect_filled(sensor.expand(3.0), 4.0, CYAN.gamma_multiply(0.22));
    }
    p.rect_filled(sensor, 1.5, if pressed { CYAN } else { SURFACE_BORDER });

    // Actuation threshold line + spark on crossing
    let ay = y_for(actuation);
    p.line_segment(
        [Pos2::new(housing_x - 3.0, ay), Pos2::new(housing_x + housing_w + 5.0, ay)],
        Stroke::new(1.8_f32, YELLOW),
    );
    if pressed {
        p.circle_filled(Pos2::new(shaft_x + shaft_w * 0.5, ay), 4.0, YELLOW.gamma_multiply(0.85));
        p.circle_stroke(Pos2::new(shaft_x + shaft_w * 0.5, ay), 7.5, Stroke::new(1.2_f32, CYAN));
    }

    if rt_on {
        let mid = depth.max(actuation).min(310);
        let rt_reset_y = y_for(mid.saturating_sub(rt_lift));
        p.line_segment(
            [Pos2::new(housing_x - 2.0, rt_reset_y), Pos2::new(housing_x + housing_w + 4.0, rt_reset_y)],
            Stroke::new(1.4_f32, CYAN),
        );
    } else {
        let ry = y_for(release);
        p.line_segment(
            [Pos2::new(housing_x - 2.0, ry), Pos2::new(housing_x + housing_w + 4.0, ry)],
            Stroke::new(1.4_f32, GREEN),
        );
    }

    let info_x = housing_x + housing_w + 14.0;
    let tall = height >= 145.0;
    let title_str = if pressed {
        "HALL SWITCH · TETİKLENDİ!"
    } else {
        "MANYETİK SWITCH KESİTİ"
    };
    p.text(
        Pos2::new(info_x, pad_t),
        Align2::LEFT_TOP,
        title_str,
        FontId::proportional(9.5),
        if pressed { CYAN } else { TEXT3 },
    );
    let mut row_y = pad_t + 16.0;
    if let Some(key_lbl) = active_key_badge {
        if tall {
            let pill_rect = Rect::from_min_max(
                Pos2::new(info_x, row_y),
                Pos2::new((rect.right() - 10.0).max(info_x + 80.0), row_y + 24.0),
            );
            p.rect_filled(
                pill_rect,
                6.0,
                if pressed {
                    CYAN.gamma_multiply(0.18)
                } else {
                    SURFACE
                },
            );
            p.rect_stroke(
                pill_rect,
                6.0,
                Stroke::new(1.0_f32, if pressed { CYAN } else { SURFACE_BORDER }),
                egui::StrokeKind::Inside,
            );
            p.text(
                Pos2::new(pill_rect.left() + 8.0, pill_rect.center().y),
                Align2::LEFT_CENTER,
                key_lbl,
                FontId::monospace(12.0),
                if pressed { CYAN } else { TEXT1 },
            );
            p.text(
                Pos2::new(pill_rect.right() - 8.0, pill_rect.center().y),
                Align2::RIGHT_CENTER,
                format!("{:.2} mm", depth as f32 / 100.0),
                FontId::monospace(11.5),
                if pressed { YELLOW } else { TEXT2 },
            );
            row_y += 32.0;
        }
    }

    p.text(
        Pos2::new(info_x, row_y),
        Align2::LEFT_TOP,
        format!("Actuation  {:.2} mm", actuation as f32 / 100.0),
        FontId::monospace(11.0),
        YELLOW,
    );
    if rt_on {
        p.text(
            Pos2::new(info_x, row_y + 18.0),
            Align2::LEFT_TOP,
            format!("RT Press   {:.2} mm", rt_press as f32 / 100.0),
            FontId::monospace(10.5),
            CYAN,
        );
        p.text(
            Pos2::new(info_x, row_y + 35.0),
            Align2::LEFT_TOP,
            format!("RT Reset   {:.2} mm", rt_lift as f32 / 100.0),
            FontId::monospace(10.5),
            CYAN,
        );
    } else {
        p.text(
            Pos2::new(info_x, row_y + 18.0),
            Align2::LEFT_TOP,
            format!("Release    {:.2} mm", release as f32 / 100.0),
            FontId::monospace(10.5),
            GREEN,
        );
        p.text(
            Pos2::new(info_x, row_y + 35.0),
            Align2::LEFT_TOP,
            "Rapid Trigger Off",
            FontId::monospace(10.5),
            TEXT3,
        );
    }
    p.text(
        Pos2::new(info_x, row_y + 52.0),
        Align2::LEFT_TOP,
        format!(
            "Seyahat    {:.2} / DZ {:.2} mm",
            depth as f32 / 100.0,
            deadzone as f32 / 100.0
        ),
        FontId::monospace(10.0),
        TEXT2,
    );
    if tall {
        let bar_y = (rect.bottom() - 16.0).max(row_y + 74.0);
        let bar_rect = Rect::from_min_max(
            Pos2::new(info_x, bar_y),
            Pos2::new((rect.right() - 10.0).max(info_x + 60.0), bar_y + 6.0),
        );
        p.rect_filled(bar_rect, 3.0, theme::PLATE);
        let fill_w = (bar_rect.width() * (depth as f32 / 350.0).clamp(0.0, 1.0)).max(0.0);
        if fill_w > 1.0 {
            p.rect_filled(
                Rect::from_min_max(bar_rect.min, Pos2::new(bar_rect.left() + fill_w, bar_rect.max.y)),
                3.0,
                if pressed { CYAN } else { YELLOW },
            );
        }
    }
}

/// NuPhyIO / Wootility v5 style actuation & Rapid Trigger hysteresis curve diagram.
pub fn response_curve_graph(
    ui: &mut egui::Ui,
    actuation: u16,
    release: u16,
    rt_on: bool,
    rt_press: u16,
    rt_lift: u16,
    deadzone: u16,
    live_mm: Option<u16>,
) {
    let w = ui.available_width().max(200.0);
    let h = 68.0_f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter();

    p.rect_filled(rect, 8.0, WELL);
    p.rect_stroke(rect, 8.0, Stroke::new(1.0_f32, theme::RAIL_BORDER), egui::StrokeKind::Inside);

    let pad_l = rect.left() + 10.0;
    let pad_r = rect.right() - 10.0;
    let pad_t = rect.top() + 14.0;
    let pad_b = rect.bottom() - 16.0;
    let span_w = (pad_r - pad_l).max(40.0);
    let x_for = |centi: u16| -> f32 { pad_l + (centi.min(350) as f32 / 350.0) * span_w };

    // Subtle mm grid
    for tick in [0u16, 100, 200, 300, 350] {
        let tx = x_for(tick);
        p.line_segment(
            [Pos2::new(tx, pad_t), Pos2::new(tx, pad_b)],
            Stroke::new(1.0_f32, SURFACE_BORDER.gamma_multiply(0.55)),
        );
        p.text(
            Pos2::new(tx, rect.bottom() - 4.0),
            Align2::CENTER_BOTTOM,
            format!("{:.1}", tick as f32 / 100.0),
            FontId::monospace(8.0),
            TEXT3,
        );
    }

    // Active zone shading
    let ax = x_for(actuation);
    let end_x = x_for(350u16.saturating_sub(deadzone));
    if end_x > ax {
        p.rect_filled(
            Rect::from_min_max(Pos2::new(ax, pad_t), Pos2::new(end_x, pad_b)),
            2.0,
            if rt_on { CYAN.gamma_multiply(0.14) } else { YELLOW.gamma_multiply(0.14) },
        );
    }
    if deadzone > 0 {
        p.rect_filled(
            Rect::from_min_max(Pos2::new(end_x, pad_t), Pos2::new(pad_r, pad_b)),
            2.0,
            RED.gamma_multiply(0.22),
        );
    }

    // Press curve (0 -> actuation: LOW, actuation -> 3.5: HIGH)
    let lo_y = pad_b - 3.0;
    let hi_y = pad_t + 3.0;
    p.add(egui::Shape::line(
        vec![
            Pos2::new(pad_l, lo_y),
            Pos2::new(ax, lo_y),
            Pos2::new(ax, hi_y),
            Pos2::new(pad_r, hi_y),
        ],
        Stroke::new(2.0_f32, YELLOW),
    ));

    if rt_on {
        let rt_reset_x = x_for(actuation.saturating_sub(rt_lift.min(actuation)));
        p.line_segment(
            [Pos2::new(rt_reset_x, hi_y + 4.0), Pos2::new(ax, hi_y + 4.0)],
            Stroke::new(2.0_f32, CYAN),
        );
        p.text(
            Pos2::new(pad_l, rect.top() + 3.0),
            Align2::LEFT_TOP,
            format!("RT Dinamik · ↓{:.2} / ↑{:.2} mm", rt_press as f32 / 100.0, rt_lift as f32 / 100.0),
            FontId::monospace(8.5),
            CYAN,
        );
    } else {
        let rx = x_for(release.min(actuation));
        p.add(egui::Shape::line(
            vec![Pos2::new(ax, hi_y + 3.0), Pos2::new(rx, hi_y + 3.0), Pos2::new(rx, lo_y)],
            Stroke::new(1.5_f32, GREEN),
        ));
        p.text(
            Pos2::new(pad_l, rect.top() + 3.0),
            Align2::LEFT_TOP,
            format!("Sabit Histerezis · Rel {:.2} mm", release as f32 / 100.0),
            FontId::monospace(8.5),
            GREEN,
        );
    }

    if let Some(live) = live_mm {
        let lx = x_for(live);
        p.line_segment(
            [Pos2::new(lx, pad_t), Pos2::new(lx, pad_b)],
            Stroke::new(1.6_f32, TEXT1),
        );
        p.circle_filled(Pos2::new(lx, if live >= actuation { hi_y } else { lo_y }), 3.2, CYAN);
    }
}

pub fn stat_tile(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    let resp = Frame::new()
        .fill(WELL)
        .stroke(Stroke::new(1.0_f32, SURFACE_BORDER))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin {
            left: 14,
            right: 12,
            top: 8,
            bottom: 8,
        })
        .show(ui, |ui| {
            ui.label(RichText::new(label.to_ascii_uppercase()).size(9.5).strong().color(TEXT3));
            ui.label(RichText::new(value).size(13.5).strong().color(accent));
        });
    let r = resp.response.rect;
    ui.painter().rect_filled(
        Rect::from_min_max(
            Pos2::new(r.left() + 4.0, r.top() + 7.0),
            Pos2::new(r.left() + 7.0, r.bottom() - 7.0),
        ),
        1.5,
        accent,
    );
}
