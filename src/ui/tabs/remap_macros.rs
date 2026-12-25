//! Remap tab (Wootility v5): On-board Normal & Fn layer key remapping,
//! 65% F1-F12 presets, and optional on-board flash macro slots (1-8).

use egui::{ComboBox, ProgressBar, RichText};

use crate::config::profile::{
    del_pgup_pgdn_f1_f3_actions, fn_f1_f8_actions, productivity_fn_actions, MacroDef, MacroEvent,
    PlayMode, RemapAction,
};
use crate::config::MATRIX_SIZE;
use crate::ui::app::{App, JobReply, PendingJob, RemapKind, RemapSubTab};
use crate::ui::help::{self, HELP_OSL_LOCK};
use crate::ui::keyboard_view::{self, DeckMode, KeyboardState};
use crate::ui::theme::{self, CYAN, GREEN, PURPLE, RED, TEXT1, TEXT2, TEXT3, YELLOW};
use crate::ui::widgets;

const F1_F12_HIDS: [(u8, &str); 12] = [
    (58, "F1"),
    (59, "F2"),
    (60, "F3"),
    (61, "F4"),
    (62, "F5"),
    (63, "F6"),
    (64, "F7"),
    (65, "F8"),
    (66, "F9"),
    (67, "F10"),
    (68, "F11"),
    (69, "F12"),
];

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        if theme::chip(
            ui,
            "⌨ Katman & Sürükle-Bırak",
            app.remap_subtab == RemapSubTab::LayerAndPalette,
            YELLOW,
        )
        .clicked()
        {
            app.remap_subtab = RemapSubTab::LayerAndPalette;
        }
        if theme::chip(
            ui,
            "⚡ DKS & Mod-Tap",
            app.remap_subtab == RemapSubTab::DksAndModTap,
            CYAN,
        )
        .clicked()
        {
            app.remap_subtab = RemapSubTab::DksAndModTap;
        }
        if theme::chip(
            ui,
            "🎛 On-Board Makro (1–8)",
            app.remap_subtab == RemapSubTab::HardwareMacros,
            PURPLE,
        )
        .clicked()
        {
            app.remap_subtab = RemapSubTab::HardwareMacros;
        }
    });
    ui.add_space(6.0);

    // Centered keyboard with active layer indicator & side selection telemetry panel
    theme::hero_card_full(ui, PURPLE, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Donanım Tuş Matrisi").size(15.5).strong().color(TEXT1));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                widgets::segmented(
                    ui,
                    &mut app.macro_editor.remap_layer_fn,
                    &[(false, "Normal Katman"), (true, "Fn Katmanı")],
                    PURPLE,
                );
                theme::pill(ui, "Saf Donanım · Hook Yok", GREEN, theme::GREEN_SOFT);
            });
        });
        ui.add_space(6.0);
        let risky = app.health.risky_indices();
        let pending = app.cached_dirty_keys.clone();
        let show_ko_badges = app.is_knight_online_active();
        let keycap_palette = app.active_keycap_palette();
        let deck_avail = ui.available_width();
        let show_side = deck_avail >= 1020.0;
        let side_w = (deck_avail * 0.24).clamp(260.0, 320.0);
        let side_gap = 12.0_f32;
        let kbd_w = if show_side {
            (deck_avail - side_w - side_gap).max(560.0)
        } else {
            deck_avail
        };

        let mut resp = keyboard_view::KeyboardResponse::default();
        ui.horizontal_top(|ui| {
            if show_side {
                ui.allocate_ui_with_layout(
                    egui::vec2(side_w, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        theme::subcard_full(ui, |ui| {
                            theme::eyebrow(ui, "KATMAN & TUŞ BİLGİSİ");
                            if let Some(first) = app.selection.sorted().first().copied() {
                                let norm = app.keymap_actions.get(first as usize).copied().unwrap_or([0; 4]);
                                let fn_r = app.fn_actions.get(first as usize).copied().unwrap_or([0; 4]);
                                ui.label(
                                    RichText::new(format!("Seçili: {} (#{first})", app.keymap.label_for(Some(first))))
                                        .size(14.5)
                                        .strong()
                                        .color(YELLOW),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("Normal: {}", RemapAction::from_four(norm).describe()))
                                        .small()
                                        .color(CYAN),
                                );
                                ui.label(
                                    RichText::new(format!("Fn+   : {}", RemapAction::from_four(fn_r).describe()))
                                        .small()
                                        .color(PURPLE),
                                );
                            } else {
                                ui.label(RichText::new("Klavyeden bir tuş seçin").size(13.0).strong().color(TEXT1));
                                ui.label(
                                    RichText::new("Sağdaki paletten istediğiniz F1–F12 veya medya tuşunu doğrudan klavye üzerine sürükleyip bırakabilirsiniz.")
                                        .small()
                                        .color(TEXT2),
                                );
                            }
                            ui.add_space(6.0);
                            theme::pill(
                                ui,
                                if app.macro_editor.remap_layer_fn {
                                    "Aktif Görünüm: Fn Katmanı"
                                } else {
                                    "Aktif Görünüm: Normal Katman"
                                },
                                if app.macro_editor.remap_layer_fn { PURPLE } else { CYAN },
                                if app.macro_editor.remap_layer_fn { theme::PURPLE_SOFT } else { theme::CYAN_SOFT },
                            );
                        });
                    },
                );
                ui.add_space(side_gap);
            }
            ui.allocate_ui_with_layout(
                egui::vec2(kbd_w, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    resp = keyboard_view::show(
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
                            scan_focus: None,
                            brush_mode: false,
                            mode: DeckMode::Remap {
                                fn_layer: app.macro_editor.remap_layer_fn,
                            },
                            live_active: app.live_active || app.focus_live_running,
                            compact: true,
                            show_ko_badges,
                        },
                    );
                },
            );
        });
        if let Some((drag_label, drag_action)) = app.drag_palette.clone() {
            if !ui.input(|i| i.pointer.primary_down()) {
                if let Some(target_idx) = resp.hovered {
                    if target_idx != app.keymap.fn_index() {
                        let four = drag_action.to_four();
                        apply_remap_batch(
                            app,
                            vec![(target_idx, four)],
                            app.macro_editor.remap_layer_fn,
                            &format!("Drop {drag_label} -> #{target_idx}"),
                        );
                        app.push_toast(
                            format!(
                                "Sürükle-Bırak: {} → {}",
                                drag_label,
                                app.keymap.label_for(Some(target_idx))
                            ),
                            false,
                        );
                    }
                }
                app.drag_palette = None;
            }
        }
        if resp.clicked.is_some() {
            if let Some(first) = app.selection.sorted().first().copied() {
                let row = if app.macro_editor.remap_layer_fn {
                    app.fn_actions.get(first as usize).copied().unwrap_or([0; 4])
                } else {
                    app.keymap_actions.get(first as usize).copied().unwrap_or([0; 4])
                };
                match RemapAction::from_four(row) {
                    RemapAction::Key(h) => {
                        app.macro_editor.remap_kind = RemapKind::Key;
                        app.macro_editor.remap_hid = h;
                    }
                    RemapAction::Media(m) => {
                        app.macro_editor.remap_kind = RemapKind::Media;
                        app.macro_editor.remap_media = m;
                    }
                    RemapAction::Macro { slot, play } => {
                        app.macro_editor.remap_kind = RemapKind::Macro;
                        app.macro_editor.remap_macro_slot = slot;
                        app.macro_editor.remap_macro_play = play;
                    }
                    RemapAction::Disabled | RemapAction::Raw(_) => {
                        app.macro_editor.remap_kind = RemapKind::Disabled;
                    }
                }
            }
        }
    });

    ui.add_space(10.0);
    let total_w = ui.available_width();
    let gap = 12.0_f32;
    let half_w = ((total_w - gap) * 0.5).max(320.0);

    match app.remap_subtab {
        RemapSubTab::LayerAndPalette => {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    show_binding_card(app, ui);
                    ui.add_space(8.0);
                    show_presets_card(app, ui);
                });
                ui.add_space(gap);
                ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    show_dnd_palette(app, ui);
                    ui.add_space(8.0);
                    show_osl_lock_card(app, ui);
                });
            });
        }
        RemapSubTab::DksAndModTap => {
            show_dks_modtap_card(app, ui);
        }
        RemapSubTab::HardwareMacros => {
            show_onboard_macro_card(app, ui);
        }
    }

    // Ghost badge while dragging a palette item onto the keyboard
    if let Some((drag_label, _)) = &app.drag_palette {
        if let Some(pos) = ui.ctx().pointer_latest_pos() {
            egui::Area::new(egui::Id::new("dnd_ghost"))
                .fixed_pos(pos + egui::vec2(12.0, -14.0))
                .interactable(false)
                .show(ui.ctx(), |ui| {
                    theme::pill(ui, &format!("⇄ {drag_label}"), YELLOW, theme::YELLOW_SOFT);
                });
        }
    }
}

