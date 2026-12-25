//! Performance tab (Wootility v5 layout): centered 65% keyboard chassis above a
//! clean 3-column control card grid (Actuation, Rapid Trigger, Polling Rate & Modes).

use egui::{ComboBox, RichText};

use crate::config::profile::{apply_curve_and_top_deadzone, ResponseCurve};
use crate::config::MATRIX_SIZE;
use crate::hid::safety::apply_safe_fix;
use crate::perf_pro::apply_asymmetric_rapid_stop;
use crate::ui::app::{App, ConfirmAction, JobReply, PendingJob, PerfSubTab};
use crate::ui::help::{
    self, HELP_ACTUATION, HELP_GAME_BOOST, HELP_POLLING, HELP_RAPID_STOP, HELP_RAPID_TRIGGER,
    HELP_RAPPY_SNAPPY, HELP_REBOUND_GUARD, HELP_SELECTIVE_SCAN, HELP_SOCD, HELP_TACHYON,
    HELP_TOP_DEADZONE_CURVE, HELP_USB_SUSPEND,
};
use crate::ui::keyboard_view::{self, DeckMode, KeyboardState};
use crate::ui::theme::{self, CYAN, GREEN, PURPLE, RED, RED_SOFT, TEXT1, TEXT2, TEXT3, YELLOW};
use crate::ui::widgets;

pub const KO_SKILL_ROW: [u8; 9] = [7, 13, 19, 25, 31, 37, 43, 49, 55];
pub const KO_COMBO_POT: [u8; 4] = [19, 25, 43, 49];
pub const KO_TARGET_BUFF: [u8; 4] = [31, 37, 16, 26];
pub const KO_WASD: [u8; 4] = [14, 9, 15, 21];
pub const KO_CHAT_GUARD: [u8; 6] = [81, 1, 2, 39, 3, 17];

