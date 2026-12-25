//! Backups & Settings tab (Wootility v5): stat tiles, onboard profile/polling rate,
//! snapshot backup/restore/export, HID endpoint audit, and raw TX/RX stream.

use egui::RichText;

use crate::config::backup::{export_all, list_backups, list_exports, save_user_backup};
use crate::config::profile::POLL_RATES;
use crate::config::windows_integration::{create_desktop_shortcut, is_autostart_enabled, set_autostart};
use crate::config::{KeycapTheme, MATRIX_SIZE};
use crate::hid::device::list_interfaces;
use crate::hid::safety::find_conflicts;
use crate::hid::{clear_raw, raw_hex, raw_snapshot, RawDir};
use crate::ui::app::{App, ConfirmAction, DiagSubTab, JobReply, PendingJob};
use crate::ui::help::{
    self, HELP_GUIDE_MODE, HELP_HOTPLUG_AUTOSTART, HELP_IDLE_RGB, HELP_LOCAL_API, HELP_OSD,
    HELP_PORTABLE_ZIP,
};
use crate::ui::theme::{self, CYAN, GREEN, PURPLE, RED, TEXT1, TEXT2, TEXT3, YELLOW};
use crate::ui::widgets;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        if theme::chip(
            ui,
            "🎨 Görünüm, Tepsi & Otomasyon",
            app.diag_subtab == DiagSubTab::ThemeAndAutomation,
            YELLOW,
        )
        .clicked()
        {
            app.diag_subtab = DiagSubTab::ThemeAndAutomation;
        }
        if theme::chip(
            ui,
            "💾 Donanım, Yedek & Taşınabilir ZIP",
            app.diag_subtab == DiagSubTab::BackupsAndZip,
            CYAN,
        )
        .clicked()
        {
            app.diag_subtab = DiagSubTab::BackupsAndZip;
        }
        if theme::chip(
            ui,
            "🛡 OSD, Yerel API & Tanılama",
            app.diag_subtab == DiagSubTab::OsdApiAndDiagnostics,
            PURPLE,
        )
        .clicked()
        {
            app.diag_subtab = DiagSubTab::OsdApiAndDiagnostics;
        }
    });
    ui.add_space(6.0);

    ui.horizontal_wrapped(|ui| {
        widgets::stat_tile(
            ui,
            "Arayüz",
            if app.status.interface.is_empty() { "Çevrimdışı" } else { &app.status.interface },
            if app.status.connected { GREEN } else { RED },
        );
        let fw_text = if app.status.firmware.is_empty() {
            "—".to_string()
        } else {
            format!("{} ({:#06X})", app.status.firmware, app.status.device_id)
        };
        widgets::stat_tile(ui, "Firmware / ID", &fw_text, TEXT1);
        widgets::stat_tile(
            ui,
            "Polling Rate",
            &app.poll_rate
                .map(|r| format!("{r} Hz"))
                .unwrap_or_else(|| "Bilinmiyor".into()),
            CYAN,
        );
        widgets::stat_tile(
            ui,
            "Donanım Profili",
            &format!("Slot {}", app.hw_profile + 1),
            PURPLE,
        );
        widgets::stat_tile(ui, "Yedekler", &format!("{} adet", app.backups.len()), YELLOW);
    });

    ui.add_space(10.0);
    match app.diag_subtab {
        DiagSubTab::ThemeAndAutomation => {
            show_settings_and_theme_editor(app, ui);
        }
        DiagSubTab::BackupsAndZip => {
            show_backups_and_zip_section(app, ui);
        }
        DiagSubTab::OsdApiAndDiagnostics => {
            show_osd_api_and_hid_section(app, ui);
        }
    }
}