fn show_binding_card(app: &mut App, ui: &mut egui::Ui) {
    theme::card_full(ui, |ui| {
        let sel = app.selection.sorted();
        let fn_idx = app.keymap.fn_index();
        let editable: Vec<u8> = sel.into_iter().filter(|&i| i != fn_idx).collect();

        theme::eyebrow(
            ui,
            if app.macro_editor.remap_layer_fn {
                "FN KATMANI ATAMA"
            } else {
                "NORMAL KATMAN ATAMA"
            },
        );
        ui.label(RichText::new("Seçili Tuş Ataması").size(15.5).strong().color(TEXT1));
        ui.add_space(6.0);

        if let Some(first) = editable.first().copied() {
            let row = if app.macro_editor.remap_layer_fn {
                app.fn_actions.get(first as usize).copied().unwrap_or([0; 4])
            } else {
                app.keymap_actions.get(first as usize).copied().unwrap_or([0; 4])
            };
            theme::pill(
                ui,
                &format!("{}: {}", app.keymap.label_for(Some(first)), RemapAction::from_four(row).describe()),
                CYAN,
                theme::CYAN_SOFT,
            );
        } else {
            ui.label(RichText::new(format!("Tuş seçin (Fn #{fn_idx} korumalı).")).small().color(TEXT3));
        }

        ui.add_space(8.0);
        widgets::segmented(
            ui,
            &mut app.macro_editor.remap_kind,
            &[
                (RemapKind::Key, "Tuş / F"),
                (RemapKind::Media, "Medya"),
                (RemapKind::Macro, "HW Makro"),
                (RemapKind::Disabled, "Kapat"),
            ],
            YELLOW,
        );
        ui.add_space(8.0);

        match app.macro_editor.remap_kind {
            RemapKind::Key => {
                ui.horizontal(|ui| {
                    ComboBox::from_id_salt("remap_fkey_pick")
                        .width(160.0)
                        .selected_text(hid_name(app, app.macro_editor.remap_hid))
                        .show_ui(ui, |ui| {
                            for (hid, name) in F1_F12_HIDS {
                                ui.selectable_value(&mut app.macro_editor.remap_hid, hid, format!("{name} (HID {hid})"));
                            }
                            for k in &app.keymap.keys {
                                if k.hid > 0 {
                                    ui.selectable_value(&mut app.macro_editor.remap_hid, k.hid, format!("{} (HID {})", k.label, k.hid));
                                }
                            }
                        });
                    ui.add(egui::DragValue::new(&mut app.macro_editor.remap_hid).range(4..=231));
                });
            }
            RemapKind::Media => {
                ComboBox::from_id_salt("media_usage")
                    .selected_text(format!("Medya {}", app.macro_editor.remap_media))
                    .show_ui(ui, |ui| {
                        for (code, name) in [
                            (205u8, "Play/Pause (205)"),
                            (181, "Next (181)"),
                            (182, "Prev (182)"),
                            (226, "Mute (226)"),
                            (233, "Vol+ (233)"),
                            (234, "Vol- (234)"),
                        ] {
                            ui.selectable_value(&mut app.macro_editor.remap_media, code, name);
                        }
                    });
            }
            RemapKind::Macro => {
                ui.horizontal(|ui| {
                    ComboBox::from_id_salt("remap_slot")
                        .selected_text(format!("Slot {}", app.macro_editor.remap_macro_slot + 1))
                        .show_ui(ui, |ui| {
                            for s in 0..8u8 {
                                ui.selectable_value(&mut app.macro_editor.remap_macro_slot, s, format!("Slot {}", s + 1));
                            }
                        });
                    ComboBox::from_id_salt("remap_play")
                        .selected_text(app.macro_editor.remap_macro_play.label())
                        .show_ui(ui, |ui| {
                            for m in [PlayMode::Once, PlayMode::Toggle, PlayMode::Hold] {
                                ui.selectable_value(&mut app.macro_editor.remap_macro_play, m, m.label());
                            }
                        });
                });
            }
            RemapKind::Disabled => {
                ui.label(RichText::new("Seçili tuş devre dışı bırakılacak.").small().color(RED));
            }
        }

        ui.add_space(10.0);
        ui.add_enabled_ui(!editable.is_empty(), |ui| {
            ui.horizontal(|ui| {
                if theme::primary_yellow_button(ui, "Klavyeye Yaz").clicked() {
                    let action = match app.macro_editor.remap_kind {
                        RemapKind::Key => RemapAction::Key(app.macro_editor.remap_hid),
                        RemapKind::Media => RemapAction::Media(app.macro_editor.remap_media),
                        RemapKind::Macro => RemapAction::Macro {
                            slot: app.macro_editor.remap_macro_slot,
                            play: app.macro_editor.remap_macro_play,
                        },
                        RemapKind::Disabled => RemapAction::Disabled,
                    };
                    let four = action.to_four();
                    let batch = editable.iter().map(|&idx| (idx, four)).collect();
                    apply_remap_batch(app, batch, app.macro_editor.remap_layer_fn, "Write key remap");
                }
                if theme::ghost_button(ui, "Varsayılana Dön").clicked() {
                    let batch = editable
                        .iter()
                        .map(|&idx| (idx, RemapAction::Key(app.keymap.hid_for(idx)).to_four()))
                        .collect();
                    apply_remap_batch(app, batch, app.macro_editor.remap_layer_fn, "Reset key remap");
                }
            });
        });
    });
}