pub fn show_quick_group_bar(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("HIZLI GRUP:").size(10.5).strong().color(TEXT3));
        let groups: [(&str, &[u8], egui::Color32, &str); 5] = [
            ("KO Skill (1-9)", &KO_SKILL_ROW, PURPLE, "1–9 sayı sırasını seç"),
            ("KO Kombo/Pot (3,4,7,8)", &KO_COMBO_POT, YELLOW, "3'lü/5'li Ok, Minor ve HP Pot (0.25mm + RT)"),
            ("KO Target/Buff (5,6,Z,R)", &KO_TARGET_BUFF, CYAN, "Light Feet, Lupine, Z-Target, R-Attack (0.40mm + RT)"),
            ("WASD", &KO_WASD, GREEN, "W, A, S, D hareket ve slide tuşları"),
            (
                "Chat Koruma (Enter/Esc/Tab)",
                &KO_CHAT_GUARD,
                RED,
                "Yanlış basım korumalı: Enter, Esc, Tab, H, Caps, Win L (2.00mm)",
            ),
        ];
        for (label, indices, accent, tip) in groups {
            let active = app.selection.matches_group(indices);
            if theme::chip(ui, label, active, accent)
                .on_hover_text(tip)
                .clicked()
            {
                app.selection.set_group(indices);
                app.sync_drafts_from_selection();
            }
        }
        let all_sel = app.selection.keys.len() == app.cached_keymap_indices.len();
        if theme::chip(ui, "Tümü", all_sel, TEXT1)
            .on_hover_text("67 aktif tuşun tamamını seç")
            .clicked()
        {
            let all = app.cached_keymap_indices.clone();
            app.selection.set_group(&all);
            app.sync_drafts_from_selection();
        }
        if !app.selection.keys.is_empty()
            && theme::chip(ui, "Temizle", false, TEXT2)
                .on_hover_text("Seçimi temizle")
                .clicked()
        {
            app.selection.clear();
        }
    });
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        if theme::chip(
            ui,
            "🎯 Tetikleme, RT & Polling",
            app.perf_subtab == PerfSubTab::TriggerAndPolling,
            YELLOW,
        )
        .clicked()
        {
            app.perf_subtab = PerfSubTab::TriggerAndPolling;
        }
        if theme::chip(
            ui,
            "⚔ Rappy Snappy & SOCD",
            app.perf_subtab == PerfSubTab::CombatAndSocd,
            CYAN,
        )
        .clicked()
        {
            app.perf_subtab = PerfSubTab::CombatAndSocd;
        }
    });
    ui.add_space(6.0);

    // Centered hero 67-key keyboard chassis with KO quick-group selector bar & Live Switch Simulator
    theme::hero_card_full(ui, YELLOW, |ui| {
        ui.horizontal_wrapped(|ui| {
            show_quick_group_bar(app, ui);
            let apply_preset = |app: &mut App, act: u16, rel: u16, rt: bool, rtp: u16, rtl: u16, lbl: &str| {
                let targets = if app.selection.keys.is_empty() {
                    app.cached_keymap_indices.clone()
                } else {
                    app.selection.sorted()
                };
                app.draft_actuation = act;
                app.draft_release = rel;
                app.draft_rt_on = rt;
                app.draft_rt_press = rtp;
                app.draft_rt_lift = rtl;
                apply_draft_to_selection(app, &targets);
                app.push_toast(format!("{lbl} -> {} tuşa uygulandı", targets.len()), false);
            };
            ui.separator();
            if theme::chip(ui, "⚡ 0.15 Pro", false, YELLOW).clicked() {
                apply_preset(app, 15, 5, true, 15, 10, "E-Spor Pro (0.15mm + RT)");
            }
            if theme::chip(ui, "🏹 0.25 KO", false, PURPLE).clicked() {
                apply_preset(app, 25, 5, true, 20, 20, "KO Kombo (0.25mm + RT)");
            }
            if theme::chip(ui, "🎯 0.8 FPS", false, CYAN).clicked() {
                apply_preset(app, 80, 100, true, 25, 25, "FPS Dengeli (0.80mm + RT)");
            }
            if theme::chip(ui, "⌨ 1.6 Yazım", false, theme::TEXT2).clicked() {
                apply_preset(app, 160, 180, false, 30, 30, "Yazım Modu (1.60mm)");
            }
        });
        ui.add_space(6.0);

        let risky = app.health.risky_indices();
        let pending = app.cached_dirty_keys.clone();
        let show_ko_badges = app.is_knight_online_active();
        let keycap_palette = app.active_keycap_palette();
        let scan_focus = app.scan_focus_indices();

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
        let sim_act = app.perf.actuation[sim_i];
        let sim_rel = app.perf.release[sim_i];
        let sim_rt = app.perf.rt_on(sim_i);
        let sim_rtp = app.perf.rt_press[sim_i].max(10);
        let sim_rtl = app.perf.rt_lift[sim_i].max(10);
        let sim_dz = app.perf.dead[sim_i];
        let sim_depth = app.sim_travel_mm.round().clamp(0.0, 350.0) as u16;

        let deck_avail = ui.available_width();
        let show_side_sim = deck_avail >= 960.0;
        let sim_w = (deck_avail * 0.25).clamp(275.0, 330.0);
        let sim_gap = 12.0_f32;
        let kbd_w = if show_side_sim {
            (deck_avail - sim_w - sim_gap).max(560.0)
        } else {
            deck_avail
        };

        let mut clicked_any = false;
        ui.horizontal_top(|ui| {
            if show_side_sim {
                ui.allocate_ui_with_layout(
                    egui::vec2(sim_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.horizontal(|ui| {
                            theme::eyebrow(ui, "ANLIK TUŞ SİMÜLATÖRÜ");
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
                            sim_act,
                            sim_rel,
                            sim_rt,
                            sim_rtp,
                            sim_rtl,
                            sim_dz,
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
                    let resp = keyboard_view::show(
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
                            heatmap: None,
                            preview_colors: None,
                            reactive_levels: None,
                            scan_focus: Some(&scan_focus),
                            brush_mode: false,
                            mode: DeckMode::Performance,
                            live_active: app.live_active || app.focus_live_running,
                            compact: true,
                            show_ko_badges,
                        },
                    );
                    clicked_any = resp.clicked.is_some() || resp.double_clicked.is_some();
                },
            );
        });
        if clicked_any {
            app.sync_drafts_from_selection();
        }
    });

    ui.add_space(8.0);

    // Sub-menu content (no vertical scroll!)
    let sel = app.selection.sorted();
    let total_w = ui.available_width();
    let gap = 12.0_f32;

    match app.perf_subtab {
        PerfSubTab::TriggerAndPolling => {
            let col_w = ((total_w - gap * 2.0) / 3.0).max(260.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(col_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        show_card_actuation(app, ui, &sel);
                    },
                );
                ui.add_space(gap);
                ui.allocate_ui_with_layout(
                    egui::vec2(col_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        show_card_rt(app, ui, &sel);
                    },
                );
                ui.add_space(gap);
                ui.allocate_ui_with_layout(
                    egui::vec2(col_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        show_card_modes(app, ui);
                    },
                );
            });
        }
        PerfSubTab::CombatAndSocd => {
            let col_w = ((total_w - gap) * 0.5).max(320.0);
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(col_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        show_card_rappy_snappy(app, ui);
                    },
                );
                ui.add_space(gap);
                ui.allocate_ui_with_layout(
                    egui::vec2(col_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        show_card_socd_and_health(app, ui);
                    },
                );
            });
        }
    }
}