fn show_backups_and_zip_section(app: &mut App, ui: &mut egui::Ui) {
    let total_w = ui.available_width();
    let gap = 12.0_f32;
    let half_w = ((total_w - gap) * 0.5).max(340.0);

    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            theme::card_full(ui, |ui| {
                theme::eyebrow(ui, "DONANIM AYARLARI");
                ui.label(RichText::new("On-Board Profil & USB Hızı").size(15.5).strong().color(TEXT1));
                ui.add_space(8.0);
                let mut p_sel = app.hw_profile;
                if widgets::segmented(
                    ui,
                    &mut p_sel,
                    &[(0, "P1"), (1, "P2"), (2, "P3"), (3, "P4")],
                    PURPLE,
                ) {
                    if let Some(rx) = app.hid.set_profile(p_sel) {
                        app.pending.push(PendingJob {
                            label: format!("Switch profile {}", p_sel + 1),
                            reply: JobReply::ProfileSelect(p_sel, rx),
                        });
                    }
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for &r in &POLL_RATES {
                        let active = app.poll_rate == Some(r);
                        let accent = if r == 8000 { PURPLE } else { YELLOW };
                        if theme::chip(ui, &format!("{r} Hz"), active, accent).clicked() {
                            if let Some(rx) = app.hid.write_rate(r) {
                                app.pending.push(PendingJob {
                                    label: format!("Set {r} Hz"),
                                    reply: JobReply::RateWrite(r, rx),
                                });
                            }
                        }
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if theme::ghost_button(ui, "Firmware Sorgula").clicked() {
                        if let Some(rx) = app.hid.probe() {
                            app.pending.push(PendingJob {
                                label: "Probe firmware".into(),
                                reply: JobReply::Probe(rx),
                            });
                        }
                    }
                    if theme::ghost_button(ui, "Yeniden Bağlan").clicked() {
                        app.hid.reconnect();
                    }
                    if theme::ghost_button(ui, "Senkronize Et").clicked() {
                        app.request_snapshot();
                    }
                });
                if let Some(gate) = &app.status.backup_path {
                    ui.add_space(4.0);
                    ui.label(RichText::new(format!("Güvenlik yedeği: {gate}")).small().color(GREEN));
                }
                if let Some(err) = &app.status.last_error {
                    ui.label(RichText::new(format!("Son hata: {err}")).small().color(RED));
                }
            });

            ui.add_space(10.0);
            // Ghost-slot guard & write-plan preview (read-only diagnostics).
            theme::card_full(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::eyebrow(ui, "YAZIM PLANI & HAYALET (GHOST) SLOT KORUMASI");
                    if app.settings.tournament_mode {
                        theme::pill(ui, "TURNUVA / SALT-OKUNUR", YELLOW, theme::YELLOW_SOFT);
                    } else if app.snapshot_ready {
                        theme::pill(ui, "SNAPSHOT HAZIR", GREEN, theme::GREEN_SOFT);
                    } else {
                        theme::pill(ui, "SNAPSHOT BEKLENİYOR", RED, theme::RED_SOFT);
                    }
                });
                let valid = app.keymap.indices().len();
                let ghost = MATRIX_SIZE.saturating_sub(valid);
                ui.horizontal_wrapped(|ui| {
                    theme::pill(ui, &format!("{valid} geçerli tuş"), CYAN, theme::CYAN_SOFT);
                    theme::pill(ui, &format!("{ghost} korunan ghost slot"), PURPLE, theme::PURPLE_SOFT);
                    theme::pill(
                        ui,
                        &format!("{} bekleyen tuş", app.dirty_key_indices().len()),
                        YELLOW,
                        theme::YELLOW_SOFT,
                    );
                });
                let plan = crate::hid::PerformanceWritePlan::compute(
                    &app.perf,
                    if app.perf_baseline_valid { Some(&app.perf_baseline) } else { None },
                    &app.cached_keymap_indices,
                );
                let plan_txt = if plan.is_empty() {
                    "Yazım planı: klavye ile aynı — yazılacak tablo yok.".to_string()
                } else {
                    format!(
                        "Yazım planı: {} tablo ({}) · {} tuş değişecek.",
                        plan.table_count(),
                        plan.table_names().join(", "),
                        plan.changed_keys.len()
                    )
                };
                ui.label(RichText::new(plan_txt).small().color(TEXT2));
                ui.label(
                    RichText::new("126 girişli tablolarda yalnızca 67 fiziksel tuş yazılır; kalan 59 kalibrasyon slotu son donanım snapshot'ından aynen korunur. Snapshot alınmadan performans/profil yazımı başlatılmaz.")
                        .small()
                        .color(TEXT3),
                );
            });

            ui.add_space(10.0);
            // Portable ZIP & Factory Reset card
            theme::card_full(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::eyebrow(ui, "TAŞINABİLİR MOD (TahaKey_Data/) & TAM ZIP YEDEĞİ");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        help::help_badge(ui, &HELP_PORTABLE_ZIP);
                    });
                });
                let mode_lbl = if app.paths.portable {
                    format!("Taşınabilir Mod Aktif: {}", app.paths.base.display())
                } else {
                    format!("Veri Klasörü: {}", app.paths.base.display())
                };
                theme::pill(ui, &mode_lbl, CYAN, theme::CYAN_SOFT);
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if theme::primary_yellow_button(ui, "Tüm Ayarları Tek ZIP Olarak Dışa Aktar").clicked() {
                        app.start_export_zip_dialog();
                    }
                    if theme::ghost_button(ui, "ZIP Yedeğinden Geri Yükle").clicked() {
                        app.start_import_zip_dialog();
                    }
                    if theme::chip(ui, "Fabrika Ayarlarına Sıfırla", false, RED).clicked() {
                        app.confirm = Some(ConfirmAction::FactoryReset);
                    }
                });
                help::inline_hint(ui, app.settings.guide_mode, HELP_PORTABLE_ZIP.on_desc, YELLOW);
            });
        });

        ui.add_space(gap);

        ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            theme::card_full(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        theme::eyebrow(ui, "YEDEK KASASI");
                        ui.label(RichText::new("Snapshot & Geri Yükleme").size(15.5).strong().color(TEXT1));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::primary_yellow_button(ui, "Yedek Al").clicked() {
                            if let Some(rx) = app
                                .hid
                                .read_snapshot(app.keymap.indices(), app.keymap.model.clone())
                            {
                                app.pending.push(PendingJob {
                                    label: "Manual backup".into(),
                                    reply: JobReply::ManualBackupRead(rx),
                                });
                            }
                        }
                        if theme::ghost_button(ui, "Dışa Aktar").clicked() {
                            if let Some(snap) = &app.last_snapshot {
                                match export_all(&app.paths, snap, &app.settings, &app.profiles, &app.keymap) {
                                    Ok(path) => {
                                        app.exports = list_exports(&app.paths);
                                        app.push_toast(format!("Dışa aktarıldı: {}", path.display()), false);
                                    }
                                    Err(e) => app.push_toast(format!("Hata: {e}"), true),
                                }
                            } else {
                                let fallback = crate::config::backup::KbSnapshot::new();
                                match save_user_backup(&app.paths, &fallback) {
                                    Ok(p) => {
                                        app.backups = list_backups(&app.paths);
                                        app.push_toast(format!("Kaydedildi: {}", p.display()), false);
                                    }
                                    Err(e) => app.push_toast(e, true),
                                }
                            }
                        }
                    });
                });
                ui.add_space(6.0);
                theme::subcard_full(ui, |ui| {
                    let per_page = 7usize;
                    let total_pages = app.backups.len().max(1).div_ceil(per_page);
                    if app.backup_page >= total_pages {
                        app.backup_page = total_pages.saturating_sub(1);
                    }
                    let start = app.backup_page * per_page;
                    let end = (start + per_page).min(app.backups.len());
                    if app.backups.is_empty() {
                        ui.label(RichText::new("Henüz yedek yok. İlk gerçek yazmada otomatik alınır.").small().color(TEXT3));
                    } else {
                        let mut restore_req: Option<(std::path::PathBuf, String, bool)> = None;
                        for entry in &app.backups[start..end] {
                            ui.horizontal(|ui| {
                                let col = if entry.initial { CYAN } else { TEXT1 };
                                ui.colored_label(col, &entry.label);
                                ui.label(RichText::new(format!("{} KB", entry.bytes / 1024)).small().color(TEXT3));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if theme::chip(ui, "Geri Yükle…", false, YELLOW).clicked() {
                                        restore_req = Some((
                                            entry.path.clone(),
                                            entry.label.clone(),
                                            false,
                                        ));
                                    }
                                    if theme::ghost_button(ui, "Doğrula / Diff")
                                        .on_hover_text("Donanıma yazmadan yedeğin şemasını doğrular ve 67 tuşluk fark özetini gösterir")
                                        .clicked()
                                    {
                                        restore_req = Some((
                                            entry.path.clone(),
                                            entry.label.clone(),
                                            true,
                                        ));
                                    }
                                });
                            });
                        }
                        if let Some((path, label, dry_run)) = restore_req {
                            app.open_restore_confirm(path, label, dry_run);
                        }
                        if total_pages > 1 {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if theme::ghost_button(ui, "◀ Önceki").clicked() && app.backup_page > 0 {
                                    app.backup_page -= 1;
                                }
                                ui.label(RichText::new(format!("Sayfa {} / {} ({} kayıt)", app.backup_page + 1, total_pages, app.backups.len())).small().color(TEXT2));
                                if theme::ghost_button(ui, "Sonraki ▶").clicked() && app.backup_page + 1 < total_pages {
                                    app.backup_page += 1;
                                }
                            });
                        }
                    }
                });
            });
        });
    });
}