fn show_presets_card(app: &mut App, ui: &mut egui::Ui) {
    theme::card_full(ui, |ui| {
        theme::eyebrow(ui, "%65 DÜZEN HAZIR F-TUŞU ŞABLONLARI");
        ui.label(RichText::new("Kalıcı Donanım Katmanı").size(15.5).strong().color(TEXT1));
        ui.label(
            RichText::new("Ayarlar doğrudan klavye belleğine yazılır; arka plan yazılımı gerektirmez.")
                .small()
                .color(TEXT2),
        );
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            if theme::primary_yellow_button(ui, "Masaüstü Productivity Şablonunu Yükle").clicked() {
                app.macro_editor.remap_layer_fn = true;
                apply_remap_batch(
                    app,
                    productivity_fn_actions(),
                    true,
                    "Write Productivity Fn Layer",
                );
                app.push_toast("Productivity Fn katmanı klavyeye yazılıyor (WASD Oklar, Q/E/M Ses, Space Medya, F1-F12)", false);
            }
            if theme::ghost_button(ui, "Fn + 1..8 → F1..F8 (Knight Online)").clicked() {
                app.macro_editor.remap_layer_fn = true;
                apply_remap_batch(app, fn_f1_f8_actions(), true, "Write Fn + 1..8 -> F1..F8");
            }
            if theme::ghost_button(ui, "Fn + 1..= → F1..F12").clicked() {
                let batch = [
                    (7u8, 58u8),
                    (13, 59),
                    (19, 60),
                    (25, 61),
                    (31, 62),
                    (37, 63),
                    (43, 64),
                    (49, 65),
                    (55, 66),
                    (61, 67),
                    (67, 68),
                    (73, 69),
                ]
                .iter()
                .map(|&(idx, hid)| (idx, RemapAction::Key(hid).to_four()))
                .collect();
                apply_remap_batch(app, batch, true, "Write Fn + 1..= -> F1..F12");
            }
            if theme::ghost_button(ui, "Del/PgUp/PgDn → F1..F3").clicked() {
                apply_remap_batch(app, del_pgup_pgdn_f1_f3_actions(), false, "Write Del/PgUp/PgDn -> F1..F3");
            }
            if theme::ghost_button(ui, "Geri Al").clicked() {
                let batch = vec![
                    (86u8, RemapAction::Key(76).to_four()),
                    (87u8, RemapAction::Key(75).to_four()),
                    (88u8, RemapAction::Key(78).to_four()),
                ];
                apply_remap_batch(app, batch, false, "Restore Del/PgUp/PgDn");
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new("Productivity: Fn+WASD Oklar · Fn+Q/E/M Ses · Fn+Space/[/] Medya · Fn+BS Del · Fn+P PrtSc · Fn+1..= F1..F12")
                .small()
                .color(TEXT3),
        );
    });
}