fn show_card_actuation(app: &mut App, ui: &mut egui::Ui, sel: &[u8]) {
    theme::card_full(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                theme::eyebrow(ui, "TETİKLEME MESAFESİ");
                ui.label(RichText::new("Actuation Point").size(15.5).strong().color(TEXT1));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                help::help_badge(ui, &HELP_ACTUATION);
                theme::pill(
                    ui,
                    &app.selection.label_summary(&app.keymap, 3),
                    YELLOW,
                    theme::YELLOW_SOFT,
                );
            });
        });
        ui.add_space(8.0);

        let live_first = sel
            .first()
            .and_then(|&idx| {
                if app.live_active && app.live.get(idx as usize).copied().unwrap_or(0) > 0 {
                    app.live.get(idx as usize).copied()
                } else if app.sim_key_idx.is_some_and(|si| sel.contains(&si))
                    && app.sim_travel_mm > 0.5
                {
                    Some(app.sim_travel_mm.round().clamp(0.0, 350.0) as u16)
                } else {
                    None
                }
            });
        widgets::switch_animation(
            ui,
            app.draft_actuation,
            app.draft_release,
            app.draft_rt_on,
            app.draft_rt_press,
            app.draft_rt_lift,
            app.draft_dead,
            live_first,
        );

        ui.add_space(8.0);
        ui.add_enabled_ui(!sel.is_empty(), |ui| {
            let mut changed = widgets::woot_slider(
                ui,
                "Actuation Point",
                &mut app.draft_actuation,
                10,
                350,
                5,
                YELLOW,
            );
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (val, lbl) in [(20u16, "0.2 mm"), (80, "0.8 mm"), (150, "1.5 mm"), (200, "2.0 mm")] {
                    if theme::chip(ui, lbl, app.draft_actuation == val, YELLOW).clicked() {
                        app.draft_actuation = val;
                        changed = true;
                    }
                }
            });
            if changed {
                apply_draft_to_selection(app, sel);
            }
        });
        help::inline_hint(
            ui,
            app.settings.guide_mode,
            &format!(
                "Seçili Actuation: {:.2} mm. Düşük değer (0.20–0.40 mm) rekabetçi hız; 2.00 mm ise Enter/Esc gibi yanlış basım korumasını sağlar.",
                app.draft_actuation as f32 / 100.0
            ),
            YELLOW,
        );

        ui.add_space(10.0);
        // Feature 3: Per-key Top Deadzone (0.00 - 0.30 mm) & Response Curve
        theme::subcard_full(ui, |ui| {
            ui.horizontal(|ui| {
                theme::eyebrow(ui, "ÜST ÖLÜ BÖLGE & TEPKİ EĞRİSİ");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    help::help_badge(ui, &HELP_TOP_DEADZONE_CURVE);
                });
            });
            let first_idx = sel.first().copied();
            let mut curve_cfg = first_idx
                .and_then(|idx| {
                    app.profiles
                        .find(&app.selected_profile_name)
                        .and_then(|p| p.key_curves.get(&idx).copied())
                })
                .unwrap_or_default();
            let mut curve_changed = false;

            ui.add_enabled_ui(!sel.is_empty(), |ui| {
                let mut tdz = curve_cfg.top_deadzone;
                if widgets::woot_slider(
                    ui,
                    "Top Deadzone (Üst Ölü Bölge)",
                    &mut tdz,
                    0,
                    30,
                    5,
                    PURPLE,
                ) {
                    curve_cfg.top_deadzone = tdz;
                    curve_changed = true;
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for c in ResponseCurve::ALL {
                        let act = curve_cfg.curve == c;
                        if theme::chip(ui, c.label(), act, CYAN).clicked() {
                            curve_cfg.curve = c;
                            curve_changed = true;
                        }
                    }
                });
            });

            // Mini visual response curve preview
            let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 44.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, 5.0, theme::WELL);
            let mut pts = Vec::with_capacity(20);
            for step in 0..=19 {
                let x_norm = step as f32 / 19.0;
                let raw_mm = (x_norm * 350.0).round() as u16;
                let (shaped_mm, _) = apply_curve_and_top_deadzone(raw_mm, app.draft_actuation, &curve_cfg);
                let y_norm = shaped_mm as f32 / 350.0;
                pts.push(egui::pos2(
                    rect.left() + 8.0 + x_norm * (rect.width() - 16.0),
                    rect.bottom() - 6.0 - y_norm * (rect.height() - 12.0),
                ));
            }
            p.add(egui::Shape::line(pts, egui::Stroke::new(2.0_f32, CYAN)));

            if curve_changed {
                if let Some(prof) = app
                    .profiles
                    .profiles
                    .iter_mut()
                    .find(|p| p.name.eq_ignore_ascii_case(&app.selected_profile_name))
                {
                    let min_act = curve_cfg.top_deadzone.saturating_add(5);
                    for &idx in sel {
                        prof.key_curves.insert(idx, curve_cfg);
                        if (idx as usize) < MATRIX_SIZE && app.perf.actuation[idx as usize] < min_act {
                            app.perf.actuation[idx as usize] = min_act;
                            app.draft_actuation = app.draft_actuation.max(min_act);
                        }
                    }
                    let _ = app.profiles.save(&app.paths);
                    app.recompute_health();
                    app.mark_perf_dirty(240);
                }
            }
            help::inline_status(
                ui,
                app.settings.guide_mode,
                curve_cfg.top_deadzone > 0 || curve_cfg.curve != ResponseCurve::LinearBalanced,
                &HELP_TOP_DEADZONE_CURVE,
            );
        });
    });
}

