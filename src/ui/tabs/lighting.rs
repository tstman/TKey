//! Lighting tab (Wootility v5++ Donanım RGB Stüdyosu):
//! - Zero external sync clutter (no SignalRGB / OpenRGB).
//! - Real-time 30 FPS 67-key Hardware Live Preview for all 22 working KB900L MCU effects.
//! - Hardware directional / pattern variants (Wave 4-way, Snake, Kaleidoscope, LineWave, Fireworks, CircleWave).
//! - Detailed Turkish "Nasıl Çalışır?" description for every single effect.
//! - 10 working one-click 67-key Per-Key (#13) presets + Brush / Fill editor (zero ScrollArea).

use egui::{Color32, RichText, Stroke};

use crate::config::profile::{
    effect_category, effect_choices, effect_description_tr, effect_name, effect_variants,
    EffectCategory,
};
use crate::config::{DynamicRgbMode, MATRIX_SIZE};
use crate::hid::protocol::EFFECT_CUSTOM;
use crate::lighting::hw_preview::{build_per_key_preset, PerKeyPreset};
use crate::ui::app::App;
use crate::ui::help::{self, HELP_HW_LIGHTING, HELP_PER_KEY_PRESETS};
use crate::ui::keyboard_view::{self, DeckMode, KeyboardState};
use crate::ui::tabs::performance;
use crate::ui::theme::{
    self, CYAN, GREEN, PURPLE, SURFACE_BORDER, TEXT1, TEXT2, TEXT3, WELL, YELLOW,
};
use crate::ui::widgets;