fn show_osl_lock_card(app: &mut App, ui: &mut egui::Ui) {
    theme::card_full(ui, |ui| {
        let prof_idx = app
            .profiles
            .profiles
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(&app.selected_profile_name));
        if let Some(pi) = prof_idx {
            let mut osl = app.profiles.profiles[pi].layer_behavior.oneshot_fn;
            let mut lock_en = app.profiles.profiles[pi].layer_behavior.layer_lock_enabled;
            let mut sc = app.profiles.profiles[pi].layer_behavior.lock_shortcut_idx;
            let mut save_prof = false;

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    theme::eyebrow(ui, "TEK EL & KATMAN KİLİDİ");
                    ui.label(RichText::new("One-Shot Layer (OSL) & Katman Kilidi").size(15.5).strong().color(TEXT1));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    help::help_badge(ui, &HELP_OSL_LOCK);
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("One-Shot Fn (Tek dokunuşta 1 üst tuş)").size(12.0).color(TEXT2));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::toggle_switch(ui, &mut osl, CYAN) {
                        app.profiles.profiles[pi].layer_behavior.oneshot_fn = osl;
                        save_prof = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Katman Kilidi (1–8 ↔ F1–F8 kalıcı kilit)").size(12.0).color(TEXT2));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::toggle_switch(ui, &mut lock_en, PURPLE) {
                        app.profiles.profiles[pi].layer_behavior.layer_lock_enabled = lock_en;
                        save_prof = true;
                    }
                });
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Kilit Kısayolu:").small().color(TEXT3));
                ComboBox::from_id_salt("osl_lock_sc")
                    .width(120.0)
                    .selected_text(format!("Fn + {}", app.keymap.label_for(Some(sc))))
                    .show_ui(ui, |ui| {
                        for (idx, lbl) in [(3u8, "Caps"), (41, "Space"), (76, "RShift"), (2, "Tab")] {
                            if ui.selectable_value(&mut sc, idx, format!("Fn + {lbl}")).clicked() {
                                app.profiles.profiles[pi].layer_behavior.lock_shortcut_idx = sc;
                                save_prof = true;
                            }
                        }
                    });
                if theme::chip(
                    ui,
                    if app.layer_locked { "Fn KİLİTLİ (Aç)" } else { "Şimdi Kilitle" },
                    app.layer_locked,
                    PURPLE,
                )
                .clicked()
                {
                    app.toggle_layer_lock();
                }
                if app.osl_armed {
                    theme::pill(ui, "OSL HAZIR", CYAN, theme::CYAN_SOFT);
                }
            });
            if save_prof {
                let _ = app.profiles.save(&app.paths);
            }
            help::inline_status(ui, app.settings.guide_mode, osl || app.layer_locked, &HELP_OSL_LOCK);
        }
    });
}