fn show_card_rt(app: &mut App, ui: &mut egui::Ui, sel: &[u8]) {
    theme::card_full(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                theme::eyebrow(ui, "DİNAMİK SIFIRLAMA");
                ui.label(RichText::new("Rapid Trigger (RT)").size(15.5).strong().color(TEXT1));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                help::help_badge(ui, &HELP_RAPID_TRIGGER);
                ui.add_enabled_ui(!sel.is_empty(), |ui| {
                    if widgets::toggle_switch(ui, &mut app.draft_rt_on, CYAN) {
                        apply_draft_to_selection(app, sel);
                    }
                });
            });
        });

        ui.add_space(8.0);
        let live_first = sel.first().and_then(|&idx| {
            if app.live_active || app.focus_live_running {
                app.live.get(idx as usize).copied()
            } else {
                None
            }
        });
        widgets::response_curve_graph(
            ui,
            app.draft_actuation,
            app.draft_release,
            app.draft_rt_on,
            app.draft_rt_press,
            app.draft_rt_lift,
            app.draft_dead,
            live_first,
        );
        ui.add_space(8.0);
        ui.add_enabled_ui(!sel.is_empty(), |ui| {
            let mut changed = false;
            if app.draft_rt_on {
                if widgets::woot_slider(
                    ui,
                    "RT Press (Basış)",
                    &mut app.draft_rt_press,
                    5,
                    350,
                    5,
                    CYAN,
                ) {
                    changed = true;
                }
                ui.add_space(8.0);
                if widgets::woot_slider(
                    ui,
                    "RT Release (Bırakış)",
                    &mut app.draft_rt_lift,
                    5,
                    350,
                    5,
                    CYAN,
                ) {
                    changed = true;
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut app.continuous_rt, "Continuous RT (Tam sıfırlama)").changed() {
                        changed = true;
                    }
                });
                ui.add_space(6.0);
                // Feature 6: Asymmetric Rapid Stop preset (Press 0.25mm / Release 0.10mm)
                ui.horizontal_wrapped(|ui| {
                    let is_rstop = app.draft_rt_press == 25 && app.draft_rt_lift == 10;
                    if theme::chip(
                        ui,
                        "⚡ Rapid Stop (Press 0.25 / Release 0.10)",
                        is_rstop,
                        YELLOW,
                    )
                    .clicked()
                    {
                        app.draft_rt_on = true;
                        app.draft_rt_press = 25;
                        app.draft_rt_lift = 10;
                        apply_asymmetric_rapid_stop(&mut app.perf, sel);
                        app.recompute_health();
                        app.mark_perf_dirty(120);
                        app.push_toast("Rapid Stop (Press 0.25 / Release 0.10 mm) uygulandı", false);
                    }
                    help::help_badge(ui, &HELP_RAPID_STOP);
                });
                help::inline_status(
                    ui,
                    app.settings.guide_mode,
                    app.draft_rt_on && app.draft_rt_lift < app.draft_rt_press,
                    &HELP_RAPID_STOP,
                );
            } else {
                if widgets::woot_slider(
                    ui,
                    "Release Point (Sabit)",
                    &mut app.draft_release,
                    5,
                    350,
                    5,
                    GREEN,
                ) {
                    changed = true;
                }
                ui.add_space(8.0);
                if widgets::woot_slider(
                    ui,
                    "Bottom Deadzone",
                    &mut app.draft_dead,
                    0,
                    200,
                    5,
                    TEXT2,
                ) {
                    changed = true;
                }
            }
            if changed {
                apply_draft_to_selection(app, sel);
            }
        });

        if sel.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("Düzenlemek için yukarıdan bir veya daha fazla tuş seçin.").small().color(TEXT3));
        }
        help::inline_status(ui, app.settings.guide_mode, app.draft_rt_on, &HELP_RAPID_TRIGGER);

        ui.add_space(10.0);
        // Feature 5: Rebound Guard (Adaptive Release Hysteresis 0..=8 ms)
        theme::subcard_full(ui, |ui| {
            let prof_idx = app
                .profiles
                .profiles
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(&app.selected_profile_name));
            if let Some(pi) = prof_idx {
                let mut guard_ms = app.profiles.profiles[pi].rebound_guard_ms.min(8);
                ui.horizontal(|ui| {
                    theme::eyebrow(ui, "DİP SEKME ÇİFT BASIM FİLTRESİ");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        help::help_badge(ui, &HELP_REBOUND_GUARD);
                    });
                });
                if ui
                    .add(egui::Slider::new(&mut guard_ms, 0..=8).text("Rebound Guard (ms)"))
                    .changed()
                {
                    app.profiles.profiles[pi].rebound_guard_ms = guard_ms;
                    let _ = app.profiles.save(&app.paths);
                }
                if app.rebound_suppressed_count > 0 {
                    theme::pill(
                        ui,
                        &format!("Filtrelenen sekme: {}", app.rebound_suppressed_count),
                        GREEN,
                        theme::GREEN_SOFT,
                    );
                }
                help::inline_status(ui, app.settings.guide_mode, guard_ms > 0, &HELP_REBOUND_GUARD);
            }
        });
    });
}