const SWATCHES: [([u8; 3], &str); 8] = [
    ([250, 204, 21], "Wootility Amber"),
    ([56, 189, 248], "Buz Mavisi"),
    ([168, 85, 247], "Tachyon Mor"),
    ([34, 197, 94], "Zümrüt Yeşil"),
    ([239, 68, 68], "Kızıl"),
    ([236, 72, 153], "Neon Pembe"),
    ([249, 115, 22], "Sıcak Turuncu"),
    ([243, 244, 246], "Saf Beyaz"),
];

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let risky = app.health.risky_indices();
    let pending = app.dirty_key_indices();
    let show_ko_badges = app.settings.show_ko_badges && app.selected_profile_name.contains("Knight Online");
    let keycap_palette = theme::keycap_palette(
        app.settings.keycap_theme,
        theme::parse_hex_color(&app.settings.accent_hex),
    );

    let preview_colors: Option<Vec<[u8; 3]>> = if !app.tachyon.enabled
        && app.hw_preview_colors.len() == MATRIX_SIZE
    {
        // Move the buffer for this frame instead of cloning 126 colours every
        // repaint; it is put back below.
        Some(std::mem::take(&mut app.hw_preview_colors))
    } else {
        None
    };

    // ------------------------------------------------------------------------
    // 1. TOP STAGE: Quick Bar + Studio Live Preview Inspector + 67-Key Deck
    // ------------------------------------------------------------------------
    let hero_accent = if app.tachyon.enabled {
        PURPLE
    } else if app.light.effect == EFFECT_CUSTOM {
        CYAN
    } else {
        YELLOW
    };
    theme::hero_card_full(ui, hero_accent, |ui| {
        ui.horizontal_wrapped(|ui| {
            performance::show_quick_group_bar(app, ui);
            ui.add_space(6.0);

            if theme::chip(ui, "Fırça (Boya)", app.brush_mode, CYAN)
                .on_hover_text("Tuşlara tıklayıp veya sürükleyerek anında Per-Key (#13) renk boyar")
                .clicked()
            {
                app.brush_mode = !app.brush_mode;
                if app.brush_mode && app.light.effect != EFFECT_CUSTOM {
                    app.light.effect = EFFECT_CUSTOM;
                    app.mark_colors_dirty(80);
                }
            }
            if theme::ghost_button(ui, "Seçiliyi Doldur")
                .on_hover_text("Seçili tuşları seçili fırça rengiyle doldurur (Per-Key #13)")
                .clicked()
            {
                apply_fill_selected(app);
            }
            if theme::ghost_button(ui, "JSON Yükle")
                .on_hover_text("Kaydedilmiş KB900L aydınlatma JSON temasını yükler")
                .clicked()
            {
                app.start_import_json_dialog();
            }
            if theme::ghost_button(ui, "JSON Kaydet")
                .on_hover_text("Mevcut efekt ve 67 tuş renk haritasını JSON dosyasına kaydeder")
                .clicked()
            {
                app.start_export_json_dialog();
            }
            if theme::ghost_button(ui, "Klavyeden Oku")
                .on_hover_text("Klavyenin belleğindeki güncel aydınlatma ayarlarını okur")
                .clicked()
            {
                app.request_snapshot();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mcu_col = if app.light.effect == EFFECT_CUSTOM { CYAN } else { YELLOW };
                theme::pill(
                    ui,
                    &format!("MCU #{} • {}", app.light.effect, effect_name(app.light.effect)),
                    mcu_col,
                    mcu_col.gamma_multiply(0.14),
                );
                ui.add_space(4.0);
                theme::pill(
                    ui,
                    &format!("Yüklü: {}", app.hw_loaded_profile_name),
                    GREEN,
                    GREEN.gamma_multiply(0.14),
                );
            });
        });

        if app.tachyon.enabled {
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(Color32::from_rgba_unmultiplied(168, 85, 247, 26))
                .stroke(Stroke::new(1.0_f32, PURPLE.gamma_multiply(0.55)))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(12, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("TACHYON MODU AKTİF")
                                .small()
                                .strong()
                                .color(PURPLE),
                        );
                        ui.label(
                            RichText::new(
                                "8000 Hz tarama kararlılığı için dinamik animasyonlar geçici olarak statik renkte tutuluyor.",
                            )
                            .small()
                            .color(TEXT1),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::ghost_button(ui, "Tachyon'u Duraklat").clicked() {
                                app.set_tachyon(false);
                            }
                        });
                    });
                });
        }

        ui.add_space(8.0);

        ui.horizontal_top(|ui| {
            // Left Live Preview Studio Inspector (fixed compact width)
            ui.allocate_ui_with_layout(
                egui::vec2(268.0, 224.0),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    theme::subcard_full(ui, |ui| {
                        ui.horizontal(|ui| {
                            theme::eyebrow(ui, "CANLI ÖNİZLEME");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                help::help_badge(ui, &HELP_HW_LIGHTING);
                            });
                        });
                        ui.add_space(3.0);

                        let eff_title = effect_name(app.light.effect);
                        let cat = effect_category(app.light.effect);
                        let cat_col = match cat {
                            EffectCategory::Animation => CYAN,
                            EffectCategory::Reactive => PURPLE,
                            EffectCategory::Custom => YELLOW,
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(eff_title).size(15.5).strong().color(TEXT1));
                            theme::pill(
                                ui,
                                &format!("#{}", app.light.effect),
                                cat_col,
                                cat_col.gamma_multiply(0.14),
                            );
                            theme::pill(ui, cat.label(), cat_col, cat_col.gamma_multiply(0.14));
                        });
                        ui.add_space(4.0);

                        // Active color strip preview
                        if app.light.effect == EFFECT_CUSTOM {
                            let c = Color32::from_rgb(
                                app.draft_color[0],
                                app.draft_color[1],
                                app.draft_color[2],
                            );
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Fırça:").small().color(TEXT2));
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(18.0, 13.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(rect, 3.0, c);
                                ui.label(
                                    RichText::new(format!(
                                        "#{:02X}{:02X}{:02X}",
                                        app.draft_color[0], app.draft_color[1], app.draft_color[2]
                                    ))
                                    .small()
                                    .monospace()
                                    .color(TEXT1),
                                );
                            });
                        } else if app.light.effect == 0 {
                            draw_palette_gradient_bar(ui, [[18, 22, 30], [18, 22, 30], [18, 22, 30]], 10.0);
                        } else if app.light.rainbow {
                            draw_palette_gradient_bar(
                                ui,
                                [[239, 68, 68], [250, 204, 21], [56, 189, 248]],
                                10.0,
                            );
                        } else {
                            draw_palette_gradient_bar(
                                ui,
                                [app.light.rgb, app.light.rgb, app.light.rgb],
                                10.0,
                            );
                        }

                        ui.add_space(4.0);
                        theme::note_frame(
                            cat_col.gamma_multiply(0.10),
                            cat_col.gamma_multiply(0.35),
                        )
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(effect_description_tr(app.light.effect))
                                    .size(11.0)
                                    .color(TEXT1),
                            );
                        });

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            theme::metric_badge(
                                ui,
                                "PARLAKLIK",
                                &format!("%{}", app.settings.rgb_brightness_pct.min(100)),
                                YELLOW,
                            );
                            ui.add_space(4.0);
                            theme::metric_badge(
                                ui,
                                "HIZ",
                                &format!("{}x", app.light.speed.min(4) + 1),
                                CYAN,
                            );
                        });

                        ui.add_space(6.0);
                        if theme::primary_yellow_button(ui, "Klavyeye Şimdi Yaz").clicked() {
                            sync_active_lighting_to_keyboard(app);
                        }
                    });
                },
            );

            ui.add_space(10.0);

            // Right 67-Key Real-Time Glowing Hardware Preview Deck
            ui.vertical(|ui| {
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
                        preview_colors: preview_colors.as_deref(),
                        reactive_levels: Some(&app.reactive_levels),
                        scan_focus: None,
                        brush_mode: app.brush_mode,
                        mode: DeckMode::Lighting,
                        live_active: app.live_active || app.focus_live_running,
                        compact: false,
                        show_ko_badges,
                    },
                );
                if !resp.painted.is_empty() {
                    app.light.effect = EFFECT_CUSTOM;
                    app.settings.rgb_mode = DynamicRgbMode::HardwareEffect;
                    if app.settings.rgb_brightness_pct == 0 {
                        app.settings.rgb_brightness_pct = 100;
                    }
                    for idx in resp.painted {
                        if (idx as usize) < MATRIX_SIZE {
                            app.base_colors[idx as usize] = app.draft_color;
                        }
                    }
                    app.rescale_colors_from_brightness();
                    app.mark_colors_dirty(240);
                }
            });
        });
    });

    if let Some(buf) = preview_colors {
        app.hw_preview_colors = buf;
    }

    ui.add_space(8.0);

    // ------------------------------------------------------------------------
    // 2. BOTTOM BALANCED 2-COLUMN DECK (No ScrollArea, Clean Hierarchy)
    // ------------------------------------------------------------------------
    let total_w = ui.available_width();
    let left_w = ((total_w - 10.0) * 0.56).max(460.0);
    let right_w = (total_w - left_w - 10.0).max(340.0);

    ui.horizontal_top(|ui| {
        // LEFT COLUMN: 22 Working Hardware Effects + Filter + Description + Direction Variants
        ui.allocate_ui_with_layout(
            egui::vec2(left_w, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                theme::card_full(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        theme::eyebrow(ui, "DONANIM EFEKTLERİ (22 GERÇEK MCU MODU)");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            for (fid, lbl) in [
                                (3usize, "Özel (2)"),
                                (2usize, "Tepkisel (4)"),
                                (1usize, "Animasyon (16)"),
                                (0usize, "Tümü (22)"),
                            ] {
                                if theme::chip(ui, lbl, app.hw_effect_filter == fid, CYAN).clicked() {
                                    app.hw_effect_filter = fid;
                                }
                            }
                        });
                    });
                    ui.add_space(6.0);

                    let choices: Vec<(u8, &'static str)> = effect_choices()
                        .iter()
                        .copied()
                        .filter(|id| match app.hw_effect_filter {
                            1 => effect_category(*id) == EffectCategory::Animation,
                            2 => effect_category(*id) == EffectCategory::Reactive,
                            3 => effect_category(*id) == EffectCategory::Custom,
                            _ => true,
                        })
                        .map(|id| (id, effect_name(id)))
                        .collect();

                    let cols = 4usize;
                    let col_w = ((ui.available_width() - 6.0 * (cols as f32 - 1.0)) / cols as f32).max(110.0);
                    egui::Grid::new("hw-effect-grid-v2")
                        .num_columns(cols)
                        .spacing([6.0, 6.0])
                        .show(ui, |ui| {
                            for (i, (id, name)) in choices.iter().enumerate() {
                                let active = app.light.effect == *id;
                                let cat = effect_category(*id);
                                let accent = match cat {
                                    EffectCategory::Animation => CYAN,
                                    EffectCategory::Reactive => PURPLE,
                                    EffectCategory::Custom => YELLOW,
                                };
                                let btn_lbl = format!("#{id} {name}");
                                let btn = egui::Button::new(
                                    RichText::new(btn_lbl)
                                        .size(11.5)
                                        .strong()
                                        .color(if active { TEXT1 } else { TEXT2 }),
                                )
                                .min_size(egui::vec2(col_w, 30.0))
                                .fill(if active {
                                    accent.gamma_multiply(0.22)
                                } else {
                                    WELL
                                })
                                .stroke(Stroke::new(
                                    if active { 1.4_f32 } else { 1.0_f32 },
                                    if active { accent } else { SURFACE_BORDER },
                                ))
                                .corner_radius(egui::CornerRadius::same(7));

                                let resp = ui.add(btn).on_hover_text(format!(
                                    "{} (#{id}) — {}\n\n{}",
                                    name,
                                    cat.label(),
                                    effect_description_tr(*id)
                                ));
                                if resp.clicked() {
                                    select_hardware_effect(app, *id);
                                }
                                if (i + 1) % cols == 0 {
                                    ui.end_row();
                                }
                            }
                        });

                    ui.add_space(8.0);
                    theme::subcard_full(ui, |ui| {
                        let cur_id = app.light.effect;
                        let variants = effect_variants(cur_id);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "Seçili Efekt (#{} — {}): Nasıl Çalışır?",
                                    cur_id,
                                    effect_name(cur_id)
                                ))
                                .size(12.0)
                                .strong()
                                .color(YELLOW),
                            );
                        });
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(effect_description_tr(cur_id))
                                .size(11.5)
                                .color(TEXT1),
                        );

                        if !variants.is_empty() {
                            ui.add_space(7.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new("Yön / Desen Varyantı:")
                                        .small()
                                        .strong()
                                        .color(CYAN),
                                );
                                for (opt_val, vlabel) in variants {
                                    let active = app.light.option == *opt_val;
                                    if theme::chip(ui, vlabel, active, CYAN).clicked() {
                                        app.light.option = *opt_val;
                                        app.settings.rgb_mode = DynamicRgbMode::HardwareEffect;
                                        app.hw_custom_mode_active = false;
                                        let _ = app.settings.save(&app.paths);
                                        app.mark_light_dirty(30);
                                    }
                                }
                            });
                        } else if cur_id == 5 || cur_id == 8 || cur_id == 19 {
                            ui.add_space(5.0);
                            ui.label(
                                RichText::new(
                                    "İpucu: Klavyeden veya ekrandan herhangi bir tuşa bastığında üstteki canlı önizlemede basış tepkisini görebilirsin.",
                                )
                                .small()
                                .color(TEXT3),
                            );
                        }
                    });
                });
            },
        );

        ui.add_space(10.0);

        // RIGHT COLUMN: Brightness, Speed, Color / Brush + 10 Working Per-Key Presets
        ui.allocate_ui_with_layout(
            egui::vec2(right_w, 0.0),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                theme::card_full(ui, |ui| {
                    theme::eyebrow(ui, "PARLAKLIK, HIZ VE RENK KONTROLÜ");
                    ui.add_space(6.0);

                    if widgets::woot_pct_slider(
                        ui,
                        "Genel Parlaklık",
                        &mut app.settings.rgb_brightness_pct,
                        YELLOW,
                    ) {
                        app.rescale_colors_from_brightness();
                        let _ = app.settings.save(&app.paths);
                        if app.light.effect == EFFECT_CUSTOM {
                            app.mark_colors_dirty(80);
                        } else {
                            app.mark_light_dirty(80);
                        }
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Animasyon Hızı").size(12.0).color(TEXT2));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let speed_choices: [(u8, &str); 5] = [
                                (0, "1x"),
                                (1, "2x"),
                                (2, "3x"),
                                (3, "4x"),
                                (4, "5x"),
                            ];
                            if widgets::segmented(ui, &mut app.light.speed, &speed_choices, CYAN) {
                                app.hw_custom_mode_active = false;
                                app.mark_light_dirty(60);
                            }
                        });
                    });

                    ui.add_space(6.0);
                    theme::subcard_full(ui, |ui| {
                        if app.light.effect == EFFECT_CUSTOM {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Özel 67-Tuş Fırça & Doldurma")
                                        .size(12.0)
                                        .strong()
                                        .color(CYAN),
                                );
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.color_edit_button_srgb(&mut app.draft_color);
                                });
                            });
                            ui.add_space(4.0);
                            draw_swatch_row(ui, &mut app.draft_color);
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                if theme::ghost_button(ui, "Seçili Tuşları Boya").clicked() {
                                    apply_fill_selected(app);
                                }
                                if theme::ghost_button(ui, "Tüm 67 Tuşu Doldur").clicked() {
                                    apply_fill_all(app);
                                }
                                if theme::ghost_button(ui, "LED'leri Söndür").clicked() {
                                    app.draft_color = [0, 0, 0];
                                    apply_fill_all(app);
                                }
                            });
                        } else {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Efekt Renk Modu").size(12.0).color(TEXT2));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if widgets::segmented(
                                        ui,
                                        &mut app.light.rainbow,
                                        &[(true, "Gökkuşağı"), (false, "Sabit Renk")],
                                        PURPLE,
                                    ) {
                                        app.hw_custom_mode_active = false;
                                        app.mark_light_dirty(40);
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            let mut col = app.light.rgb;
                            let mut changed = draw_swatch_row(ui, &mut col);
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Özel Ana Renk:").small().color(TEXT2));
                                if ui.color_edit_button_srgb(&mut col).changed() {
                                    changed = true;
                                }
                                ui.label(
                                    RichText::new(format!("#{:02X}{:02X}{:02X}", col[0], col[1], col[2]))
                                        .small()
                                        .monospace()
                                        .color(TEXT1),
                                );
                            });
                            if changed {
                                app.light.rgb = col;
                                app.light.rainbow = false;
                                app.hw_custom_mode_active = false;
                                app.mark_light_dirty(60);
                            }
                        }
                    });

                    ui.add_space(8.0);
                    theme::subcard_full(ui, |ui| {
                        ui.horizontal(|ui| {
                            theme::eyebrow(ui, "HAZIR 67-TUŞ PER-KEY ŞABLONLARI (#13)");
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                help::help_badge(ui, &HELP_PER_KEY_PRESETS);
                            });
                        });
                        ui.add_space(5.0);

                        let p_cols = 2usize;
                        let p_w = ((ui.available_width() - 6.0) / p_cols as f32).max(140.0);
                        egui::Grid::new("per-key-presets-grid")
                            .num_columns(p_cols)
                            .spacing([6.0, 5.0])
                            .show(ui, |ui| {
                                for (i, &preset) in PerKeyPreset::ALL.iter().enumerate() {
                                    let btn = egui::Button::new(
                                        RichText::new(preset.label())
                                            .size(11.5)
                                            .strong()
                                            .color(TEXT1),
                                    )
                                    .min_size(egui::vec2(p_w, 26.0))
                                    .fill(WELL)
                                    .stroke(Stroke::new(1.0_f32, SURFACE_BORDER))
                                    .corner_radius(egui::CornerRadius::same(6));

                                    if ui
                                        .add(btn)
                                        .on_hover_text(format!(
                                            "{} — {}\n\nTıklandığında tüm 67 tuşa Per-Key (#13) kalıcı olarak yazar.",
                                            preset.label(),
                                            preset.description()
                                        ))
                                        .clicked()
                                    {
                                        apply_per_key_preset(app, preset);
                                    }
                                    if (i + 1) % p_cols == 0 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
                });
            },
        );
    });
}

