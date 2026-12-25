//! Live Travel Test & Matrix Calibration tab (Wootility v5).

use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use egui::{Align2, Color32, FontId, Pos2, ProgressBar, RichText, Stroke, Vec2};

use crate::config::MATRIX_SIZE;
use crate::ui::app::{App, CalibrationState, LiveSubTab};
use crate::ui::help::{
    self, HELP_AUTO_ZERO_DRIFT, HELP_MAINTENANCE, HELP_POLLING_VERIFIER, HELP_RHYTHM_TRAINER,
};
use crate::ui::keyboard_view::{self, DeckMode, KeyboardState};
use crate::ui::theme::{self, CYAN, GREEN, PURPLE, RED, TEXT1, TEXT2, TEXT3, YELLOW};
use crate::ui::widgets;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    for &idx in &app.cached_keymap_indices {
        let i = idx as usize;
        if i < MATRIX_SIZE {
            app.peak_live[i] = app.peak_live[i].max(app.live[i]);
        }
    }

    ui.horizontal_wrapped(|ui| {
        if theme::chip(
            ui,
            "📈 Canlı Sensör & Osiloskop",
            app.live_subtab == LiveSubTab::SensorAndScope,
            YELLOW,
        )
        .clicked()
        {
            app.live_subtab = LiveSubTab::SensorAndScope;
        }
        if theme::chip(
            ui,
            "🔧 Switch Bakım & Ritim Antrenörü",
            app.live_subtab == LiveSubTab::HealthAndRhythm,
            CYAN,
        )
        .clicked()
        {
            app.live_subtab = LiveSubTab::HealthAndRhythm;
        }
        if theme::chip(
            ui,
            "⚡ USB 8000 Hz & Jitter Testi",
            app.live_subtab == LiveSubTab::PollingVerifier,
            PURPLE,
        )
        .clicked()
        {
            app.live_subtab = LiveSubTab::PollingVerifier;
        }
    });
    ui.add_space(6.0);

    if app.live_subtab == LiveSubTab::HealthAndRhythm {
        let total_w = ui.available_width();
        let gap = 12.0_f32;
        let half_w = ((total_w - gap) * 0.5).max(320.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                show_switch_maintenance_card(app, ui);
            });
            ui.add_space(gap);
            ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                show_rhythm_trainer_card(app, ui);
            });
        });
        return;
    }

    if app.live_subtab == LiveSubTab::PollingVerifier {
        show_polling_verifier_card(app, ui);
        return;
    }

    theme::hero_card_full(ui, CYAN, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Canlı Hall-Effect Sensör & Isı Haritası (30 Hz)").size(15.0).strong().color(TEXT1));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::segmented(
                    ui,
                    &mut app.live_active,
                    &[(false, "Otomatik"), (true, "Sürekli 30 Hz")],
                    CYAN,
                ) {
                    app.hid.set_live(app.live_active);
                }
                if theme::chip(ui, "🔥 Isı Haritası", app.show_heatmap, YELLOW).clicked() {
                    app.show_heatmap = !app.show_heatmap;
                }
                if theme::ghost_button(ui, "Isı / Zirve Sıfırla").clicked() {
                    app.peak_live = [0; MATRIX_SIZE];
                    app.heatmap_counts = [0; MATRIX_SIZE];
                    app.keystroke_log.clear();
                    app.osc_samples.clear();
                }
            });
        });
        ui.add_space(6.0);
        let risky = app.health.risky_indices();
        let pending = app.cached_dirty_keys.clone();
        let show_ko_badges = app.is_knight_online_active();
        let keycap_palette = app.active_keycap_palette();
        let heatmap_ref = app.show_heatmap.then_some(app.heatmap_counts.as_slice());

        let sim_idx = app
            .sim_key_idx
            .or_else(|| app.selection.sorted().first().copied())
            .unwrap_or(14);
        let sim_i = (sim_idx as usize).min(MATRIX_SIZE - 1);
        let sim_label = app.keymap.label_for(Some(sim_idx));
        let sim_held = app.prev_pressed.contains(&sim_idx);
        let sim_badge = if sim_held {
            format!("{sim_label} (#{sim_idx}) · BASILI")
        } else {
            format!("Son: {sim_label} (#{sim_idx})")
        };
        let hw_mm = app.live.get(sim_i).copied().unwrap_or(0);
        let sim_depth = if hw_mm > 0 {
            hw_mm
        } else {
            app.sim_travel_mm.round().clamp(0.0, 350.0) as u16
        };

        let deck_avail = ui.available_width();
        let show_side_sim = deck_avail >= 960.0;
        let sim_w = (deck_avail * 0.25).clamp(275.0, 330.0);
        let sim_gap = 12.0_f32;
        let kbd_w = if show_side_sim {
            (deck_avail - sim_w - sim_gap).max(560.0)
        } else {
            deck_avail
        };

        ui.horizontal_top(|ui| {
            if show_side_sim {
                ui.allocate_ui_with_layout(
                    egui::vec2(sim_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.horizontal(|ui| {
                            theme::eyebrow(ui, "CANLI SWITCH KESİTİ");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                theme::pill(
                                    ui,
                                    if sim_held { "● BASILI" } else { "Hazır" },
                                    if sim_held { CYAN } else { TEXT3 },
                                    if sim_held { theme::CYAN_SOFT } else { theme::WELL },
                                );
                            });
                        });
                        ui.add_space(4.0);
                        widgets::switch_animation_ex(
                            ui,
                            app.perf.actuation[sim_i],
                            app.perf.release[sim_i],
                            app.perf.rt_on(sim_i),
                            app.perf.rt_press[sim_i].max(10),
                            app.perf.rt_lift[sim_i].max(10),
                            app.perf.dead[sim_i],
                            Some(sim_depth),
                            184.0,
                            Some(&sim_badge),
                        );
                    },
                );
                ui.add_space(sim_gap);
            }
            ui.allocate_ui_with_layout(
                egui::vec2(kbd_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    let _ = keyboard_view::show(
                        ui,
                        KeyboardState {
                            keymap: &app.keymap,
                            perf: &app.perf,
                            live: &app.live,
                            colors: &app.colors,
                            light: &app.light,
                            keymap_actions: &app.keymap_actions,
                            fn_actions: &app.fn_actions,
                            selected: &mut app.selection,
                            drag_origin: &mut app.drag_origin,
                            risky: &risky,
                            pending: &pending,
                            os_pressed: &app.os_pressed,
                            keycap_palette,
                            heatmap: heatmap_ref,
                            preview_colors: None,
                            reactive_levels: None,
                            scan_focus: None,
                            brush_mode: false,
                            mode: DeckMode::Live,
                            live_active: app.live_active || app.focus_live_running,
                            compact: true,
                            show_ko_badges,
                        },
                    );
                },
            );
        });
    });

    ui.add_space(10.0);
    let total_w = ui.available_width();
    let gap = 12.0_f32;
    let half_w = ((total_w - gap) * 0.5).max(320.0);

    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            theme::card_full(ui, |ui| {
                theme::eyebrow(ui, "SEÇİLİ TUŞ TELEMETRİSİ & CANLI OSİLOSKOP");
                ui.label(RichText::new("Osiloskop & Son 10 Basış").size(15.5).strong().color(TEXT1));
                ui.add_space(6.0);
                draw_oscilloscope(ui, &app.osc_samples);
                ui.add_space(8.0);
                if let Some(idx) = app.selection.sorted().first().copied() {
                    let i = idx as usize;
                    let cur = app.live.get(i).copied().unwrap_or(0);
                    let peak = app.peak_live.get(i).copied().unwrap_or(0);
                    let act = app.perf.actuation.get(i).copied().unwrap_or(200);
                    ui.horizontal(|ui| {
                        widgets::stat_tile(ui, "Tuş", &format!("{} (#{idx})", app.keymap.label_for(Some(idx))), TEXT1);
                        widgets::stat_tile(ui, "Anlık", &format!("{:.2} mm", cur as f32 / 100.0), CYAN);
                        widgets::stat_tile(ui, "Zirve", &format!("{:.2} mm", peak as f32 / 100.0), YELLOW);
                        widgets::stat_tile(ui, "Tetik", &format!("{:.2} mm", act as f32 / 100.0), GREEN);
                    });
                    ui.add_space(8.0);
                    ui.add(
                        ProgressBar::new((cur as f32 / 350.0).clamp(0.0, 1.0))
                            .text(format!("{:.2} / 3.50 mm", cur as f32 / 100.0)),
                    );
                } else {
                    ui.label(RichText::new("Osiloskobu tek tuşa sabitlemek için yukarıdan bir tuş seçin.").small().color(TEXT3));
                }
                ui.add_space(6.0);
                theme::subcard_full(ui, |ui| {
                    theme::eyebrow(ui, "SON 10 TUŞ BASIŞI (MM / ARALIK MS)");
                    if app.keystroke_log.is_empty() {
                        ui.label(RichText::new("Henüz basış kaydedilmedi.").small().color(TEXT3));
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for (lbl, _idx, mm, gap_ms) in &app.keystroke_log {
                                let txt = if *gap_ms > 0 && *gap_ms < 5000 {
                                    format!("{lbl} {:.2}mm / {gap_ms}ms", *mm as f32 / 100.0)
                                } else {
                                    format!("{lbl} {:.2}mm", *mm as f32 / 100.0)
                                };
                                theme::pill(ui, &txt, CYAN, theme::CYAN_SOFT);
                            }
                        });
                    }
                });
            });
        });

        ui.add_space(gap);

        ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            theme::card_full(ui, |ui| {
                theme::eyebrow(ui, "SICAKLIK KAYMASI & MATRİS KALİBRASYONU");
                ui.label(RichText::new("Sıfır Noktası & Matris Sihirbazı").size(15.5).strong().color(TEXT1));
                ui.add_space(6.0);
                theme::subcard_full(ui, |ui| {
                    let calibrated_keys = app.settings.zero_offsets.iter().filter(|&&v| v > 0).count();
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Sıcaklık Kayması Kalibrasyonu (0.0 mm)").strong().color(TEXT1));
                            ui.label(
                                RichText::new(format!(
                                    "Aktif sıfır kaydırma: {calibrated_keys} tuş (boşta ısı salınımını dengeler)"
                                ))
                                .small()
                                .color(TEXT2),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(z) = &app.zero_cal {
                                let pct = (z.started.elapsed().as_secs_f32() / 1.5).clamp(0.0, 1.0);
                                theme::pill(ui, &format!("Kalibre ediliyor %{:.0}", pct * 100.0), YELLOW, theme::YELLOW_SOFT);
                            } else if theme::primary_yellow_button(ui, "Sıfır Noktasını Kalibre Et").clicked() {
                                app.start_zero_calibration();
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(&mut app.settings.auto_zero_drift, "Otomatik 10 sn Sıcaklık & Voltaj Kayması Telafisi (≤ 0.15 mm)")
                            .changed()
                        {
                            let _ = app.settings.save(&app.paths);
                        }
                        help::help_badge(ui, &HELP_AUTO_ZERO_DRIFT);
                    });
                    if app.auto_drift.total_compensations > 0 {
                        theme::pill(
                            ui,
                            &format!(
                                "Otomatik telafi: {}× (Son maks: {:.2} mm)",
                                app.auto_drift.total_compensations,
                                app.auto_drift.last_max_delta_centi_mm as f32 / 100.0
                            ),
                            GREEN,
                            theme::GREEN_SOFT,
                        );
                    }
                    help::inline_status(ui, app.settings.guide_mode, app.settings.auto_zero_drift, &HELP_AUTO_ZERO_DRIFT);
                });
                ui.add_space(8.0);
                ui.label(
                    RichText::new("67 KB900L tuşu (Fn=71 dahil) doğrulanmıştır. İsterseniz seçili tuşları tekrar yakalayabilirsiniz.")
                        .small()
                        .color(TEXT2),
                );
                ui.add_space(8.0);

                let mut action_save: Option<crate::config::Keymap> = None;
                let mut action_cancel = false;
                let mut action_toast: Option<(String, bool)> = None;
                if let Some(cal) = &mut app.calibration {
                    tick_calibration(cal, &app.hid, &mut app.calibration_rx);
                    theme::subcard_full(ui, |ui| {
                        if cal.cursor < cal.queue.len() {
                            let target = &cal.queue[cal.cursor];
                            ui.label(
                                RichText::new(format!("Tuşa basın: 【{target}】 ({}/{})", cal.cursor + 1, cal.queue.len()))
                                    .size(15.5)
                                    .strong()
                                    .color(YELLOW),
                            );
                        } else {
                            ui.label(RichText::new("Kalibrasyon tamamlandı!").strong().color(GREEN));
                        }
                        if !cal.last_message.is_empty() {
                            ui.label(RichText::new(&cal.last_message).small().color(TEXT2));
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if cal.cursor < cal.queue.len() && theme::ghost_button(ui, "Atla").clicked() {
                            cal.cursor += 1;
                            cal.saw_rest = false;
                            cal.waiting_release = false;
                        }
                        if cal.changed > 0 && theme::primary_yellow_button(ui, "Haritayı Kaydet").clicked() {
                            action_save = Some(cal.updated.clone());
                        }
                        if theme::ghost_button(ui, "İptal").clicked() {
                            action_cancel = true;
                        }
                    });
                } else if theme::ghost_button(ui, "Seçili Tuş(ları) Kalibre Et").clicked() {
                    let mut queue: Vec<String> = app
                        .selection
                        .sorted()
                        .into_iter()
                        .map(|i| app.keymap.label_for(Some(i)))
                        .collect();
                    if queue.is_empty() {
                        queue = app.keymap.keys.iter().map(|k| k.label.clone()).collect();
                    }
                    app.calibration = Some(CalibrationState {
                        queue,
                        cursor: 0,
                        saw_rest: false,
                        waiting_release: false,
                        last_message: "Boşta taban değeri bekleniyor (< 0.50 mm)…".into(),
                        changed: 0,
                        updated: app.keymap.clone(),
                        next_poll: Instant::now(),
                    });
                }

                if let Some(updated) = action_save {
                    match updated.save_calibrated(&app.paths) {
                        Ok(()) => {
                            app.keymap = updated;
                            app.calibration = None;
                            app.calibration_rx = None;
                            action_toast = Some(("Kalibre keymap kaydedildi".into(), false));
                        }
                        Err(e) => action_toast = Some((format!("Kayıt hatası: {e}"), true)),
                    }
                } else if action_cancel {
                    app.calibration = None;
                    app.calibration_rx = None;
                }
                if let Some((msg, err)) = action_toast {
                    app.push_toast(msg, err);
                }
            });
        });
    });
}