fn show_card_modes(app: &mut App, ui: &mut egui::Ui) {
    theme::card_full(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                theme::eyebrow(ui, "DONANIM & GÜVENLİK");
                ui.label(RichText::new("Polling Rate & Modlar").size(15.5).strong().color(TEXT1));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                help::help_badge(ui, &HELP_POLLING);
            });
        });
        ui.add_space(8.0);

        // Wootility pill polling rate selector (1K / 2K / 4K / 8K)
        ui.horizontal_wrapped(|ui| {
            for r in [1000u32, 2000, 4000, 8000] {
                let active = app.poll_rate == Some(r);
                let accent = if r == 8000 { PURPLE } else { YELLOW };
                let lbl = format!("{r} Hz");
                if theme::chip(ui, &lbl, active, accent).clicked() {
                    if let Some(rx) = app.hid.write_rate(r) {
                        app.pending.push(PendingJob {
                            label: format!("Set {r} Hz"),
                            reply: JobReply::RateWrite(r, rx),
                        });
                    }
                }
            }
        });

        ui.add_space(10.0);
        // Wootility-style Tachyon Mode (Scan-Rate Priority)
        theme::subcard_full(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Tachyon Modu (Low-Latency Scan Priority)")
                            .size(12.5)
                            .strong()
                            .color(if app.tachyon.enabled { PURPLE } else { TEXT1 }),
                    );
                    let status_txt = if app.tachyon.enabled {
                        "Aktif • MCU Tarama Öncelikli (Statik RGB)"
                    } else {
                        "Pasif • Tam RGB Efektleri"
                    };
                    ui.label(
                        RichText::new(status_txt)
                            .size(11.0)
                            .color(if app.tachyon.enabled { PURPLE } else { TEXT2 }),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    help::help_badge(ui, &HELP_TACHYON);
                    let mut t_on = app.tachyon.enabled;
                    if widgets::toggle_switch(ui, &mut t_on, PURPLE) {
                        app.set_tachyon(t_on);
                    }
                });
            });
            help::inline_status(ui, app.settings.guide_mode, app.tachyon.enabled, &HELP_TACHYON);
        });

        ui.add_space(10.0);
        // Feature 1: Selective High-Scan Zone
        theme::subcard_full(ui, |ui| {
            if let Some(pi) = app
                .profiles
                .profiles
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(&app.selected_profile_name))
            {
                let mut en = app.profiles.profiles[pi].high_scan_enabled;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Aktif Oyun Tuşlarına Tarama Önceliği Ver").size(12.0).strong().color(if en { PURPLE } else { TEXT1 }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        help::help_badge(ui, &HELP_SELECTIVE_SCAN);
                        if widgets::toggle_switch(ui, &mut en, PURPLE) {
                            app.profiles.profiles[pi].high_scan_enabled = en;
                            let _ = app.profiles.save(&app.paths);
                            let p = app.profiles.profiles[pi].clone();
                            app.apply_profile_to_keyboard(&p, false);
                        }
                    });
                });
                help::inline_status(ui, app.settings.guide_mode, en, &HELP_SELECTIVE_SCAN);
            }
        });

        ui.add_space(8.0);
        // Features 2 & 4: USB Selective Suspend Guard & Hookless Auto Game-Boost
        theme::subcard_full(ui, |ui| {
            let mut changed = false;
            ui.horizontal(|ui| {
                changed |= ui
                    .checkbox(&mut app.settings.usb_suspend_guard, "USB Selective Suspend Koruması")
                    .changed();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    help::help_badge(ui, &HELP_USB_SUSPEND);
                });
            });
            if app.sys_perf_guard.usb_awake_active {
                theme::pill(ui, "USB Portu Uyanık (8K Koruma)", GREEN, theme::GREEN_SOFT);
            }
            help::inline_status(ui, app.settings.guide_mode, app.settings.usb_suspend_guard, &HELP_USB_SUSPEND);

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                changed |= ui
                    .checkbox(&mut app.settings.auto_game_boost, "Oyun İçi Auto Game-Boost (0.5 ms)")
                    .changed();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    help::help_badge(ui, &HELP_GAME_BOOST);
                });
            });
            if app.game_boost_active {
                let res_lbl = if app.sys_perf_guard.resolved_half_ms {
                    "⚡ Game-Boost Aktif (0.5 ms Timer)"
                } else {
                    "⚡ Game-Boost Aktif (1 ms Timer)"
                };
                theme::pill(ui, res_lbl, PURPLE, theme::PURPLE_SOFT);
            }
            help::inline_status(ui, app.settings.guide_mode, app.settings.auto_game_boost, &HELP_GAME_BOOST);
            if changed {
                let _ = app.settings.save(&app.paths);
            }
        });
    });
}