fn show_onboard_macro_card(app: &mut App, ui: &mut egui::Ui) {
    theme::card_full(ui, |ui| {
        theme::eyebrow(ui, "OPSİYONEL ON-BOARD MAKRO (SLOT 1–8)");
        ui.label(RichText::new("Klavye İçi Makro Belleği").size(15.5).strong().color(TEXT1));
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ComboBox::from_id_salt("hw_macro_slot")
                .selected_text(format!("Slot {}", app.macro_editor.hardware_slot + 1))
                .show_ui(ui, |ui| {
                    for s in 0..8u8 {
                        ui.selectable_value(&mut app.macro_editor.hardware_slot, s, format!("Slot {}", s + 1));
                    }
                });
            if theme::ghost_button(ui, "Slot Oku").clicked() {
                let slot = app.macro_editor.hardware_slot;
                if let Some(rx) = app.hid.read_macro(slot) {
                    app.pending.push(PendingJob {
                        label: format!("Read HW macro {}", slot + 1),
                        reply: JobReply::MacroRead(slot, rx),
                    });
                }
            }
        });

        let slot = app.macro_editor.hardware_slot as usize;
        if let Some(def) = app.hw_macros.get_mut(slot) {
            ui.add_space(6.0);
            let bytes = def.encoded_len();
            ui.add(
                ProgressBar::new((bytes as f32 / 250.0).clamp(0.0, 1.0))
                    .text(format!("{bytes}/250 byte ({} adım)", def.events.len())),
            );
            ui.horizontal(|ui| {
                ui.label("Tekrar:");
                ui.add(egui::DragValue::new(&mut def.repeat).range(1..=999));
                if theme::chip(ui, "+ Adım", false, CYAN).clicked() {
                    def.events.push(MacroEvent::default());
                }
            });
            let per_page = 5usize;
            let total_pages = def.events.len().max(1).div_ceil(per_page);
            if app.macro_page >= total_pages {
                app.macro_page = total_pages.saturating_sub(1);
            }
            let start = app.macro_page * per_page;
            let end = (start + per_page).min(def.events.len());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Sayfa {} / {}", app.macro_page + 1, total_pages)).small().color(TEXT2));
                if total_pages > 1 {
                    if theme::ghost_button(ui, "◀").clicked() && app.macro_page > 0 {
                        app.macro_page -= 1;
                    }
                    if theme::ghost_button(ui, "▶").clicked() && app.macro_page + 1 < total_pages {
                        app.macro_page += 1;
                    }
                }
            });
            let mut remove_ev = None;
            for ei in start..end {
                if let Some(ev) = def.events.get_mut(ei) {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("#{}", ei + 1)).monospace().color(TEXT3));
                        ui.add(egui::DragValue::new(&mut ev.hid).range(4..=244));
                        let ev_label = if ev.down { "Down" } else { "Up" };
                        ui.checkbox(&mut ev.down, ev_label);
                        ui.add(egui::DragValue::new(&mut ev.delay_ms).range(1..=60000).suffix("ms"));
                        if ui.small_button("✕").clicked() {
                            remove_ev = Some(ei);
                        }
                    });
                }
            }
            if let Some(ei) = remove_ev {
                def.events.remove(ei);
            }
            ui.add_space(6.0);
            let mut flash_def: Option<MacroDef> = None;
            if theme::primary_yellow_button(ui, "Slota Yaz (Flash)").clicked() {
                let mut copy = def.clone();
                copy.slot = Some(slot as u8);
                flash_def = Some(copy);
            }
            if let Some(copy) = flash_def {
                match copy.validate() {
                    Ok(()) => {
                        if let Some(rx) = app.hid.write_macro(slot as u8, copy) {
                            app.pending.push(PendingJob {
                                label: format!("Write HW macro {}", slot + 1),
                                reply: JobReply::MacroWrite(slot as u8, rx),
                            });
                        }
                    }
                    Err(e) => app.push_toast(e, true),
                }
            }
        }
    });
}