fn show_switch_maintenance_card(app: &mut App, ui: &mut egui::Ui) {
    theme::card_full(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                theme::eyebrow(ui, "SWİTCH BAKIM & DİP MESAFE (BOTTOM-OUT) ANALİZİ");
                ui.label(RichText::new("Mekanik Sağlık, Dip Derinlik & Stabilite Skoru").size(15.5).strong().color(TEXT1));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                help::help_badge(ui, &HELP_MAINTENANCE);
                if theme::ghost_button(ui, "Sayacı Kaydet").clicked() {
                    let _ = app.settings.save(&app.paths);
                    app.push_toast("Switch basım ve dip mesafe verileri kaydedildi", false);
                }
            });
        });
        ui.add_space(8.0);

        let mut ranked: Vec<(u8, u64, u16, u8)> = app
            .keymap
            .indices()
            .into_iter()
            .filter_map(|idx| {
                let i = idx as usize;
                let total = app.settings.switch_press_counts.get(i).copied().unwrap_or(0);
                let session = app.heatmap_counts.get(i).copied().unwrap_or(0) as u64;
                let peak = app.settings.switch_bottom_peaks.get(i).copied().unwrap_or(0);
                let stab = app.switch_stability_pct(i);
                if total > 0 || session > 0 || peak > 0 {
                    Some((idx, total.max(session), peak, stab))
                } else {
                    None
                }
            })
            .collect();
        ranked.sort_by_key(|a| std::cmp::Reverse(a.1));

        let needs_care: Vec<(u8, u16, u8)> = ranked
            .iter()
            .filter(|&&(_, count, peak, stab)| (count >= 3 && peak > 0 && peak < 330) || stab < 85)
            .map(|&(idx, _, peak, stab)| (idx, peak, stab))
            .collect();

        if needs_care.is_empty() {
            theme::pill(
                ui,
                "Tüm test edilen switch'ler sağlıklı (Bottom-out & Stabilite normal)",
                GREEN,
                theme::GREEN_SOFT,
            );
        } else {
            theme::note_frame(theme::RED_SOFT, RED).show(ui, |ui| {
                ui.label(
                    RichText::new("⚠ Bakım Önerisi: Düşük dip mesafe (< 3.30 mm) veya yüksek titreme saptandı (Keycap'i çıkarıp hava üfleyin):")
                        .small()
                        .strong()
                        .color(RED),
                );
                for (idx, peak, stab) in needs_care.iter().take(5) {
                    ui.label(
                        RichText::new(format!(
                            "• {} (#{idx}): Dip {:.2} / 3.50 mm · Stabilite %{stab}",
                            app.keymap.label_for(Some(*idx)),
                            *peak as f32 / 100.0
                        ))
                        .small()
                        .color(TEXT1),
                    );
                }
            });
        }

        ui.add_space(8.0);
        if ranked.is_empty() {
            ui.label(RichText::new("Analiz için Canlı Test açıkken birkaç tuşa basın.").small().color(TEXT3));
        } else {
            ui.horizontal_wrapped(|ui| {
                for (idx, presses, peak, stab) in ranked.iter().take(8) {
                    let lbl = app.keymap.label_for(Some(*idx));
                    let col = if *stab < 85 || (*peak > 0 && *peak < 330) {
                        RED
                    } else if *peak >= 340 {
                        GREEN
                    } else {
                        CYAN
                    };
                    let bg = if col == RED {
                        theme::RED_SOFT
                    } else if col == GREEN {
                        theme::GREEN_SOFT
                    } else {
                        theme::CYAN_SOFT
                    };
                    theme::pill(
                        ui,
                        &format!("{lbl}: {presses}× · Dip {:.2}mm · %{stab}", *peak as f32 / 100.0),
                        col,
                        bg,
                    );
                }
            });
        }
        help::inline_hint(ui, app.settings.guide_mode, HELP_MAINTENANCE.on_desc, CYAN);
    });
}