fn show_card_socd_and_health(app: &mut App, ui: &mut egui::Ui) {
    theme::card_full(ui, |ui| {
        // Win-Key lock & SOCD pair
        ui.horizontal(|ui| {
            ui.label(RichText::new("Win-Key Kilidi").size(12.5).color(TEXT2));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::toggle_switch(ui, &mut app.win_lock_toggle, PURPLE) {
                    let four = if app.win_lock_toggle {
                        [0u8, 0, 0, 0]
                    } else {
                        [0u8, 0, 227, 0]
                    };
                    if let Some(rx) = app.hid.write_key_actions(app.hw_profile, vec![(17, four)], false) {
                        app.pending.push(PendingJob {
                            label: if app.win_lock_toggle { "Lock Win Key" } else { "Unlock Win Key" }.into(),
                            reply: JobReply::KeyActionsWrite(rx),
                        });
                    }
                }
            });
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            theme::eyebrow(ui, "SOCD (LAST-KEY-WINS)");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                help::help_badge(ui, &HELP_SOCD);
                if theme::chip(ui, "A/D", app.socd_key_a == 9 && app.socd_key_b == 21, CYAN).clicked() {
                    app.socd_key_a = 9;
                    app.socd_key_b = 21;
                }
            });
        });
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("socd_a")
                .width(96.0)
                .selected_text(app.keymap.label_for(Some(app.socd_key_a)))
                .show_ui(ui, |ui| {
                    for k in &app.keymap.keys {
                        if let Some(idx) = k.idx {
                            ui.selectable_value(&mut app.socd_key_a, idx, format!("{} (#{idx})", k.label));
                        }
                    }
                });
            ComboBox::from_id_salt("socd_b")
                .width(96.0)
                .selected_text(app.keymap.label_for(Some(app.socd_key_b)))
                .show_ui(ui, |ui| {
                    for k in &app.keymap.keys {
                        if let Some(idx) = k.idx {
                            ui.selectable_value(&mut app.socd_key_b, idx, format!("{} (#{idx})", k.label));
                        }
                    }
                });
            let a = app.socd_key_a;
            let b = app.socd_key_b;
            let valid = a != b && (a as usize) < MATRIX_SIZE && (b as usize) < MATRIX_SIZE;
            if ui.add_enabled(valid, egui::Button::new("Bağla")).clicked() {
                app.perf.mode[a as usize] = (app.perf.mode[a as usize] & 0x80) | 7;
                app.perf.mode[b as usize] = (app.perf.mode[b as usize] & 0x80) | 7;
                app.snap_partners[a as usize] = b;
                app.snap_partners[b as usize] = a;
                let mut mode = [0u8; MATRIX_SIZE];
                mode.copy_from_slice(&app.perf.mode[..MATRIX_SIZE]);
                if let Some(rx) = app.hid.write_socd_pair(mode, vec![(a, b), (b, a)]) {
                    app.pending.push(PendingJob {
                        label: "Enable SOCD".into(),
                        reply: JobReply::SocdWrite(rx),
                    });
                }
            }
            if ui.add_enabled(valid, egui::Button::new("Sil")).clicked() {
                app.perf.mode[a as usize] &= 0x80;
                app.perf.mode[b as usize] &= 0x80;
                app.snap_partners[a as usize] = 255;
                app.snap_partners[b as usize] = 255;
                let mut mode = [0u8; MATRIX_SIZE];
                mode.copy_from_slice(&app.perf.mode[..MATRIX_SIZE]);
                if let Some(rx) = app.hid.write_socd_pair(mode, vec![(a, 255), (b, 255)]) {
                    app.pending.push(PendingJob {
                        label: "Clear SOCD".into(),
                        reply: JobReply::SocdWrite(rx),
                    });
                }
            }
        });

        ui.add_space(10.0);
        let issues = app.health.issues.len();
        let (bg, border, fg) = if issues > 0 {
            (RED_SOFT, RED, RED)
        } else {
            (theme::GREEN_SOFT, GREEN, GREEN)
        };
        theme::note_frame(bg, border).show(ui, |ui| {
            let txt = if issues == 0 {
                format!("Wobble Sağlığı: OK ({} tuş · ≥0.20mm RT uyumlu)", app.health.checked)
            } else {
                format!("Wobble Uyarısı: {issues} riskli tuş!")
            };
            ui.label(RichText::new(txt).size(11.5).strong().color(fg));
            for issue in app.health.issues.iter().take(3) {
                let mut parts = Vec::new();
                if let Some(a) = issue.suggested_actuation {
                    parts.push(format!("Act {:.2}mm", a as f32 / 100.0));
                }
                if let Some(rt) = issue.suggested_rt {
                    parts.push(format!("RT {:.2}mm", rt as f32 / 100.0));
                }
                if let Some(r) = issue.suggested_release {
                    parts.push(format!("Rel {:.2}mm", r as f32 / 100.0));
                }
                let hint = if parts.is_empty() {
                    "Değeri artır".to_string()
                } else {
                    format!("Öneri: {}", parts.join(", "))
                };
                ui.label(
                    RichText::new(format!("• {} (#{}): {hint}", issue.label, issue.idx))
                        .small()
                        .color(TEXT2),
                );
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if theme::ghost_button(ui, "3 sn Drift Tara").clicked() {
                if let Some(rx) = app.hid.scan_wobble(app.keymap.indices(), 3) {
                    app.pending.push(PendingJob {
                        label: "Measure rest drift".into(),
                        reply: JobReply::Wobble(rx),
                    });
                }
            }
            if issues > 0 && theme::primary_yellow_button(ui, "İlgili Tuşu Düzelt").clicked() {
                let risky_only: Vec<u8> = app.health.risky_indices().into_iter().collect();
                let fixed = apply_safe_fix(&app.perf, &app.health.rest_drift, &risky_only);
                app.confirm = Some(ConfirmAction::ApplySafeFix(fixed));
            }
        });
    });
}