fn select_hardware_effect(app: &mut App, effect_id: u8) {
    app.settings.rgb_mode = DynamicRgbMode::HardwareEffect;
    app.light.effect = effect_id;
    let valid_opts = effect_variants(effect_id);
    if !valid_opts.is_empty() && !valid_opts.iter().any(|(o, _)| *o == app.light.option) {
        app.light.option = valid_opts[0].0;
    } else if valid_opts.is_empty() {
        app.light.option = 0;
    }
    if effect_id != 0 && app.settings.rgb_brightness_pct == 0 {
        app.settings.rgb_brightness_pct = 100;
        app.light.bright = 4;
    }
    app.hw_custom_mode_active = effect_id == EFFECT_CUSTOM;
    let _ = app.settings.save(&app.paths);
    if effect_id == EFFECT_CUSTOM {
        app.force_write_custom_colors_now("Per-Key Özel (#13)");
    } else {
        app.mark_light_dirty(30);
    }
}

fn apply_per_key_preset(app: &mut App, preset: PerKeyPreset) {
    let map = build_per_key_preset(preset, &app.keymap);
    app.settings.rgb_mode = DynamicRgbMode::HardwareEffect;
    if app.settings.rgb_brightness_pct == 0 {
        app.settings.rgb_brightness_pct = 100;
    }
    app.set_per_key_base_colors(map);
    app.light.effect = EFFECT_CUSTOM;
    app.light.bright = ((app.settings.rgb_brightness_pct as u16 * 4 + 50) / 100)
        .clamp(1, 4) as u8;
    app.force_write_custom_colors_now(&format!("Per-Key Şablon: {}", preset.label()));
    app.push_toast(
        format!("67-tuş şablonu klavyeye yazıldı: {}", preset.label()),
        false,
    );
}