fn tick_calibration(
    cal: &mut CalibrationState,
    hid: &crate::hid::HidHandle,
    rx_slot: &mut Option<Receiver<Result<[u16; MATRIX_SIZE], String>>>,
) {
    if cal.cursor >= cal.queue.len() {
        return;
    }
    if let Some(rx) = rx_slot {
        match rx.try_recv() {
            Ok(Ok(values)) => {
                *rx_slot = None;
                process_cal_frame(cal, &values);
            }
            Ok(Err(e)) => {
                *rx_slot = None;
                cal.last_message = format!("Okuma hatası: {e}");
            }
            Err(TryRecvError::Empty) => return,
            Err(_) => {
                *rx_slot = None;
            }
        }
    }
    if rx_slot.is_none() && Instant::now() >= cal.next_poll {
        cal.next_poll = Instant::now() + Duration::from_millis(35);
        *rx_slot = hid.read_live_once();
    }
}

fn process_cal_frame(cal: &mut CalibrationState, values: &[u16; MATRIX_SIZE]) {
    if cal.waiting_release {
        if values.iter().all(|&v| v < 60) {
            cal.waiting_release = false;
            cal.saw_rest = false;
            cal.cursor += 1;
            cal.last_message = "Bırakıldı. Sonraki tuş için hazır.".into();
        }
        return;
    }
    if !cal.saw_rest {
        if values.iter().any(|&v| v < 50) {
            cal.saw_rest = true;
            cal.last_message = "Hedef tuşa tam basın (> 1.20 mm)…".into();
        }
        return;
    }
    let label = cal.queue[cal.cursor].clone();
    let protected: HashSet<u8> = cal
        .updated
        .keys
        .iter()
        .filter(|k| !cal.queue.contains(&k.label))
        .filter_map(|k| k.idx)
        .collect();
    let mut best: Option<(u8, u16)> = None;
    for idx in 0..MATRIX_SIZE as u8 {
        if protected.contains(&idx) {
            continue;
        }
        let v = values[idx as usize];
        if v >= 120 && best.map(|(_, p)| v > p).unwrap_or(true) {
            best = Some((idx, v));
        }
    }
    if let Some((idx, peak)) = best {
        if let Some(owner) = cal
            .updated
            .keys
            .iter()
            .find(|k| k.idx == Some(idx))
            .map(|k| k.label.clone())
        {
            if owner != label {
                if let Some(old) = cal.updated.key_mut(idx) {
                    old.idx = None;
                    old.calibrate = true;
                }
                if !cal.queue.contains(&owner) {
                    cal.queue.push(owner);
                }
            }
        }
        if let Some(key) = cal
            .updated
            .keys
            .iter_mut()
            .find(|k| k.label.eq_ignore_ascii_case(&label))
        {
            key.idx = Some(idx);
            key.calibrate = false;
        }
        if label.eq_ignore_ascii_case("Fn") {
            cal.updated.fn_index = idx;
        }
        cal.changed += 1;
        cal.waiting_release = true;
        cal.last_message = format!(
            "Yakalandı: {label} → #{idx} ({:.2} mm). Tuşu bırakın…",
            peak as f32 / 100.0
        );
    }
}

