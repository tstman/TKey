//! Game Profiles tab (Wootility v5): profile selector cards, CS2/Knight Online/Desktop
//! presets, passive foreground `.exe` auto-switching, and profile editor.

use egui::{CornerRadius, Margin, RichText, Stroke};

use crate::config::profile::{del_pgup_pgdn_f1_f3_actions, GameProfile, POLL_RATES};
use crate::config::share_code::{decode_profile_share_code, encode_profile_share_code};
use crate::config::MATRIX_SIZE;
use crate::ui::app::{App, JobReply, PendingJob, ProfileSubTab};
use crate::ui::help::{self, HELP_CYCLE_FLASH, HELP_SHARE_CODE};
use crate::ui::keyboard_view::{self, DeckMode, KeyboardState};
use crate::ui::theme::{self, CYAN, GREEN, PURPLE, SURFACE_BORDER, TEXT1, TEXT2, TEXT3, WELL, YELLOW};
use crate::ui::widgets;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        if theme::chip(
            ui,
            "🎮 Profiller & Otomatik Geçiş",
            app.profile_subtab == ProfileSubTab::ProfilesAndAuto,
            YELLOW,
        )
        .clicked()
        {
            app.profile_subtab = ProfileSubTab::ProfilesAndAuto;
        }
        if theme::chip(
            ui,
            "🔗 Paylaşım Kodu & Kısayol Döngüsü",
            app.profile_subtab == ProfileSubTab::ShareAndCycle,
            CYAN,
        )
        .clicked()
        {
            app.profile_subtab = ProfileSubTab::ShareAndCycle;
        }
    });
    ui.add_space(6.0);

    let total_w = ui.available_width();
    let list_w = (total_w * 0.25).clamp(310.0, 370.0);
    let gap = 12.0_f32;
    let detail_w = (total_w - list_w - gap).max(460.0);

    ui.horizontal_top(|ui| {
        // Left profile card stack
        ui.allocate_ui_with_layout(egui::vec2(list_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            theme::card_full(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::eyebrow(ui, "OYUN PROFİLLERİ");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        widgets::segmented(
                            ui,
                            &mut app.settings.auto_enabled,
                            &[(false, "Manuel"), (true, "Otomatik")],
                            YELLOW,
                        );
                    });
                });
                ui.add_space(8.0);
                let names = app.profiles.names();
                let card_inner_w = (list_w - 58.0).max(200.0);
                for name in names {
                    if let Some(p) = app.profiles.find(&name).cloned() {
                        let selected = app.selected_profile_name.eq_ignore_ascii_case(&p.name);
                        let is_loaded = app.hw_loaded_profile_name.eq_ignore_ascii_case(&p.name);
                        let border = if selected {
                            YELLOW
                        } else if is_loaded {
                            CYAN.gamma_multiply(0.55)
                        } else {
                            SURFACE_BORDER
                        };
                        let fill = if selected { theme::YELLOW_SOFT } else { WELL };
                        let resp = egui::Frame::new()
                            .fill(fill)
                            .stroke(Stroke::new(if selected { 1.5_f32 } else { 1.0_f32 }, border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                ui.set_min_width(card_inner_w);
                                ui.set_max_width(card_inner_w);
                                // Row 1: crisp profile name + active badge if loaded (zero pill collision!)
                                ui.horizontal(|ui| {
                                    let name_col = if selected { YELLOW } else { TEXT1 };
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&p.name).size(13.0).strong().color(name_col),
                                        )
                                        .truncate(),
                                    );
                                });
                                ui.add_space(4.0);
                                // Row 2: truncated exe trigger on left, Hz & Default pills cleanly on right
                                let exe_raw = if p.exe.trim().is_empty() {
                                    "Masaüstü / Fallback"
                                } else {
                                    p.exe.as_str()
                                };
                                let exe_short = if exe_raw.chars().count() > 24 {
                                    let mut s: String = exe_raw.chars().take(23).collect();
                                    s.push('…');
                                    s
                                } else {
                                    exe_raw.to_string()
                                };
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(exe_short).size(10.5).color(TEXT2))
                                        .on_hover_text(exe_raw);
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if p.is_default {
                                            theme::pill(ui, "Varsayılan", GREEN, theme::GREEN_SOFT);
                                        }
                                        if let Some(r) = p.rate {
                                            let col = if r == 8000 { PURPLE } else { CYAN };
                                            let bg = if r == 8000 { theme::PURPLE_SOFT } else { theme::CYAN_SOFT };
                                            theme::pill(ui, &format!("{r} Hz"), col, bg);
                                        }
                                    });
                                });
                            });
                        if resp.response.interact(egui::Sense::click()).clicked() {
                            select_profile(app, &p);
                        }
                        ui.add_space(6.0);
                    }
                }
            });
        });

        ui.add_space(gap);

        // Right profile overview + keyboard preview OR share code & shortcut cycle
        ui.allocate_ui_with_layout(egui::vec2(detail_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            theme::card_full(ui, |ui| {
                let Some(profile) = app.profiles.find(&app.selected_profile_name).cloned() else {
                    ui.label("Soldan bir profil seçin.");
                    return;
                };
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        theme::eyebrow(ui, "SEÇİLİ PROFİL");
                        ui.label(RichText::new(&profile.name).size(17.5).strong().color(TEXT1));
                        if !profile.notes.is_empty() {
                            ui.label(RichText::new(&profile.notes).small().color(TEXT2));
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::primary_yellow_button(ui, "Profili Klavyeye Yaz").clicked() {
                            app.apply_profile_to_keyboard(&profile, true);
                            app.push_toast(format!("{} uygulandı", profile.name), false);
                        }
                        if (profile.exe.eq_ignore_ascii_case("KnightOnLine.exe")
                            || profile.name.to_ascii_lowercase().contains("knight online"))
                            && theme::chip(ui, "Del/PgUp/PgDn → F1..F3", false, PURPLE)
                                .on_hover_text("Sağ navigasyon sütununu kalıcı F1, F2, F3 olarak klavyeye yaz")
                                .clicked()
                        {
                            let batch = del_pgup_pgdn_f1_f3_actions();
                            for &(idx, four) in &batch {
                                if (idx as usize) < MATRIX_SIZE {
                                    app.keymap_actions[idx as usize] = four;
                                }
                            }
                            if let Some(rx) = app.hid.write_key_actions(app.hw_profile, batch, false) {
                                app.pending.push(PendingJob {
                                    label: "Del/PgUp/PgDn -> F1..F3".into(),
                                    reply: JobReply::KeyActionsWrite(rx),
                                });
                            }
                        }
                    });
                });

                if app.profile_subtab == ProfileSubTab::ProfilesAndAuto {
                    if profile.exe.eq_ignore_ascii_case("cs2.exe") || profile.name.eq_ignore_ascii_case("CS2") {
                        ui.add_space(6.0);
                        theme::note_frame(theme::RED_SOFT, theme::RED).show(ui, |ui| {
                            ui.label(
                                RichText::new(
                                    "FACEIT / Valve Uyarısı: CS2 profilinde SOCD (Snap Key) varsayılan olarak KAPALIDIR. \
                                     Yalnızca WASD 0.20 mm + Rapid Trigger + 8000 Hz kullanılır.",
                                )
                                .small()
                                .color(theme::RED),
                            );
                        });
                    }

                    ui.add_space(6.0);
                    let dummy_light = profile.lighting.clone().unwrap_or_else(|| app.light.clone());
                    let risky = app.health.risky_indices();
                    let empty_pending = std::collections::HashSet::new();
                    let is_ko_preview = profile.exe.eq_ignore_ascii_case("KnightOnLine.exe")
                        || profile.name.to_ascii_lowercase().contains("knight online");
                    let keycap_palette = app.active_keycap_palette();
                    let preview_avail = ui.available_width();
                    let show_spec = preview_avail >= 860.0;
                    let spec_w = (preview_avail * 0.27).clamp(240.0, 290.0);
                    let spec_gap = 12.0_f32;
                    let kbd_w = if show_spec {
                        (preview_avail - spec_w - spec_gap).max(520.0)
                    } else {
                        preview_avail
                    };

                    ui.horizontal_top(|ui| {
                        if show_spec {
                            let rt_count = app
                                .cached_keymap_indices
                                .iter()
                                .filter(|&&idx| profile.performance.rt_on(idx as usize))
                                .count();
                            let min_act = app
                                .cached_keymap_indices
                                .iter()
                                .filter_map(|&idx| profile.performance.actuation.get(idx as usize).copied())
                                .min()
                                .unwrap_or(150);
                            ui.allocate_ui_with_layout(
                                egui::vec2(spec_w, 0.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    theme::subcard_full(ui, |ui| {
                                        theme::eyebrow(ui, "PROFİL ÖZETİ");
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("Polling:").small().color(TEXT3));
                                            ui.label(
                                                RichText::new(
                                                    profile
                                                        .rate
                                                        .map(|r| format!("{r} Hz"))
                                                        .unwrap_or_else(|| "Değişmez".into()),
                                                )
                                                .monospace()
                                                .strong()
                                                .color(CYAN),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("En Hızlı Tetik:").small().color(TEXT3));
                                            ui.label(
                                                RichText::new(format!("{:.2} mm", min_act as f32 / 100.0))
                                                    .monospace()
                                                    .strong()
                                                    .color(YELLOW),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("Rapid Trigger:").small().color(TEXT3));
                                            ui.label(
                                                RichText::new(format!("{rt_count} / 67 tuş"))
                                                    .monospace()
                                                    .strong()
                                                    .color(if rt_count > 0 { CYAN } else { TEXT2 }),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("Win-Key Kilidi:").small().color(TEXT3));
                                            ui.label(
                                                RichText::new(if profile.win_lock { "Açık" } else { "Kapalı" })
                                                    .strong()
                                                    .color(if profile.win_lock { PURPLE } else { TEXT2 }),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("Tachyon Modu:").small().color(TEXT3));
                                            ui.label(
                                                RichText::new(if profile.tachyon_mode { "Açık (Statik)" } else { "Kapalı" })
                                                    .strong()
                                                    .color(if profile.tachyon_mode { PURPLE } else { TEXT2 }),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("Fn Katmanı:").small().color(TEXT3));
                                            let fn_txt = if profile.fn_f1_f8 {
                                                "Fn+1..8 → F1..F8"
                                            } else if profile.fn_productivity {
                                                "Productivity"
                                            } else {
                                                "Standart"
                                            };
                                            ui.label(RichText::new(fn_txt).small().strong().color(GREEN));
                                        });
                                    });
                                },
                            );
                            ui.add_space(spec_gap);
                        }

                        ui.allocate_ui_with_layout(
                            egui::vec2(kbd_w, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                let _ = keyboard_view::show(
                                    ui,
                                    KeyboardState {
                                        keymap: &app.keymap,
                                        perf: &profile.performance,
                                        live: &app.live,
                                        colors: &app.colors,
                                        light: &dummy_light,
                                        keymap_actions: &app.keymap_actions,
                                        fn_actions: &app.fn_actions,
                                        selected: &mut app.selection,
                                        drag_origin: &mut app.drag_origin,
                                        risky: &risky,
                                        pending: &empty_pending,
                                        os_pressed: &app.os_pressed,
                                        keycap_palette,
                                        heatmap: None,
                                        preview_colors: None,
                                        reactive_levels: None,
                                        scan_focus: None,
                                        brush_mode: false,
                                        mode: DeckMode::ProfilePreview,
                                        live_active: app.live_active || app.focus_live_running,
                                        compact: true,
                                        show_ko_badges: is_ko_preview,
                                    },
                                );
                            },
                        );
                    });

                    ui.add_space(8.0);
                    theme::subcard_full(ui, |ui| {
                        theme::eyebrow(ui, "PROFİL DÜZENLEYİCİ & OTOMATİK .EXE TETİKLEYİCİ");
                        ui.add_space(6.0);
                        let ed_w = ui.available_width();
                        let field_w = ((ed_w - 110.0) * 0.5).max(160.0);
                        ui.horizontal(|ui| {
                            ui.label("Ad:");
                            ui.add(egui::TextEdit::singleline(&mut app.profile_edit_name).desired_width(field_w));
                            ui.add_space(10.0);
                            ui.label("Exe:");
                            ui.add(egui::TextEdit::singleline(&mut app.profile_edit_exe).desired_width(field_w));
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut app.profile_edit_fn_f1_f8, "Fn + 1..8 → F1..F8 uygula");
                            ui.add_space(10.0);
                            ui.label("Polling:");
                            egui::ComboBox::from_id_salt("prof_rate_pick")
                                .selected_text(
                                    app.profile_edit_rate
                                        .map(|r| format!("{r} Hz"))
                                        .unwrap_or_else(|| "Değiştirme".into()),
                                )
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut app.profile_edit_rate, None, "Değiştirme");
                                    for &r in &POLL_RATES {
                                        ui.selectable_value(&mut app.profile_edit_rate, Some(r), format!("{r} Hz"));
                                    }
                                });
                        });
                        if !app.last_foreground.is_empty() {
                            ui.label(
                                RichText::new(format!("Son ön plan uygulaması: {}", app.last_foreground))
                                    .size(11.0)
                                    .color(TEXT3),
                            );
                        }
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            if theme::primary_yellow_button(ui, "Mevcut Ayarı Kaydet").clicked() {
                                let mut captured = GameProfile::from_state(
                                    app.profile_edit_name.trim().to_string(),
                                    app.profile_edit_exe.trim().to_string(),
                                    app.perf.clone(),
                                    app.light.clone(),
                                    app.profile_edit_rate,
                                );
                                captured.fn_f1_f8 = app.profile_edit_fn_f1_f8;
                                match app.profiles.upsert(captured) {
                                    Ok(()) => {
                                        let _ = app.profiles.save(&app.paths);
                                        app.selected_profile_name = app.profile_edit_name.trim().to_string();
                                        app.push_toast(format!("{:?} kaydedildi", app.selected_profile_name), false);
                                    }
                                    Err(e) => app.push_toast(e, true),
                                }
                            }
                            if theme::ghost_button(ui, "Bilgileri Güncelle").clicked() {
                                let mut edited = profile.clone();
                                edited.name = app.profile_edit_name.trim().to_string();
                                edited.exe = app.profile_edit_exe.trim().to_string();
                                edited.rate = app.profile_edit_rate;
                                edited.fn_f1_f8 = app.profile_edit_fn_f1_f8;
                                match app.profiles.upsert(edited) {
                                    Ok(()) => {
                                        let _ = app.profiles.save(&app.paths);
                                        app.selected_profile_name = app.profile_edit_name.trim().to_string();
                                        app.push_toast("Profil güncellendi", false);
                                    }
                                    Err(e) => app.push_toast(e, true),
                                }
                            }
                            if !profile.is_default && theme::ghost_button(ui, "Varsayılan Yap").clicked() {
                                match app.profiles.pin_default(&profile.name) {
                                    Ok(()) => {
                                        app.settings.default_profile = Some(profile.name.clone());
                                        let _ = app.settings.save(&app.paths);
                                        let _ = app.profiles.save(&app.paths);
                                        app.push_toast(format!("{} varsayılan yapıldı", profile.name), false);
                                    }
                                    Err(e) => app.push_toast(e, true),
                                }
                            }
                            if !profile.is_default && theme::ghost_button(ui, "Sil").clicked() {
                                match app.profiles.remove(&profile.name) {
                                    Ok(()) => {
                                        let _ = app.profiles.save(&app.paths);
                                        if let Some(def) = app.profiles.default_profile().cloned() {
                                            select_profile(app, &def);
                                        }
                                        app.push_toast("Profil silindi", false);
                                    }
                                    Err(e) => app.push_toast(e, true),
                                }
                            }
                        });
                    });
                    return;
                }

                ui.add_space(10.0);
                // Feature 5: Single-line compressed Share Code (KB900L:...)
                theme::subcard_full(ui, |ui| {
                    ui.horizontal(|ui| {
                        theme::eyebrow(ui, "TEK SATIRLIK PROFİL PAYLAŞIM KODU (KB900L:...)");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            help::help_badge(ui, &HELP_SHARE_CODE);
                        });
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if theme::chip(ui, "📋 Paylaşım Kodu Oluştur & Kopyala", false, CYAN).clicked() {
                            match encode_profile_share_code(&profile) {
                                Ok(code) => {
                                    app.share_code_input = code.clone();
                                    ui.ctx().copy_text(code);
                                    app.push_toast(
                                        format!("{} paylaşım kodu panoya kopyalandı", profile.name),
                                        false,
                                    );
                                }
                                Err(e) => app.push_toast(e, true),
                            }
                        }
                        if theme::ghost_button(ui, "📥 Kodu İçe Aktar").clicked() {
                            match decode_profile_share_code(&app.share_code_input) {
                                Ok(mut imported) => {
                                    // Ensure unique name if collision with built-in name
                                    if app.profiles.find(&imported.name).is_some() {
                                        imported.name = format!("{} (İçe Aktarıldı)", imported.name);
                                    }
                                    let imported_name = imported.name.clone();
                                    match app.profiles.upsert(imported) {
                                        Ok(()) => {
                                            let _ = app.profiles.save(&app.paths);
                                            if let Some(saved) = app.profiles.find(&imported_name).cloned() {
                                                select_profile(app, &saved);
                                            }
                                            app.push_toast(format!("Koddan profil yüklendi: {imported_name}"), false);
                                        }
                                        Err(e) => app.push_toast(e, true),
                                    }
                                }
                                Err(e) => app.push_toast(e, true),
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut app.share_code_input)
                            .hint_text("KB900L:... kodunu buraya yapıştırın veya yukarıdan üretin")
                            .desired_width(f32::INFINITY),
                    );
                    help::inline_hint(
                        ui,
                        app.settings.guide_mode,
                        HELP_SHARE_CODE.on_desc,
                        CYAN,
                    );
                });

                ui.add_space(10.0);
                // Feature 7: Alt-Tab'sız Alt-Profil Döngüsü + 0.5 sn RGB Onay Flaşı
                theme::subcard_full(ui, |ui| {
                    ui.horizontal(|ui| {
                        theme::eyebrow(ui, "KISAYOLLA ALT-PROFİL DÖNGÜSÜ & 0.5 SN RGB FLAŞ");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            help::help_badge(ui, &HELP_CYCLE_FLASH);
                            if widgets::toggle_switch(ui, &mut app.settings.cycle_shortcut_enabled, PURPLE) {
                                let _ = app.settings.save(&app.paths);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Geçiş Kısayolu:").small().color(TEXT2));
                        let cur_key = app.settings.cycle_shortcut_key;
                        egui::ComboBox::from_id_salt("cycle_sc_pick")
                            .width(130.0)
                            .selected_text(format!("Fn + {}", app.keymap.label_for(Some(cur_key))))
                            .show_ui(ui, |ui| {
                                for (kidx, klbl) in [(76u8, "RShift"), (80, "\\ (Backslash)"), (85, "Ins")] {
                                    if ui.selectable_value(&mut app.settings.cycle_shortcut_key, kidx, format!("Fn + {klbl}")).clicked() {
                                        let _ = app.settings.save(&app.paths);
                                    }
                                }
                            });
                        if theme::chip(ui, "⚡ Döngüyü Test Et (0.5 sn Flaş)", false, YELLOW).clicked() {
                            app.cycle_next_profile();
                        }
                    });
                    help::inline_status(
                        ui,
                        app.settings.guide_mode,
                        app.settings.cycle_shortcut_enabled,
                        &HELP_CYCLE_FLASH,
                    );
                });
            });
        });
    });
}

pub fn select_profile(app: &mut App, p: &GameProfile) {
    app.selected_profile_name = p.name.clone();
    app.profile_edit_name = p.name.clone();
    app.profile_edit_exe = p.exe.clone();
    app.profile_edit_rate = p.rate;
    app.profile_edit_fn_f1_f8 = p.fn_f1_f8;
}