fn show_osd_api_and_hid_section(app: &mut App, ui: &mut egui::Ui) {
    let total_w = ui.available_width();
    let gap = 12.0_f32;
    let half_w = ((total_w - gap) * 0.5).max(340.0);

    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            // OSD
            theme::card_full(ui, |ui| {
                let mut osd_changed = false;
                ui.horizontal(|ui| {
                    theme::eyebrow(ui, "ŞEFFAF MASAÜSTÜ OSD BİLDİRİMİ (CLICK-THROUGH)");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        help::help_badge(ui, &HELP_OSD);
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    osd_changed |= ui
                        .checkbox(&mut app.settings.osd_enabled, "Oyun/Masaüstü OSD bildirimi (1.5 sn)")
                        .changed();
                    if widgets::segmented(
                        ui,
                        &mut app.settings.osd_top_right,
                        &[(false, "Sağ Alt"), (true, "Sağ Üst")],
                        CYAN,
                    ) {
                        osd_changed = true;
                    }
                    if theme::ghost_button(ui, "OSD Test Et").clicked() {
                        app.osd.show(
                            format!("TahaKey · {}", app.hw_loaded_profile_name),
                            "Önizleme: Tıklamalar arka plana geçer",
                            [0xFA, 0xCC, 0x15],
                            app.settings.osd_top_right,
                        );
                    }
                });
                if osd_changed {
                    let _ = app.settings.save(&app.paths);
                }
                help::inline_status(ui, app.settings.guide_mode, app.settings.osd_enabled, &HELP_OSD);
            });

            ui.add_space(10.0);

            // Localhost API & Idle RGB
            theme::card_full(ui, |ui| {
                let mut extra_changed = false;
                ui.horizontal(|ui| {
                    theme::eyebrow(ui, "YEREL OTOMASYON API (127.0.0.1) & AFK IŞIK YÖNETİMİ");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        help::help_badge(ui, &HELP_LOCAL_API);
                        help::help_badge(ui, &HELP_IDLE_RGB);
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    extra_changed |= ui
                        .checkbox(&mut app.settings.api_enabled, "Localhost REST/WS API (Stream Deck)")
                        .changed();
                    ui.label("Port:");
                    extra_changed |= ui
                        .add(egui::DragValue::new(&mut app.settings.api_port).range(1024..=65535))
                        .changed();
                    if let Some(p) = app.api_server.is_listening() {
                        theme::pill(ui, &format!("127.0.0.1:{p} Dinliyor"), GREEN, theme::GREEN_SOFT);
                    }
                });
                // Every request needs this per-install bearer token. Without a
                // token the server refuses to start (no unauthenticated writes).
                ui.horizontal_wrapped(|ui| {
                    ui.label("Bearer Token:");
                    extra_changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut app.settings.api_token)
                                .desired_width(220.0)
                                .password(true)
                                .hint_text("API token"),
                        )
                        .changed();
                    if theme::ghost_button(ui, "Yeni Token").clicked() {
                        app.settings.api_token = crate::api::generate_token();
                        extra_changed = true;
                    }
                    if theme::ghost_button(ui, "Kopyala").clicked() {
                        ui.ctx().copy_text(app.settings.api_token.clone());
                        app.push_toast("API token panoya kopyalandı", false);
                    }
                });
                if let Some(err) = &app.api_last_err {
                    ui.label(RichText::new(err).small().color(RED));
                }
                if app.settings.api_enabled {
                    ui.label(
                        RichText::new(format!(
                            "curl -H \"Authorization: Bearer <token>\" http://127.0.0.1:{}/status",
                            app.settings.api_port
                        ))
                        .monospace()
                        .size(10.0)
                        .color(TEXT3),
                    );
                    ui.label(
                        RichText::new("POST /profile/{ad}  |  POST /tachyon/toggle  (Authorization: Bearer <token>)")
                            .small()
                            .color(TEXT3),
                    );
                }
                help::inline_status(ui, app.settings.guide_mode, app.settings.api_enabled, &HELP_LOCAL_API);

                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    extra_changed |= ui
                        .checkbox(&mut app.settings.idle_rgb_enabled, "Win+L / AFK Akıllı RGB Kısma")
                        .changed();
                    for mins in [3u16, 5, 10] {
                        if theme::chip(ui, &format!("{mins} dk"), app.settings.idle_timeout_mins == mins, CYAN).clicked() {
                            app.settings.idle_timeout_mins = mins;
                            extra_changed = true;
                        }
                    }
                    if widgets::segmented(
                        ui,
                        &mut app.settings.idle_off_mode,
                        &[(false, "%10 Kısık Nefes"), (true, "Tam Kapalı")],
                        PURPLE,
                    ) {
                        extra_changed = true;
                    }
                });
                help::inline_status(ui, app.settings.guide_mode, app.settings.idle_rgb_enabled, &HELP_IDLE_RGB);

                if extra_changed {
                    let _ = app.settings.save(&app.paths);
                }
            });
        });

        ui.add_space(gap);

        ui.allocate_ui_with_layout(egui::vec2(half_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            theme::card_full(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        theme::eyebrow(ui, "HID & ÇAKIŞMA TARAMASI");
                        ui.label(RichText::new("USB Arayüzleri").size(15.5).strong().color(TEXT1));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::ghost_button(ui, "Tara").clicked() {
                            let vid = app.keymap.usb.vid_u16().unwrap_or(0x3151);
                            let pid = app.keymap.usb.pid_u16().unwrap_or(0x502D);
                            app.interfaces = list_interfaces(vid, pid).unwrap_or_default();
                            app.conflicts = find_conflicts(&app.settings.conflict_patterns);
                        }
                    });
                });
                ui.add_space(6.0);
                for iface in &app.interfaces {
                    let mark = if iface.is_allowed() { "USE " } else { "skip" };
                    let color = if iface.usage == 0x0002 && iface.usage_page == 0xFFFF {
                        GREEN
                    } else if iface.is_allowed() {
                        YELLOW
                    } else {
                        TEXT3
                    };
                    ui.label(
                        RichText::new(format!(
                            "[{mark}] {} · {:#06X}:{:#06X} · IF {}",
                            iface.label(),
                            iface.usage_page,
                            iface.usage,
                            iface.interface
                        ))
                        .monospace()
                        .size(10.5)
                        .color(color),
                    );
                }
                ui.add_space(6.0);
                if app.conflicts.is_empty() {
                    theme::pill(ui, "Çakışan sürücü süreci bulunamadı", GREEN, theme::GREEN_SOFT);
                } else {
                    for proc_info in &app.conflicts {
                        theme::pill(
                            ui,
                            &format!("Uyarı PID {}: {}", proc_info.pid, proc_info.name),
                            RED,
                            theme::RED_SOFT,
                        );
                    }
                }
            });

            ui.add_space(10.0);

            theme::card_full(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        theme::eyebrow(ui, "HAM PROTOKOL AKIŞI");
                        ui.label(RichText::new("TX / RX HID Günlüğü").size(15.5).strong().color(TEXT1));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::chip(ui, "Temizle", false, RED).clicked() {
                            clear_raw(&app.hid.raw);
                        }
                        if theme::chip(ui, "Kopyala", false, CYAN).clicked() {
                            let entries = raw_snapshot(&app.hid.raw);
                            let text: String = entries
                                .iter()
                                .map(|e| format!("{} {} | {}", e.dir.label(), raw_hex(&e.bytes), e.note))
                                .collect::<Vec<_>>()
                                .join("\n");
                            ui.ctx().copy_text(text);
                            app.push_toast("HID günlüğü kopyalandı", false);
                        }
                    });
                });
                ui.add_space(4.0);
                ui.text_edit_singleline(&mut app.raw_filter);
                ui.add_space(6.0);
                app.raw = raw_snapshot(&app.hid.raw);
                let filter = app.raw_filter.trim().to_ascii_lowercase();
                let filtered_raw: Vec<_> = app
                    .raw
                    .iter()
                    .rev()
                    .take(120)
                    .filter(|entry| {
                        if filter.is_empty() {
                            true
                        } else {
                            let hex_str = raw_hex(&entry.bytes);
                            entry.note.to_ascii_lowercase().contains(&filter)
                                || hex_str.to_ascii_lowercase().contains(&filter)
                        }
                    })
                    .collect();
                let raw_per_page = 7usize;
                let raw_pages = filtered_raw.len().max(1).div_ceil(raw_per_page);
                if app.raw_page >= raw_pages {
                    app.raw_page = raw_pages.saturating_sub(1);
                }
                let r_start = app.raw_page * raw_per_page;
                let r_end = (r_start + raw_per_page).min(filtered_raw.len());
                theme::subcard_full(ui, |ui| {
                    if filtered_raw.is_empty() {
                        ui.label(RichText::new("Kayıtlı HID paketi yok.").small().color(TEXT3));
                    } else {
                        for entry in &filtered_raw[r_start..r_end] {
                            let hex_str = raw_hex(&entry.bytes);
                            let color = match entry.dir {
                                RawDir::Tx => CYAN,
                                RawDir::Rx => GREEN,
                                RawDir::Info => TEXT2,
                            };
                            ui.label(
                                RichText::new(format!("[{}] {} — {}", entry.dir.label(), entry.note, hex_str))
                                    .monospace()
                                    .size(10.0)
                                    .color(color),
                            );
                        }
                        if raw_pages > 1 {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if theme::ghost_button(ui, "◀").clicked() && app.raw_page > 0 {
                                    app.raw_page -= 1;
                                }
                                ui.label(RichText::new(format!("Sayfa {} / {} ({} paket)", app.raw_page + 1, raw_pages, filtered_raw.len())).small().color(TEXT2));
                                if theme::ghost_button(ui, "▶").clicked() && app.raw_page + 1 < raw_pages {
                                    app.raw_page += 1;
                                }
                            });
                        }
                    }
                });
            });
        });
    });
}