fn apply_remap_batch(app: &mut App, batch: Vec<(u8, [u8; 4])>, fn_layer: bool, label: &str) {
    let fn_idx = app.keymap.fn_index();
    let filtered: Vec<(u8, [u8; 4])> = batch.into_iter().filter(|(idx, _)| *idx != fn_idx).collect();
    for &(idx, four) in &filtered {
        let i = idx as usize;
        if i < MATRIX_SIZE {
            if fn_layer {
                app.fn_actions[i] = four;
            } else {
                app.keymap_actions[i] = four;
            }
        }
    }
    if let Some(rx) = app.hid.write_key_actions(app.hw_profile, filtered, fn_layer) {
        app.pending.push(PendingJob {
            label: label.into(),
            reply: JobReply::KeyActionsWrite(rx),
        });
    }
}

fn show_dnd_palette(app: &mut App, ui: &mut egui::Ui) {
    type PaletteCategory<'a> = (&'a str, egui::Color32, &'a [(&'a str, RemapAction)]);
    theme::card_full(ui, |ui| {
        theme::eyebrow(ui, "SÜRÜKLE-BIRAK TUŞ PALETİ (ÜSTTEKİ KLAVYE TUŞUNUN ÜZERİNE BIRAKIN)");
        let categories: [PaletteCategory<'_>; 5] = [
            (
                "KO Özel",
                YELLOW,
                &[
                    ("F1 (Skill)", RemapAction::Key(58)),
                    ("F2", RemapAction::Key(59)),
                    ("F3", RemapAction::Key(60)),
                    ("R (Atak)", RemapAction::Key(21)),
                    ("Z (Hedef)", RemapAction::Key(29)),
                    ("Pasif (Kilit)", RemapAction::Disabled),
                ],
            ),
            (
                "F1–F12",
                PURPLE,
                &[
                    ("F1", RemapAction::Key(58)),
                    ("F2", RemapAction::Key(59)),
                    ("F3", RemapAction::Key(60)),
                    ("F4", RemapAction::Key(61)),
                    ("F5", RemapAction::Key(62)),
                    ("F6", RemapAction::Key(63)),
                    ("F7", RemapAction::Key(64)),
                    ("F8", RemapAction::Key(65)),
                    ("F9", RemapAction::Key(66)),
                    ("F10", RemapAction::Key(67)),
                    ("F11", RemapAction::Key(68)),
                    ("F12", RemapAction::Key(69)),
                ],
            ),
            (
                "Navigasyon",
                CYAN,
                &[
                    ("Esc", RemapAction::Key(41)),
                    ("Ins", RemapAction::Key(73)),
                    ("Del", RemapAction::Key(76)),
                    ("Home", RemapAction::Key(74)),
                    ("End", RemapAction::Key(77)),
                    ("PgUp", RemapAction::Key(75)),
                    ("PgDn", RemapAction::Key(78)),
                ],
            ),
            (
                "Medya",
                GREEN,
                &[
                    ("Play/Pause", RemapAction::Media(205)),
                    ("Sonraki", RemapAction::Media(181)),
                    ("Önceki", RemapAction::Media(182)),
                    ("Sessiz", RemapAction::Media(226)),
                    ("Ses +", RemapAction::Media(233)),
                    ("Ses -", RemapAction::Media(234)),
                ],
            ),
            (
                "Temel",
                TEXT2,
                &[
                    ("Enter", RemapAction::Key(40)),
                    ("Space", RemapAction::Key(44)),
                    ("Tab", RemapAction::Key(43)),
                    ("Backsp", RemapAction::Key(42)),
                    ("LShift", RemapAction::Key(225)),
                    ("LCtrl", RemapAction::Key(224)),
                ],
            ),
        ];

        for (cat, col, items) in categories {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(cat).size(11.0).strong().color(col));
                for &(lbl, ref act) in items {
                    let resp = ui.add(
                        egui::Button::new(RichText::new(lbl).size(11.5).strong().color(TEXT1))
                            .fill(theme::WELL)
                            .stroke(egui::Stroke::new(1.0_f32, col.gamma_multiply(0.45)))
                            .corner_radius(egui::CornerRadius::same(6))
                            .sense(egui::Sense::click_and_drag()),
                    );
                    if resp.drag_started() {
                        app.drag_palette = Some((lbl.to_string(), act.clone()));
                    } else if resp.clicked() {
                        match act {
                            RemapAction::Key(h) => {
                                app.macro_editor.remap_kind = RemapKind::Key;
                                app.macro_editor.remap_hid = *h;
                            }
                            RemapAction::Media(m) => {
                                app.macro_editor.remap_kind = RemapKind::Media;
                                app.macro_editor.remap_media = *m;
                            }
                            RemapAction::Disabled => {
                                app.macro_editor.remap_kind = RemapKind::Disabled;
                            }
                            _ => {}
                        }
                    }
                }
            });
            ui.add_space(4.0);
        }
    });
}