fn draw_oscilloscope(ui: &mut egui::Ui, samples: &VecDeque<(u16, bool)>) {
    let w = ui.available_width().max(260.0);
    let h = 92.0_f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 8.0, theme::PLATE);
    p.rect_stroke(rect, 8.0, Stroke::new(1.0_f32, theme::SURFACE_BORDER), egui::StrokeKind::Inside);

    for frac in [0.25_f32, 0.5, 0.75] {
        let y = rect.bottom() - rect.height() * frac;
        p.line_segment(
            [Pos2::new(rect.left() + 6.0, y), Pos2::new(rect.right() - 6.0, y)],
            Stroke::new(1.0_f32, theme::RAIL_BORDER),
        );
    }
    p.text(
        Pos2::new(rect.left() + 8.0, rect.top() + 5.0),
        Align2::LEFT_TOP,
        "3.50 mm",
        FontId::monospace(8.5),
        TEXT3,
    );
    p.text(
        Pos2::new(rect.left() + 8.0, rect.bottom() - 5.0),
        Align2::LEFT_BOTTOM,
        "0.00 mm (Taban)",
        FontId::monospace(8.5),
        TEXT3,
    );

    if samples.len() >= 2 {
        let step_x = (rect.width() - 16.0) / 119.0;
        let pts: Vec<(Pos2, bool)> = samples
            .iter()
            .enumerate()
            .map(|(i, &(val, trig))| {
                let x = rect.left() + 8.0 + i as f32 * step_x;
                let norm = (val as f32 / 350.0).clamp(0.0, 1.0);
                let y = rect.bottom() - 8.0 - norm * (rect.height() - 16.0);
                (Pos2::new(x, y), trig)
            })
            .collect();
        for win in pts.windows(2) {
            let col: Color32 = if win[1].1 { YELLOW } else { CYAN };
            p.line_segment([win[0].0, win[1].0], Stroke::new(1.8_f32, col));
        }
    }
    let _ = PURPLE;
}