fn show_settings_and_theme_editor(app: &mut App, ui: &mut egui::Ui) {
    theme::card_full(ui, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                theme::eyebrow(ui, "UYGULAMA DAVRANIŞI & GÖRÜNÜM EDİTÖRÜ (CONFIG.JSON)");
                ui.label(RichText::new("Sistem Tepsisi, Tema & Keycap Özelleştirme").size(15.5).strong().color(TEXT1));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::primary_yellow_button(ui, "Ayarları Kaydet").clicked() {
                    match app.settings.save(&app.paths) {
                        Ok(()) => app.push_toast("Ayarlar ve tema kaydedildi", false),
                        Err(e) => app.push_toast(e, true),
                    }
                }
                if app.tray.is_some() && theme::ghost_button(ui, "Tepsiye Küçült").clicked() {
                    app.hidden_to_tray = true;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
            });
        });
        ui.add_space(10.0);

        let total_w = ui.available_width();
        let half = ((total_w - 14.0) * 0.5).max(320.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(egui::vec2(half, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                theme::subcard_full(ui, |ui| {
                    theme::eyebrow(ui, "PENCERE, TEPSİ VE OTOMASYON");
                    let mut changed = false;
                    changed |= ui
                        .checkbox(&mut app.settings.auto_write_keyboard, "⚡ Ayar değişince anında klavyeye yaz & kaydet (Varsayılan Açık)")
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.minimize_to_tray, "Çarpıya (X) basınca sistem tepsisine küçült (Varsayılan Açık)")
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.hide_on_minimize, "Simge durumuna küçültünce tepsiye gizle")
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.auto_enabled, "Aktif pencereye (.exe) göre otomatik profil değiştir")
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.event_timer_enabled, "TR (UTC+3) BDW / JR / FT etkinlik hatırlatıcısı")
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.event_rgb_pulse, "Etkinlik uyarısında 1 sn kısa RGB nabız yanıp sönsün")
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.foreground_key_viz, "Uygulama öndeyken basılan tuşları tüm sekmelerde göster")
                        .changed();
                    changed |= ui
                        .checkbox(&mut app.settings.show_ko_badges, "Knight Online 1–9 tuşlarında rol rozetlerini göster")
                        .changed();

                    ui.add_space(6.0);
                    theme::eyebrow(ui, "TURNUVA / SALT-OKUNUR MOD");
                    let mut ro = app.settings.tournament_mode;
                    if ui
                        .checkbox(&mut ro, "🔒 Turnuva modu: donanıma hiçbir yazım gönderme (salt-okunur)")
                        .changed()
                    {
                        app.set_tournament_mode(ro);
                    }
                    ui.label(
                        RichText::new("Açıkken profil, RGB, makro ve Tachyon yazımları HID katmanında reddedilir; okuma ve canlı test çalışmaya devam eder.")
                            .small()
                            .color(TEXT3),
                    );

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        changed |= ui
                            .checkbox(&mut app.settings.guide_mode, "Acemi / Rehber Modu (Detaylı Açıklamaları Göster)")
                            .changed();
                        help::help_badge(ui, &HELP_GUIDE_MODE);
                    });
                    help::inline_status(ui, app.settings.guide_mode, app.settings.guide_mode, &HELP_GUIDE_MODE);

                    ui.add_space(6.0);
                    theme::eyebrow(ui, "HOT-PLUG WATCHDOG & WINDOWS BAŞLANGICI");
                    ui.horizontal(|ui| {
                        changed |= ui
                            .checkbox(&mut app.settings.hotplug_auto_reconnect, "Kablo çıkarıp takma & uyku sonrası otomatik bağlan")
                            .changed();
                        help::help_badge(ui, &HELP_HOTPLUG_AUTOSTART);
                    });
                    changed |= ui
                        .checkbox(&mut app.settings.auto_reapply_on_reconnect, "Yeniden bağlanınca aktif profili klavyeye otomatik yükle")
                        .changed();
                    ui.horizontal_wrapped(|ui| {
                        let mut auto_win = app.autostart_enabled;
                        if ui
                            .checkbox(&mut auto_win, "Windows ile Başlat (Tepside --minimized)")
                            .changed()
                        {
                            match set_autostart(auto_win) {
                                Ok(()) => {
                                    app.autostart_enabled = is_autostart_enabled();
                                    app.push_toast(
                                        if app.autostart_enabled {
                                            "Windows başlangıcına eklendi (--minimized)"
                                        } else {
                                            "Windows başlangıcından kaldırıldı"
                                        },
                                        false,
                                    );
                                }
                                Err(e) => app.push_toast(e, true),
                            }
                        }
                        if theme::ghost_button(ui, "🖥 Masaüstü Kısayolu Oluştur").clicked() {
                            match create_desktop_shortcut() {
                                Ok(p) => app.push_toast(format!("Kısayol oluşturuldu: {}", p.display()), false),
                                Err(e) => app.push_toast(e, true),
                            }
                        }
                    });
                    help::inline_status(
                        ui,
                        app.settings.guide_mode,
                        app.settings.hotplug_auto_reconnect,
                        &HELP_HOTPLUG_AUTOSTART,
                    );

                    if changed {
                        let _ = app.settings.save(&app.paths);
                    }
                    ui.add_space(4.0);
                    if theme::ghost_button(ui, "Sıfır Noktası Kalibrasyonunu Temizle").clicked() {
                        app.settings.zero_offsets = vec![0; MATRIX_SIZE];
                        let _ = app.settings.save(&app.paths);
                        app.push_toast("Sıfır noktası kaydırmaları sıfırlandı", false);
                    }
                });
            });

            ui.add_space(14.0);

            ui.allocate_ui_with_layout(egui::vec2(half, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                theme::subcard_full(ui, |ui| {
                    theme::eyebrow(ui, "TEMA, VURGU RENGİ VE KEYCAP RENK TEMASI");
                    let mut theme_changed = false;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Pencere Modu:").color(TEXT2));
                        if widgets::segmented(
                            ui,
                            &mut app.settings.dark_theme,
                            &[(true, "Karanlık (Obsidyen)"), (false, "Aydınlık")],
                            YELLOW,
                        ) {
                            theme_changed = true;
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Ana Vurgu:").color(TEXT2));
                        for (lbl, hex, col) in [
                            ("Wootility Yellow", "#FACC15", YELLOW),
                            ("Ice Cyan", "#38BDF8", CYAN),
                            ("Tachyon Purple", "#A855F7", PURPLE),
                            ("Karus Crimson", "#EF4444", RED),
                            ("Emerald", "#22C55E", GREEN),
                        ] {
                            let active = app.settings.accent_hex.eq_ignore_ascii_case(hex);
                            if theme::chip(ui, lbl, active, col).clicked() {
                                app.settings.accent_hex = hex.into();
                                theme_changed = true;
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Keycap Teması:").color(TEXT2));
                        for kt in KeycapTheme::ALL {
                            let active = app.settings.keycap_theme == kt;
                            if theme::chip(ui, kt.label(), active, YELLOW).clicked() {
                                app.settings.keycap_theme = kt;
                                let _ = app.settings.save(&app.paths);
                            }
                        }
                    });
                    if theme_changed {
                        app.theme_dirty = true;
                        let _ = app.settings.save(&app.paths);
                    }
                });
            });
        });
    });
}
