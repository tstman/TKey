//! Sharp 1.5px stroke Lucide/Tabler-style vector icons drawn via `egui::Painter`.

use std::f32::consts::PI;

use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconKind {
    Logo,
    Perf,
    Rgb,
    Remap,
    Profiles,
    Live,
    Settings,
}

pub fn draw(painter: &Painter, center: Pos2, size: f32, kind: IconKind, color: Color32) {
    let s = size * 0.5;
    let stroke = Stroke::new(1.5_f32, color);

    match kind {
        IconKind::Logo => {
            // Minimal geometric Wootility/KB900L chevron-K emblem
            let r = Rect::from_center_size(center, Vec2::splat(size));
            painter.rect_stroke(r, 6.0, Stroke::new(1.6_f32, color), egui::StrokeKind::Inside);
            let pts = [
                Pos2::new(center.x - s * 0.45, center.y - s * 0.45),
                Pos2::new(center.x - s * 0.45, center.y + s * 0.45),
            ];
            painter.line_segment(pts, Stroke::new(1.8_f32, color));
            painter.line_segment(
                [
                    Pos2::new(center.x + s * 0.35, center.y - s * 0.45),
                    Pos2::new(center.x - s * 0.30, center.y),
                ],
                Stroke::new(1.8_f32, color),
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - s * 0.30, center.y),
                    Pos2::new(center.x + s * 0.35, center.y + s * 0.45),
                ],
                Stroke::new(1.8_f32, color),
            );
        }
        IconKind::Perf => {
            // Speedometer / sensor gauge arc + needle
            let r = s * 0.85;
            let mut pts = Vec::with_capacity(18);
            for i in 0..=16 {
                let a = PI * 0.8 + (i as f32 / 16.0) * (PI * 1.4);
                pts.push(Pos2::new(center.x + a.cos() * r, center.y + 1.0 + a.sin() * r));
            }
            painter.add(egui::Shape::line(pts, stroke));
            painter.line_segment(
                [
                    Pos2::new(center.x, center.y + 1.0),
                    Pos2::new(center.x + s * 0.48, center.y - s * 0.38),
                ],
                stroke,
            );
            painter.circle_filled(Pos2::new(center.x, center.y + 1.0), 1.8, color);
        }
        IconKind::Rgb => {
            // Sun / RGB light emitter
            let inner = s * 0.38;
            painter.circle_stroke(center, inner, stroke);
            for i in 0..8 {
                let a = (i as f32) * (PI / 4.0);
                let p1 = Pos2::new(center.x + a.cos() * (s * 0.58), center.y + a.sin() * (s * 0.58));
                let p2 = Pos2::new(center.x + a.cos() * (s * 0.88), center.y + a.sin() * (s * 0.88));
                painter.line_segment([p1, p2], stroke);
            }
        }
        IconKind::Remap => {
            // Compact keyboard / layer glyph
            let rect = Rect::from_center_size(center, Vec2::new(size * 0.96, size * 0.68));
            painter.rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
            for col in [-0.52_f32, -0.17, 0.17, 0.52] {
                let x = center.x + s * col;
                painter.circle_filled(Pos2::new(x, center.y - s * 0.16), 1.1, color);
            }
            painter.line_segment(
                [
                    Pos2::new(center.x - s * 0.42, center.y + s * 0.24),
                    Pos2::new(center.x + s * 0.42, center.y + s * 0.24),
                ],
                stroke,
            );
        }
        IconKind::Profiles => {
            // Gamepad outline + D-pad + action dots
            let rect = Rect::from_center_size(center, Vec2::new(size * 0.96, size * 0.64));
            painter.rect_stroke(rect, 5.0, stroke, egui::StrokeKind::Inside);
            let lx = center.x - s * 0.42;
            painter.line_segment(
                [Pos2::new(lx - 2.5, center.y), Pos2::new(lx + 2.5, center.y)],
                stroke,
            );
            painter.line_segment(
                [Pos2::new(lx, center.y - 2.5), Pos2::new(lx, center.y + 2.5)],
                stroke,
            );
            painter.circle_filled(Pos2::new(center.x + s * 0.34, center.y - 1.5), 1.3, color);
            painter.circle_filled(Pos2::new(center.x + s * 0.52, center.y + 1.5), 1.3, color);
        }
        IconKind::Live => {
            // Pulse / telemetry waveform
            let pts = vec![
                Pos2::new(center.x - s * 0.88, center.y),
                Pos2::new(center.x - s * 0.45, center.y),
                Pos2::new(center.x - s * 0.22, center.y - s * 0.62),
                Pos2::new(center.x + s * 0.15, center.y + s * 0.62),
                Pos2::new(center.x + s * 0.42, center.y - s * 0.22),
                Pos2::new(center.x + s * 0.88, center.y),
            ];
            painter.add(egui::Shape::line(pts, stroke));
        }
        IconKind::Settings => {
            // Shield + inner check/core
            let pts = vec![
                Pos2::new(center.x, center.y - s * 0.84),
                Pos2::new(center.x + s * 0.70, center.y - s * 0.52),
                Pos2::new(center.x + s * 0.60, center.y + s * 0.22),
                Pos2::new(center.x, center.y + s * 0.84),
                Pos2::new(center.x - s * 0.60, center.y + s * 0.22),
                Pos2::new(center.x - s * 0.70, center.y - s * 0.52),
                Pos2::new(center.x, center.y - s * 0.84),
            ];
            painter.add(egui::Shape::line(pts, stroke));
            painter.circle_stroke(center, s * 0.25, stroke);
        }
    }
}