fn apply_draft_to_selection(app: &mut App, sel: &[u8]) {
    for &idx in sel {
        let i = idx as usize;
        if i < MATRIX_SIZE {
            app.perf.actuation[i] = app.draft_actuation.clamp(10, 350);
            app.perf.release[i] = if app.continuous_rt {
                5
            } else {
                app.draft_release.clamp(1, 350)
            };
            app.perf.set_rt(i, app.draft_rt_on);
            if app.draft_rt_on {
                app.perf.rt_press[i] = app.draft_rt_press.clamp(5, 350);
                app.perf.rt_lift[i] = app.draft_rt_lift.clamp(5, 350);
            } else {
                app.perf.rt_press[i] = 0;
                app.perf.rt_lift[i] = 0;
            }
            app.perf.dead[i] = app.draft_dead.clamp(0, 200);
        }
    }
    app.recompute_health();
    app.mark_perf_dirty(260);
}

fn show_card_rappy_snappy(app: &mut App, ui: &mut egui::Ui) {
    theme::card_full(ui, |ui| {
        let Some(idx) = app
            .profiles
            .profiles
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(&app.selected_profile_name))
        else {
            ui.label("Rappy Snappy için soldan/üstten bir profil seçin.");
            return;
        };
        let mut enabled = app.profiles.profiles[idx].rappy_snappy.enabled;
        let mut pairs = app.profiles.profiles[idx].rappy_snappy.pairs.clone();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                theme::eyebrow(ui, "DERİNLİK KARŞILAŞTIRMALI ÖNCELİK");
                ui.label(RichText::new("Rappy Snappy (CS2 & FACEIT Yasal)").size(15.5).strong().color(TEXT1));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                help::help_badge(ui, &HELP_RAPPY_SNAPPY);
                if widgets::toggle_switch(ui, &mut enabled, GREEN) {
                    app.profiles.profiles[idx].rappy_snappy.enabled = enabled;
                    let _ = app.profiles.save(&app.paths);
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            theme::pill(ui, "Null-Bind Yok · %100 Yasal", GREEN, theme::GREEN_SOFT);
            let ad_active = pairs.contains(&(9, 21));
            if theme::chip(ui, "CS2 (A / D)", ad_active, CYAN).clicked() {
                if ad_active {
                    pairs.retain(|&p| p != (9, 21));
                } else {
                    pairs.push((9, 21));
                }
                app.profiles.profiles[idx].rappy_snappy.pairs = pairs.clone();
                let _ = app.profiles.save(&app.paths);
            }
            let ko_active = pairs.contains(&(19, 25));
            if theme::chip(ui, "KO (3 / 4 Ok)", ko_active, YELLOW).clicked() {
                if ko_active {
                    pairs.retain(|&p| p != (19, 25));
                } else {
                    pairs.push((19, 25));
                }
                app.profiles.profiles[idx].rappy_snappy.pairs = pairs.clone();
                let _ = app.profiles.save(&app.paths);
            }
        });
        ui.add_space(6.0);
        for st in &app.rappy_states {
            let la = app.keymap.label_for(Some(st.key_a));
            let lb = app.keymap.label_for(Some(st.key_b));
            let win_lbl = st
                .winner
                .map(|w| app.keymap.label_for(Some(w)))
                .unwrap_or_else(|| "—".into());
            ui.label(
                RichText::new(format!(
                    "{la}: {:.2}mm  vs  {lb}: {:.2}mm  →  Öncelik: {win_lbl}",
                    st.depth_a as f32 / 100.0,
                    st.depth_b as f32 / 100.0
                ))
                .monospace()
                .size(11.5)
                .color(if st.winner.is_some() { GREEN } else { TEXT2 }),
            );
        }
        help::inline_status(ui, app.settings.guide_mode, enabled, &HELP_RAPPY_SNAPPY);
    });
}