fn apply_fill_selected(app: &mut App) {
    if app.selection.keys.is_empty() {
        app.push_toast("Önce boyanacak tuşları seçin (veya Fırça kullanın).", false);
        return;
    }
    app.settings.rgb_mode = DynamicRgbMode::HardwareEffect;
    app.light.effect = EFFECT_CUSTOM;
    if app.settings.rgb_brightness_pct == 0 {
        app.settings.rgb_brightness_pct = 100;
    }
    for &idx in &app.selection.keys {
        if (idx as usize) < MATRIX_SIZE {
            app.base_colors[idx as usize] = app.draft_color;
        }
    }
    app.rescale_colors_from_brightness();
    app.mark_colors_dirty(60);
}

fn apply_fill_all(app: &mut App) {
    app.settings.rgb_mode = DynamicRgbMode::HardwareEffect;
    app.light.effect = EFFECT_CUSTOM;
    if app.settings.rgb_brightness_pct == 0 {
        app.settings.rgb_brightness_pct = 100;
    }
    let active_indices = app.keymap.indices();
    for idx in active_indices {
        if (idx as usize) < MATRIX_SIZE {
            app.base_colors[idx as usize] = app.draft_color;
        }
    }
    app.rescale_colors_from_brightness();
    app.mark_colors_dirty(60);
}