fn show_rhythm_trainer_card(app: &mut App, ui: &mut egui::Ui) {
    theme::card_full(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                theme::eyebrow(ui, "PASİF ÖLÇÜM · SIFIR ENJEKSİYON");
                ui.label(RichText::new("Strafe & Kombo Ritim Antrenörü").size(15.5).strong().color(TEXT1));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                help::help_badge(ui, &HELP_RHYTHM_TRAINER);
                if theme::ghost_button(ui, "Ölçümleri Temizle").clicked() {
                    app.rhythm_trainer.clear();
                }
            });
        });
        ui.add_space(8.0);

        let total_w = ui.available_width();
        let gap = 12.0_f32;
        let half_w = ((total_w - gap) * 0.5).max(300.0);

        ui.horizontal_top(|ui| {
            // Left: CS2 A <-> D Counter-Strafe Analyzer
            ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                theme::subcard_full(ui, |ui| {
                    let score = app.rhythm_trainer.strafe_consistency_pct();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("CS2 Counter-Strafe Ölçer (A ↔ D)").strong().color(CYAN));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let col = if score >= 75 { GREEN } else if score >= 45 { YELLOW } else { RED };
                            theme::pill(ui, &format!("Tutarlılık: %{score}"), col, theme::WELL);
                        });
                    });
                    ui.add_space(6.0);
                    if app.rhythm_trainer.strafe_samples.is_empty() {
                        ui.label(RichText::new("A ve D arasında peş peşe geçiş yapın (ör. A bırak -> D bas).").small().color(TEXT3));
                    } else {
                        ui.horizontal_wrapped(|ui| {
                            for (dir, ms) in app.rhythm_trainer.strafe_samples.iter().take(10) {
                                let (txt, col, bg) = if *ms < 0 {
                                    (format!("{dir}: Çakışma"), RED, theme::RED_SOFT)
                                } else if *ms <= 22 {
                                    (format!("{dir}: +{ms}ms"), GREEN, theme::GREEN_SOFT)
                                } else if *ms <= 55 {
                                    (format!("{dir}: +{ms}ms"), YELLOW, theme::YELLOW_SOFT)
                                } else {
                                    (format!("{dir}: +{ms}ms"), TEXT2, theme::WELL)
                                };
                                theme::pill(ui, &txt, col, bg);
                            }
                        });
                    }
                });
            });

            ui.add_space(gap);

            // Right: Knight Online 3-5 / 7-8 Combo Rhythm Analyzer
            ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                theme::subcard_full(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Knight Online 3-5 / 7-8 Kombo Ritim Ölçer").strong().color(YELLOW));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(avg) = app.rhythm_trainer.ko_avg_ms() {
                                theme::pill(ui, &format!("Ort: {avg} ms"), PURPLE, theme::PURPLE_SOFT);
                            }
                        });
                    });
                    ui.add_space(6.0);
                    if app.rhythm_trainer.ko_samples.is_empty() {
                        ui.label(RichText::new("3↔4 veya 7↔8 tuşlarına ritmik basın.").small().color(TEXT3));
                    } else {
                        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), egui::Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(bar_rect, 6.0, theme::PLATE);
                        let n = app.rhythm_trainer.ko_samples.len().max(1) as f32;
                        let bw = (bar_rect.width() - 12.0) / n;
                        for (bi, (_lbl, dt)) in app.rhythm_trainer.ko_samples.iter().enumerate() {
                            let h = ((*dt as f32 / 350.0).clamp(0.1, 1.0)) * (bar_rect.height() - 8.0);
                            let x0 = bar_rect.left() + 6.0 + bi as f32 * bw + 1.5;
                            let r = egui::Rect::from_min_max(
                                Pos2::new(x0, bar_rect.bottom() - 4.0 - h),
                                Pos2::new(x0 + (bw - 3.0).max(3.0), bar_rect.bottom() - 4.0),
                            );
                            let col = if *dt <= 140 { GREEN } else if *dt <= 240 { YELLOW } else { CYAN };
                            p.rect_filled(r, 2.0, col);
                        }
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            for (lbl, dt) in app.rhythm_trainer.ko_samples.iter().take(6) {
                                theme::pill(ui, &format!("{lbl} {dt}ms"), YELLOW, theme::YELLOW_SOFT);
                            }
                        });
                    }
                });
            });
        });

        help::inline_hint(ui, app.settings.guide_mode, HELP_RHYTHM_TRAINER.on_desc, CYAN);
    });
}