fn show_dks_modtap_card(app: &mut App, ui: &mut egui::Ui) {
    let total_w = ui.available_width();
    let gap = 12.0_f32;
    let half_w = ((total_w - gap) * 0.5).max(320.0);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            theme::card_full(ui, |ui| {
                theme::eyebrow(ui, "DKS · DİNAMİK ÇİFT TETİKLEME");
                ui.label(RichText::new("Yarım & Tam Basış Aksiyonu").size(15.5).strong().color(TEXT1));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Hedef Tuş:").small().color(TEXT2));
                    ui.label(RichText::new(app.keymap.label_for(Some(app.dks_draft.key_idx))).strong().color(YELLOW));
                    if let Some(first) = app.selection.sorted().first().copied() {
                        if theme::chip(ui, "Seçili Tuşu Al", false, YELLOW).clicked() {
                            app.dks_draft.key_idx = first;
                            app.modtap_draft.key_idx = first;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Yarım Basış (0.01 mm):");
                    ui.add(egui::DragValue::new(&mut app.dks_draft.half_mm).range(20..=200));
                    ui.label("HID:");
                    ui.add(egui::DragValue::new(&mut app.dks_draft.half_hid).range(4..=231));
                });
                ui.horizontal(|ui| {
                    ui.label("Tam Basış (0.01 mm)  :");
                    ui.add(egui::DragValue::new(&mut app.dks_draft.full_mm).range(150..=350));
                    ui.label("HID:");
                    ui.add(egui::DragValue::new(&mut app.dks_draft.full_hid).range(4..=231));
                });
            });
        });
        ui.add_space(gap);
        ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            theme::card_full(ui, |ui| {
                theme::eyebrow(ui, "MOD-TAP · DOKUNUŞ / BASILI TUTMA");
                ui.label(RichText::new("Kısa Dokunuş & Uzun Basış").size(15.5).strong().color(TEXT1));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Süre Eşiği:").small().color(TEXT2));
                    ui.add(egui::DragValue::new(&mut app.modtap_draft.threshold_ms).range(60..=400).suffix("ms"));
                    ui.label("Tap HID:");
                    ui.add(egui::DragValue::new(&mut app.modtap_draft.tap_hid).range(4..=231));
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("RY5088 V303 donanım DKS/Mod-Tap paketleri profile kaydedilir; Normal/Fn remap flash belleğe yazılır.")
                        .small()
                        .color(TEXT3),
                );
                ui.add_space(6.0);
                if theme::primary_yellow_button(ui, "DKS & Mod-Tap Aktif Profile Kaydet").clicked() {
                    if let Some(prof) = app.profiles.find_mut(&app.selected_profile_name) {
                        prof.dks_bindings = vec![app.dks_draft.clone()];
                        prof.mod_tap_bindings = vec![app.modtap_draft.clone()];
                        let _ = app.profiles.save(&app.paths);
                        app.push_toast("DKS & Mod-Tap aktif profile kaydedildi", false);
                    }
                }
            });
        });
    });
}

fn hid_name(app: &App, hid: u8) -> String {
    if let Some((_, name)) = F1_F12_HIDS.iter().find(|&&(h, _)| h == hid) {
        return format!("{name} (HID {hid})");
    }
    if let Some(k) = app.keymap.keys.iter().find(|k| k.hid == hid) {
        return format!("{} (HID {hid})", k.label);
    }
    format!("HID {hid}")
}