fn sync_active_lighting_to_keyboard(app: &mut App) {
    if app.tachyon.enabled {
        app.push_toast("Tachyon Modu açık olduğu için statik mod korunuyor.", false);
        return;
    }
    if app.light.effect == EFFECT_CUSTOM {
        app.force_write_custom_colors_now("Per-Key #13 Yaz");
    } else {
        app.mark_light_dirty(10);
    }
}

fn draw_swatch_row(ui: &mut egui::Ui, target: &mut [u8; 3]) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for (rgb, name) in SWATCHES {
            let selected = *target == rgb;
            let (rect, resp) =
                ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
            let fill = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            ui.painter().rect_filled(rect, 5.0, fill);
            ui.painter().rect_stroke(
                rect,
                5.0,
                Stroke::new(if selected { 2.0_f32 } else { 1.0_f32 }, if selected { YELLOW } else { SURFACE_BORDER }),
                egui::StrokeKind::Inside,
            );
            if resp.on_hover_text(name).clicked() {
                *target = rgb;
                changed = true;
            }
        }
    });
    changed
}

fn draw_palette_gradient_bar(ui: &mut egui::Ui, pal: [[u8; 3]; 3], height: f32) {
    let w = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, height), egui::Sense::hover());
    let segs = 12usize;
    let sw = rect.width() / segs as f32;
    for i in 0..segs {
        let t = i as f32 / (segs - 1) as f32;
        let rgb = if t < 0.5 {
            lerp_u8(pal[0], pal[1], t * 2.0)
        } else {
            lerp_u8(pal[1], pal[2], (t - 0.5) * 2.0)
        };
        let x0 = rect.left() + i as f32 * sw;
        let r = egui::Rect::from_min_max(
            egui::pos2(x0, rect.top()),
            egui::pos2((x0 + sw + 0.5).min(rect.right()), rect.bottom()),
        );
        ui.painter()
            .rect_filled(r, 2.0, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
    }
    ui.painter().rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0_f32, SURFACE_BORDER),
        egui::StrokeKind::Inside,
    );
}

fn lerp_u8(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}