fn show_polling_verifier_card(app: &mut App, ui: &mut egui::Ui) {
    theme::card_full(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                theme::eyebrow(ui, "GERÇEK USB POLLING & JITTER DOĞRULAYICI");
                ui.label(RichText::new("8000 Hz USB Port & Paket Stabilite Ölçeri").size(15.5).strong().color(TEXT1));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                help::help_badge(ui, &HELP_POLLING_VERIFIER);
                if theme::ghost_button(ui, "Testi Sıfırla").clicked() {
                    app.polling_verifier.clear();
                    app.polling_stats = Default::default();
                }
            });
        });
        ui.add_space(8.0);
        let st = &app.polling_stats;
        ui.horizontal_wrapped(|ui| {
            let hz_txt = if st.samples > 0 {
                format!("{:.0} Hz", st.avg_hz)
            } else {
                "—".into()
            };
            widgets::stat_tile(ui, "Ölçülen Hız", &hz_txt, CYAN);
            widgets::stat_tile(
                ui,
                "Aralık (Min/Maks)",
                &format!("{:.2} / {:.2} ms", st.min_ms, st.max_ms),
                TEXT1,
            );
            widgets::stat_tile(ui, "Jitter (±Sapma)", &format!("±{:.2} ms", st.jitter_ms), YELLOW);
            widgets::stat_tile(
                ui,
                "Paket Kaybı / Gecikme",
                &format!("%{:.1} ({} örnek)", st.drop_pct, st.samples),
                if st.drop_pct > 5.0 { RED } else { GREEN },
            );
        });
        if st.low_bandwidth_warning {
            ui.add_space(8.0);
            theme::note_frame(theme::RED_SOFT, RED).show(ui, |ui| {
                ui.label(
                    RichText::new(
                        "⚠ Klavye şu an düşük bant genişlikli bir USB portuna/hub'a bağlı; tam 8000 Hz için anakart arka panelindeki doğrudan CPU'ya bağlı USB 3.2 portunu kullanın.",
                    )
                    .small()
                    .strong()
                    .color(RED),
                );
            });
        }
        help::inline_status(ui, app.settings.guide_mode, st.samples > 0, &HELP_POLLING_VERIFIER);
    });
}
