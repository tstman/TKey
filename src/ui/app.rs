//! Main eframe/egui application shell with Wootility v5 layout:
//! 68px icon rail, 48px compact profile & apply top bar, Win11 dark title bar,
//! and pure-hardware HID + passive foreground auto-profile polling.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Pos2, Rect, RichText, Sense, Stroke, StrokeKind};

use crate::api::{ApiCommand, ApiStatusSnapshot, LocalApiServer};
use crate::audio::visualizer::{render_spectrum_colors, AudioFrame};
use crate::audio::AudioVisualizer;
use crate::config::backup::{
    list_backups, list_exports, load_backup, save_user_backup, save_with_prefix, BackupDiffSummary,
    BackupEntry, KbSnapshot,
};
use crate::config::profile::{
    evaluate_rappy_snappy, fn_f1_f8_actions, load_profiles, productivity_fn_actions, DksBinding,
    GameProfile, Lighting, MacroDef, ModTapBinding, Performance, PlayMode, ProfilesFile,
    RappyPairState, RemapAction, TachyonState,
};
use crate::config::windows_integration::is_autostart_enabled;
use crate::config::zip_backup::{export_data_zip, factory_reset_data, restore_data_zip};
use crate::config::{load_keymap, AppSettings, DynamicRgbMode, Keymap, Paths, MATRIX_SIZE};
use crate::hid::device::{list_interfaces, DeviceConfig, InterfaceInfo};
use crate::hid::peripherals::{DexBatteryStatus, PeripheralMonitor};
use crate::hid::protocol::VersionInfo;
use crate::hid::safety::{
    analyze_health, find_conflicts, HealthReport, ProcessInfo, WobbleScan,
};
use crate::hid::{ConnectionStatus, HidHandle, RawEntry};
use crate::idle_rgb::{query_windows_idle_and_lock, IdleRgbState};
use crate::lighting::ambilight::{should_pause_ambilight, AmbilightEngine};
use crate::lighting::hw_preview::{
    export_theme_json, import_theme_json_file, render_hardware_preview_into, LightingJsonTheme,
};
use crate::lighting::{pick_open_file, pick_save_file};
use crate::macro_engine::{current_tr_time, EventScheduler, UpcomingEvent, WindowWatcher};
use crate::perf_pro::{
    apply_selective_scan_priority, evaluate_rebound_guard, high_scan_indices_for_profile,
    AutoZeroDriftTracker, PollingStats, PollingVerifier, ReboundKeyState, SystemPerfGuard,
};
use crate::ui::icons::{self, IconKind};
use crate::ui::keyboard_view::Selection;
use crate::ui::osd::OsdOverlay;
use crate::ui::tabs;
use crate::ui::theme;
use crate::ui::tray::{Tray, TrayAction};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerfSubTab {
    TriggerAndPolling,
    CombatAndSocd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemapSubTab {
    LayerAndPalette,
    DksAndModTap,
    HardwareMacros,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileSubTab {
    ProfilesAndAuto,
    ShareAndCycle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveSubTab {
    SensorAndScope,
    HealthAndRhythm,
    PollingVerifier,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagSubTab {
    ThemeAndAutomation,
    BackupsAndZip,
    OsdApiAndDiagnostics,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Performance,
    Lighting,
    RemapMacros,
    Profiles,
    LiveCalibration,
    Diagnostics,
}

impl Tab {
    pub const ALL: [Tab; 6] = [
        Tab::Performance,
        Tab::Lighting,
        Tab::RemapMacros,
        Tab::Profiles,
        Tab::LiveCalibration,
        Tab::Diagnostics,
    ];

    pub fn from_index(idx: usize) -> Self {
        Self::ALL.get(idx).copied().unwrap_or(Tab::Performance)
    }

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|t| *t == self).unwrap_or(0)
    }

    pub fn label(self) -> &'static str {
        match self {
            Tab::Performance => "Performans & Tetikleme",
            Tab::Lighting => "Aydınlatma (RGB)",
            Tab::RemapMacros => "Tuş Atama (Remap)",
            Tab::Profiles => "Oyun Profilleri",
            Tab::LiveCalibration => "Canlı Test & Kalibrasyon",
            Tab::Diagnostics => "Yedek & Ayarlar",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Tab::Performance => "Perf",
            Tab::Lighting => "RGB",
            Tab::RemapMacros => "Remap",
            Tab::Profiles => "Profil",
            Tab::LiveCalibration => "Test",
            Tab::Diagnostics => "Ayar",
        }
    }

    pub fn icon(self) -> IconKind {
        match self {
            Tab::Performance => IconKind::Perf,
            Tab::Lighting => IconKind::Rgb,
            Tab::RemapMacros => IconKind::Remap,
            Tab::Profiles => IconKind::Profiles,
            Tab::LiveCalibration => IconKind::Live,
            Tab::Diagnostics => IconKind::Settings,
        }
    }
}

pub enum JobReply {
    Snapshot(Receiver<Result<KbSnapshot, String>>),
    PerformanceWrite(Receiver<Result<Performance, String>>),
    LightWrite(Receiver<Result<Lighting, String>>),
    ColorsWrite(Receiver<Result<(), String>>),
    KeyActionsWrite(Receiver<Result<(), String>>),
    MacroWrite(u8, Receiver<Result<MacroDef, String>>),
    MacroRead(u8, Receiver<Result<MacroDef, String>>),
    RateWrite(u32, Receiver<Result<u32, String>>),
    ProfileSelect(u8, Receiver<Result<u8, String>>),
    Wobble(Receiver<Result<WobbleScan, String>>),
    Probe(Receiver<Result<VersionInfo, String>>),
    Restore(Receiver<Result<(), String>>),
    ManualBackupRead(Receiver<Result<KbSnapshot, String>>),
    SocdWrite(Receiver<Result<(), String>>),
    SocdRead(Receiver<Result<[u8; MATRIX_SIZE], String>>),
}

pub struct PendingJob {
    pub label: String,
    pub reply: JobReply,
}

#[derive(Clone, Debug)]
pub struct ProfileWriteOverlay {
    pub profile_name: String,
    pub source_label: String,
    pub rate_label: String,
    pub total_jobs: usize,
    pub completed_jobs: usize,
    pub tracked_labels: VecDeque<String>,
    pub step_label: String,
    pub perf_progress: Option<Arc<AtomicU8>>,
    pub started_at: Instant,
    pub finished_at: Option<Instant>,
    pub error: Option<String>,
    pub already_synced: bool,
}

impl ProfileWriteOverlay {
    pub fn percent(&self) -> u8 {
        if self.finished_at.is_some() {
            return if self.error.is_some() { self.completed_jobs_pct() } else { 100 };
        }
        if self.total_jobs == 0 {
            return 100;
        }
        let job_unit = 100.0 / self.total_jobs as f32;
        let base = self.completed_jobs as f32 * job_unit;
        let active_frac = if let Some(p) = &self.perf_progress {
            let v = p.load(Ordering::Relaxed);
            if v < 100 {
                v as f32 / 100.0
            } else {
                0.0
            }
        } else {
            // Smooth visual progression for quick single-packet HID commands (WinKey / Light / Fn / Rate)
            let secs = self.started_at.elapsed().as_secs_f32();
            (secs / 0.65).clamp(0.15, 0.85)
        };
        (base + active_frac * job_unit).round().clamp(4.0, 98.0) as u8
    }

    fn completed_jobs_pct(&self) -> u8 {
        self.completed_jobs
            .saturating_mul(100)
            .checked_div(self.total_jobs)
            .map_or(100, |v| v.min(99)) as u8
    }

    pub fn advance_job(&mut self, label: &str, err: Option<String>) {
        let Some(pos) = self.tracked_labels.iter().position(|l| l == label) else {
            return;
        };
        self.tracked_labels.remove(pos);
        if let Some(msg) = err {
            self.error = Some(msg);
            self.step_label = "Klavye yazımı sırasında hata oluştu".into();
            self.finished_at = Some(Instant::now());
            return;
        }
        self.completed_jobs = self.completed_jobs.saturating_add(1).min(self.total_jobs.max(1));
        if self.tracked_labels.is_empty() {
            if self.finished_at.is_none() {
                self.finished_at = Some(Instant::now());
            }
            self.step_label = "Tüm ayarlar doğrulandı ve klavye belleğine yazıldı!".into();
        } else if let Some(next_lbl) = self.tracked_labels.front() {
            self.step_label = format!("İşleniyor: {next_lbl}…");
        }
    }
}

#[derive(Clone)]
pub enum ConfirmAction {
    ApplySafeFix(Performance),
    RestoreBackup {
        path: PathBuf,
        label: String,
        preview: Result<BackupDiffSummary, String>,
        dry_run_only: bool,
    },
    FactoryReset,
}

type FileDialogSlot = (FileDialogAction, Receiver<Result<Option<PathBuf>, String>>);
type StartupScanResult = (Vec<InterfaceInfo>, Vec<ProcessInfo>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileDialogAction {
    ImportThemeJson,
    ExportThemeJson,
    ExportZipBackup,
    ImportZipBackup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ProfileSource {
    #[default]
    Manual,
    AutoExe,
    ShortcutCycle,
    LocalApi,
    HotPlug,
}

impl ProfileSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Manual => "Manuel",
            Self::AutoExe => "Otomatik (.exe)",
            Self::ShortcutCycle => "Kısayol",
            Self::LocalApi => "Yerel API",
            Self::HotPlug => "Hot-Plug",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct RhythmTrainerState {
    pub a_down: bool,
    pub d_down: bool,
    pub last_a_rel: Option<Instant>,
    pub last_d_rel: Option<Instant>,
    /// `(direction_label, signed_ms)` where negative = overlap, positive = release-to-press gap
    pub strafe_samples: VecDeque<(String, i64)>,
    pub ko_prev_down: [bool; 4], // keys: 3, 4, 7, 8
    pub ko_last_tap: Option<(u8, Instant)>,
    pub ko_samples: VecDeque<(String, u128)>,
}

impl RhythmTrainerState {
    pub fn update(&mut self, pressed: &HashSet<u8>) {
        let now = Instant::now();
        let a_now = pressed.contains(&9);
        let d_now = pressed.contains(&21);

        if self.a_down && !a_now {
            self.last_a_rel = Some(now);
        }
        if self.d_down && !d_now {
            self.last_d_rel = Some(now);
        }
        if !self.a_down && a_now {
            if d_now {
                self.push_strafe("D→A", -10);
            } else if let Some(rel) = self.last_d_rel {
                let gap = now.duration_since(rel).as_millis() as i64;
                if gap <= 800 {
                    self.push_strafe("D→A", gap);
                }
            }
        }
        if !self.d_down && d_now {
            if a_now {
                self.push_strafe("A→D", -10);
            } else if let Some(rel) = self.last_a_rel {
                let gap = now.duration_since(rel).as_millis() as i64;
                if gap <= 800 {
                    self.push_strafe("A→D", gap);
                }
            }
        }
        self.a_down = a_now;
        self.d_down = d_now;

        // Knight Online 3 (19), 4 (25), 7 (43), 8 (49) rhythm tracking
        let ko_keys = [(19u8, "3"), (25, "4"), (43, "7"), (49, "8")];
        for (slot, &(kidx, lbl)) in ko_keys.iter().enumerate() {
            let is_down = pressed.contains(&kidx);
            if !self.ko_prev_down[slot] && is_down {
                if let Some((prev_k, prev_at)) = self.ko_last_tap {
                    let dt = now.duration_since(prev_at).as_millis();
                    if dt > 15 && dt <= 1500 && prev_k != kidx {
                        let prev_lbl = ko_keys.iter().find(|&&(i, _)| i == prev_k).map(|x| x.1).unwrap_or("?");
                        self.ko_samples.push_front((format!("{prev_lbl}→{lbl}"), dt));
                        while self.ko_samples.len() > 14 {
                            self.ko_samples.pop_back();
                        }
                    }
                }
                self.ko_last_tap = Some((kidx, now));
            }
            self.ko_prev_down[slot] = is_down;
        }
    }

    fn push_strafe(&mut self, dir: &str, gap_ms: i64) {
        self.strafe_samples.push_front((dir.to_string(), gap_ms));
        while self.strafe_samples.len() > 12 {
            self.strafe_samples.pop_back();
        }
    }

    pub fn strafe_consistency_pct(&self) -> u8 {
        if self.strafe_samples.is_empty() {
            return 100;
        }
        let good = self
            .strafe_samples
            .iter()
            .filter(|(_, ms)| ms.abs() <= 25)
            .count();
        ((good * 100) / self.strafe_samples.len()).min(100) as u8
    }

    pub fn ko_avg_ms(&self) -> Option<u128> {
        if self.ko_samples.is_empty() {
            return None;
        }
        let sum: u128 = self.ko_samples.iter().map(|(_, dt)| *dt).sum();
        Some(sum / self.ko_samples.len() as u128)
    }

    pub fn clear(&mut self) {
        self.strafe_samples.clear();
        self.ko_samples.clear();
        self.ko_last_tap = None;
    }
}

#[derive(Clone, Debug)]
pub struct MacroEditorState {
    pub hardware_slot: u8,
    pub remap_layer_fn: bool,
    pub remap_kind: RemapKind,
    pub remap_hid: u8,
    pub remap_media: u8,
    pub remap_macro_slot: u8,
    pub remap_macro_play: PlayMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemapKind {
    Key,
    Media,
    Macro,
    Disabled,
}

impl Default for MacroEditorState {
    fn default() -> Self {
        Self {
            hardware_slot: 0,
            remap_layer_fn: false,
            remap_kind: RemapKind::Key,
            remap_hid: 58, // F1
            remap_media: 233,
            remap_macro_slot: 0,
            remap_macro_play: PlayMode::Once,
        }
    }
}

#[derive(Clone, Debug)]
pub struct CalibrationState {
    pub queue: Vec<String>,
    pub cursor: usize,
    pub saw_rest: bool,
    pub waiting_release: bool,
    pub last_message: String,
    pub changed: usize,
    pub updated: Keymap,
    pub next_poll: Instant,
}

#[derive(Clone, Debug)]
pub struct ZeroCalState {
    pub started: Instant,
    pub max_idle: [u16; MATRIX_SIZE],
    pub samples: usize,
}

pub struct App {
    pub paths: Paths,
    pub keymap: Keymap,
    pub settings: AppSettings,
    pub profiles: ProfilesFile,
    pub perf: Performance,
    pub perf_baseline: Performance,
    pub light: Lighting,
    pub base_colors: Vec<[u8; 3]>,
    pub colors: Vec<[u8; 3]>,
    pub keymap_actions: Vec<[u8; 4]>,
    pub fn_actions: Vec<[u8; 4]>,
    pub hw_macros: Vec<MacroDef>,
    pub hw_profile: u8,
    pub poll_rate: Option<u32>,
    pub snap_partners: [u8; MATRIX_SIZE],

    pub live: [u16; MATRIX_SIZE],
    pub peak_live: [u16; MATRIX_SIZE],
    pub live_active: bool,
    pub health: HealthReport,
    pub drift: HashMap<u8, u16>,
    pub selection: Selection,
    pub drag_origin: Option<u8>,
    pub tab: Tab,
    pub show_about: bool,
    pub dwm_applied: bool,

    pub hid: HidHandle,
    pub status: ConnectionStatus,
    pub raw: Vec<RawEntry>,
    pub raw_filter: String,
    pub watcher: WindowWatcher,
    pub tray: Option<Tray>,
    pub toast: VecDeque<(String, Instant, bool)>,
    pub pending: Vec<PendingJob>,
    pub confirm: Option<ConfirmAction>,

    pub active_auto_profile: Option<String>,
    pub selected_profile_name: String,
    pub profile_edit_name: String,
    pub profile_edit_exe: String,
    pub profile_edit_rate: Option<u32>,
    pub profile_edit_fn_f1_f8: bool,
    pub last_foreground: String,

    pub macro_editor: MacroEditorState,
    pub calibration: Option<CalibrationState>,
    pub calibration_rx: Option<Receiver<Result<[u16; MATRIX_SIZE], String>>>,

    pub backups: Vec<BackupEntry>,
    pub exports: Vec<PathBuf>,
    pub interfaces: Vec<InterfaceInfo>,
    pub conflicts: Vec<ProcessInfo>,
    pub last_snapshot: Option<KbSnapshot>,
    pub initial_snapshot_requested: bool,
    /// True only after a full snapshot from the current connection has been applied.
    pub snapshot_ready: bool,
    /// Baseline is stale after a reconnect / device reset and must be rewritten.
    pub perf_baseline_valid: bool,
    /// Profile requested while the initial snapshot was still pending.
    pub pending_profile_apply: Option<(GameProfile, bool, ProfileSource)>,
    /// Debounced profiles.json write (1 s after the last edit).
    pub profile_save_due: Option<Instant>,
    /// Lighting preview only needs recomputing when inputs change or an effect animates.
    pub hw_preview_dirty: bool,
    /// Window size to restore after leaving mini mode.
    pub pre_mini_size: Option<[f32; 2]>,

    pub draft_actuation: u16,
    pub draft_release: u16,
    pub draft_rt_on: bool,
    pub draft_rt_press: u16,
    pub draft_rt_lift: u16,
    pub draft_dead: u16,
    pub draft_color: [u8; 3],
    pub continuous_rt: bool,
    pub win_lock_toggle: bool,
    pub socd_key_a: u8,
    pub socd_key_b: u8,
    pub hidden_to_tray: bool,
    pub should_quit: bool,
    pub focus_live_running: bool,
    pub os_pressed: HashSet<u8>,
    pub prev_pressed: HashSet<u8>,
    pub last_keystroke: Option<(u8, Instant, u16)>,
    pub last_tap_instant: Option<Instant>,

    // Flagship monitors & UI tools
    pub peripherals: PeripheralMonitor,
    pub dex_battery: Option<DexBatteryStatus>,
    pub event_scheduler: EventScheduler,
    pub tr_upcoming: UpcomingEvent,
    pub tr_clock: String,
    pub event_rgb_restore: Option<(Instant, Lighting)>,

    pub osc_samples: VecDeque<(u16, bool)>,
    pub keystroke_log: VecDeque<(String, u8, u16, u128)>,
    pub heatmap_counts: [u32; MATRIX_SIZE],
    pub show_heatmap: bool,
    pub brush_mode: bool,
    pub drag_palette: Option<(String, RemapAction)>,

    pub dks_draft: DksBinding,
    pub modtap_draft: ModTapBinding,
    pub zero_cal: Option<ZeroCalState>,

    pub cmd_palette_open: bool,
    pub cmd_query: String,
    pub mini_mode: bool,
    pub theme_dirty: bool,

    pub audio_viz: AudioVisualizer,
    pub viz_frame: AudioFrame,
    pub viz_preview_colors: Vec<[u8; 3]>,
    pub layer_preview_colors: Vec<[u8; 3]>,
    pub layer_last_fn_active: Option<bool>,
    pub reactive_levels: [f32; MATRIX_SIZE],
    pub ripple_events: Vec<(f32, f32, Instant)>,
    pub tachyon: TachyonState,
    pub hw_preview_colors: Vec<[u8; 3]>,
    pub hw_preview_started: Instant,
    pub hw_effect_filter: usize,
    pub file_dialog_rx: Option<FileDialogSlot>,
    pub startup_scan_rx: Option<Receiver<StartupScanResult>>,
    pub rappy_states: Vec<RappyPairState>,
    pub osl_armed: bool,
    pub fn_prev_held: bool,
    pub fn_saw_combo: bool,
    pub layer_locked: bool,
    pub lock_combo_prev: bool,
    pub cycle_combo_prev: bool,
    pub share_code_input: String,
    pub switch_idle_max: [u16; MATRIX_SIZE],
    pub autostart_enabled: bool,
    pub had_ever_connected: bool,
    pub hotplug_reconnect_count: u32,
    pub last_tick_at: Instant,
    pub hw_loaded_profile_name: String,
    pub hw_loaded_source: ProfileSource,
    pub last_hw_write_at: Option<String>,
    pub ambilight: AmbilightEngine,
    pub ambilight_preview_colors: Vec<[u8; 3]>,
    pub ambilight_paused_reason: Option<&'static str>,
    pub osd: OsdOverlay,
    pub api_server: LocalApiServer,
    pub api_last_err: Option<String>,
    pub idle_rgb: IdleRgbState,
    pub idle_last_poll: Instant,
    pub rhythm_trainer: RhythmTrainerState,
    pub perf_auto_sync_due: Option<Instant>,
    pub light_auto_sync_due: Option<Instant>,
    pub colors_auto_sync_due: Option<Instant>,
    pub sys_perf_guard: SystemPerfGuard,
    pub auto_drift: AutoZeroDriftTracker,
    pub polling_verifier: PollingVerifier,
    pub polling_stats: PollingStats,
    pub rebound_states: HashMap<u8, ReboundKeyState>,
    pub rebound_suppressed_count: u32,
    pub game_boost_active: bool,
    pub perf_subtab: PerfSubTab,
    pub remap_subtab: RemapSubTab,
    pub profile_subtab: ProfileSubTab,
    pub live_subtab: LiveSubTab,
    pub diag_subtab: DiagSubTab,
    pub pending_auto_exe: Option<(String, Instant)>,
    pub hw_custom_mode_active: bool,
    // Performance caches & zero-scroll pagination indices
    pub cached_keymap_indices: Vec<u8>,
    pub cached_dirty_keys: HashSet<u8>,
    pub cached_scan_focus: (String, bool, HashSet<u8>),
    pub last_tray_tooltip: String,
    pub event_last_poll: Instant,
    pub api_last_push: Instant,
    pub macro_page: usize,
    pub backup_page: usize,
    pub raw_page: usize,
    pub write_overlay: Option<ProfileWriteOverlay>,
    // Instant live switch cutaway simulator state
    pub sim_key_idx: Option<u8>,
    pub sim_travel_mm: f32,
    pub sim_last_step: Instant,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, dry_run: bool, minimized: bool) -> Self {
        let paths = Paths::discover();
        let _ = paths.ensure();
        let mut settings = AppSettings::load(&paths);
        let accent = theme::parse_hex_color(&settings.accent_hex);
        theme::apply_visuals_with(&cc.egui_ctx, settings.dark_theme, accent);

        let start_live = settings.start_live;
        let keymap = load_keymap(&paths).unwrap_or_else(|e| {
            tracing::error!("keymap fallback failed: {e}");
            serde_json::from_str(include_str!("../../assets/keymap_kb900l.json"))
                .expect("embedded keymap must parse")
        });
        let profiles = load_profiles(&paths, &mut settings).unwrap_or_default();

        let vid = keymap.usb.vid_u16().unwrap_or(0x3151);
        let pid = keymap.usb.pid_u16().unwrap_or(0x502D);
        let config = DeviceConfig {
            paths: paths.clone(),
            vid,
            pid,
            dry_run,
            valid_indices: keymap.indices(),
            fn_index: keymap.fn_index(),
            model: keymap.model.clone(),
        };
        let hid = HidHandle::spawn(config);
        let status = hid.status();

        let watcher = WindowWatcher::spawn();
        let peripherals = PeripheralMonitor::spawn();
        let audio_viz = AudioVisualizer::spawn();
        let (_, tr_min, tr_clock) = current_tr_time();
        let initial_colors = settings
            .saved_per_key_colors
            .clone()
            .filter(|v| v.len() == MATRIX_SIZE)
            .unwrap_or_else(|| vec![[0xFA, 0xCC, 0x15]; MATRIX_SIZE]);
        let mut event_scheduler = EventScheduler::default();
        let (tr_upcoming, _) = event_scheduler.tick(0, tr_min);

        let mut toast = VecDeque::new();
        let tray = match Tray::new(settings.auto_enabled) {
            Ok(t) => Some(t),
            Err(e) => {
                tracing::warn!("tray disabled: {e}");
                toast.push_back((format!("Tray icon unavailable: {e}"), Instant::now(), false));
                None
            }
        };

        let perf = Performance::default();
        let health = analyze_health(&keymap, &perf, &HashMap::new());
        let def_prof = profiles.default_profile().cloned().unwrap_or_default();
        let selected_profile_name = def_prof.name.clone();
        let profile_edit_exe = def_prof.exe.clone();
        let profile_edit_rate = def_prof.rate;
        let profile_edit_fn_f1_f8 = def_prof.fn_f1_f8;

        let backups = list_backups(&paths);
        let exports = list_exports(&paths);
        let interfaces = Vec::new();
        let conflicts = Vec::new();
        let (scan_tx, scan_rx) = std::sync::mpsc::channel();
        let scan_patterns = settings.conflict_patterns.clone();
        std::thread::Builder::new()
            .name("kb900l-startup-scan".into())
            .spawn(move || {
                let ifaces = list_interfaces(vid, pid).unwrap_or_default();
                let procs = find_conflicts(&scan_patterns);
                let _ = scan_tx.send((ifaces, procs));
            })
            .ok();
        let tab = Tab::from_index(settings.last_tab);
        let cached_keymap_indices = keymap.indices();
        let scan_focus_init = high_scan_indices_for_profile(Some(&def_prof));
        let scan_focus_key = (def_prof.name.clone(), def_prof.high_scan_enabled, scan_focus_init);

        let mut app = Self {
            paths,
            keymap,
            settings,
            profiles,
            perf_baseline: perf.clone(),
            perf,
            light: Lighting::default(),
            base_colors: initial_colors.clone(),
            colors: initial_colors.clone(),
            keymap_actions: vec![[0, 0, 0, 0]; MATRIX_SIZE],
            fn_actions: vec![[0, 0, 0, 0]; MATRIX_SIZE],
            hw_macros: (0..8).map(|_| MacroDef::default()).collect(),
            hw_profile: 0,
            poll_rate: None,
            snap_partners: [255; MATRIX_SIZE],
            live: [0; MATRIX_SIZE],
            peak_live: [0; MATRIX_SIZE],
            live_active: false,
            health,
            drift: HashMap::new(),
            selection: Selection::default(),
            drag_origin: None,
            tab,
            show_about: false,
            dwm_applied: false,
            hid,
            status,
            raw: Vec::new(),
            raw_filter: String::new(),
            watcher,
            tray,
            toast,
            pending: Vec::new(),
            confirm: None,
            active_auto_profile: None,
            selected_profile_name: selected_profile_name.clone(),
            profile_edit_name: selected_profile_name,
            profile_edit_exe,
            profile_edit_rate,
            profile_edit_fn_f1_f8,
            last_foreground: String::new(),
            macro_editor: MacroEditorState::default(),
            calibration: None,
            calibration_rx: None,
            backups,
            exports,
            interfaces,
            conflicts,
            last_snapshot: None,
            initial_snapshot_requested: false,
            snapshot_ready: false,
            perf_baseline_valid: false,
            pending_profile_apply: None,
            profile_save_due: None,
            hw_preview_dirty: true,
            pre_mini_size: None,
            draft_actuation: 150,
            draft_release: 150,
            draft_rt_on: false,
            draft_rt_press: 20,
            draft_rt_lift: 20,
            draft_dead: 10,
            draft_color: [0xFA, 0xCC, 0x15],
            continuous_rt: false,
            win_lock_toggle: false,
            socd_key_a: 9,
            socd_key_b: 21,
            hidden_to_tray: minimized,
            should_quit: false,
            focus_live_running: start_live,
            os_pressed: HashSet::new(),
            prev_pressed: HashSet::new(),
            last_keystroke: None,
            last_tap_instant: None,
            peripherals,
            dex_battery: None,
            event_scheduler,
            tr_upcoming,
            tr_clock,
            event_rgb_restore: None,
            osc_samples: VecDeque::with_capacity(128),
            keystroke_log: VecDeque::with_capacity(12),
            heatmap_counts: [0; MATRIX_SIZE],
            show_heatmap: false,
            brush_mode: false,
            drag_palette: None,
            dks_draft: DksBinding::default(),
            modtap_draft: ModTapBinding::default(),
            zero_cal: None,
            cmd_palette_open: false,
            cmd_query: String::new(),
            mini_mode: false,
            theme_dirty: true,
            audio_viz,
            viz_frame: AudioFrame::default(),
            viz_preview_colors: vec![[0, 0, 0]; MATRIX_SIZE],
            layer_preview_colors: vec![[0, 0, 0]; MATRIX_SIZE],
            layer_last_fn_active: None,
            reactive_levels: [0.0; MATRIX_SIZE],
            ripple_events: Vec::new(),
            tachyon: TachyonState::default(),
            hw_preview_colors: initial_colors.clone(),
            hw_preview_started: Instant::now(),
            hw_effect_filter: 0,
            file_dialog_rx: None,
            startup_scan_rx: Some(scan_rx),
            rappy_states: Vec::new(),
            osl_armed: false,
            fn_prev_held: false,
            fn_saw_combo: false,
            layer_locked: false,
            lock_combo_prev: false,
            cycle_combo_prev: false,
            share_code_input: String::new(),
            switch_idle_max: [0; MATRIX_SIZE],
            autostart_enabled: is_autostart_enabled(),
            had_ever_connected: false,
            hotplug_reconnect_count: 0,
            last_tick_at: Instant::now(),
            hw_loaded_profile_name: def_prof.name,
            hw_loaded_source: ProfileSource::Manual,
            last_hw_write_at: None,
            ambilight: AmbilightEngine::spawn(),
            ambilight_preview_colors: vec![[0, 0, 0]; MATRIX_SIZE],
            ambilight_paused_reason: None,
            osd: OsdOverlay::spawn(),
            api_server: LocalApiServer::new(),
            api_last_err: None,
            idle_rgb: IdleRgbState::default(),
            idle_last_poll: Instant::now() - Duration::from_secs(10),
            rhythm_trainer: RhythmTrainerState::default(),
            perf_auto_sync_due: None,
            light_auto_sync_due: None,
            colors_auto_sync_due: None,
            sys_perf_guard: SystemPerfGuard::default(),
            auto_drift: AutoZeroDriftTracker::default(),
            polling_verifier: PollingVerifier::default(),
            polling_stats: PollingStats::default(),
            rebound_states: HashMap::new(),
            rebound_suppressed_count: 0,
            game_boost_active: false,
            perf_subtab: PerfSubTab::TriggerAndPolling,
            remap_subtab: RemapSubTab::LayerAndPalette,
            profile_subtab: ProfileSubTab::ProfilesAndAuto,
            live_subtab: LiveSubTab::SensorAndScope,
            diag_subtab: DiagSubTab::ThemeAndAutomation,
            pending_auto_exe: None,
            hw_custom_mode_active: false,
            cached_keymap_indices,
            cached_dirty_keys: HashSet::new(),
            cached_scan_focus: scan_focus_key,
            last_tray_tooltip: String::new(),
            event_last_poll: Instant::now() - Duration::from_secs(5),
            api_last_push: Instant::now() - Duration::from_secs(5),
            macro_page: 0,
            backup_page: 0,
            raw_page: 0,
            write_overlay: None,
            sim_key_idx: None,
            sim_travel_mm: 0.0,
            sim_last_step: Instant::now(),
        };

        app.tachyon = app.settings.tachyon.clone();
        app.hid.set_read_only(app.settings.tournament_mode);
        if app.settings.api_enabled && app.settings.api_token.trim().is_empty() {
            app.settings.api_token = crate::api::generate_token();
            let _ = app.settings.save(&app.paths);
        }
        if app.settings.start_live {
            app.live_active = true;
            app.hid.set_live(true);
        }
        if app.status.connected {
            app.request_snapshot();
        }
        app
    }

    pub fn push_toast(&mut self, msg: impl Into<String>, error: bool) {
        self.toast.push_back((msg.into(), Instant::now(), error));
        while self.toast.len() > 5 {
            self.toast.pop_front();
        }
    }

    pub fn push_status_toast(&mut self, tag: &str, msg: impl Into<String>, error: bool) {
        self.toast.retain(|(m, _, _)| !m.contains(tag));
        self.push_toast(msg, error);
    }

    pub fn dirty_key_indices(&self) -> HashSet<u8> {
        let mut out = HashSet::new();
        for &idx in &self.cached_keymap_indices {
            let i = idx as usize;
            if i >= MATRIX_SIZE {
                continue;
            }
            if self.perf.actuation[i] != self.perf_baseline.actuation[i]
                || self.perf.release[i] != self.perf_baseline.release[i]
                || self.perf.rt_press[i] != self.perf_baseline.rt_press[i]
                || self.perf.rt_lift[i] != self.perf_baseline.rt_lift[i]
                || self.perf.dead[i] != self.perf_baseline.dead[i]
                || self.perf.mode[i] != self.perf_baseline.mode[i]
            {
                out.insert(idx);
            }
        }
        out
    }

    pub fn refresh_dirty_keys(&mut self) {
        self.cached_dirty_keys.clear();
        for &idx in &self.cached_keymap_indices {
            let i = idx as usize;
            if i >= MATRIX_SIZE {
                continue;
            }
            if self.perf.actuation[i] != self.perf_baseline.actuation[i]
                || self.perf.release[i] != self.perf_baseline.release[i]
                || self.perf.rt_press[i] != self.perf_baseline.rt_press[i]
                || self.perf.rt_lift[i] != self.perf_baseline.rt_lift[i]
                || self.perf.dead[i] != self.perf_baseline.dead[i]
                || self.perf.mode[i] != self.perf_baseline.mode[i]
            {
                self.cached_dirty_keys.insert(idx);
            }
        }
    }

    pub fn request_snapshot(&mut self) {
        self.snapshot_ready = false;
        if let Some(rx) = self
            .hid
            .read_snapshot(self.keymap.indices(), self.keymap.model.clone())
        {
            self.initial_snapshot_requested = true;
            self.pending.push(PendingJob {
                label: "Senkronize ediliyor".into(),
                reply: JobReply::Snapshot(rx),
            });
        }
        if let Some(rx) = self.hid.read_snap_partner() {
            self.pending.push(PendingJob {
                label: "SOCD okunuyor".into(),
                reply: JobReply::SocdRead(rx),
            });
        }
    }

    fn write_current_perf(&mut self) {
        self.write_current_perf_with_overlay(false);
    }

    fn write_current_perf_with_overlay(&mut self, show_overlay: bool) {
        if self.settings.tournament_mode {
            return;
        }
        if self.status.connected && !self.snapshot_ready {
            // Never build a 126-entry payload before the ghost baseline exists.
            // Keep the edit queued and ask for a snapshot once.
            self.perf_auto_sync_due = Some(Instant::now() + Duration::from_millis(250));
            if !self.initial_snapshot_requested {
                self.request_snapshot();
            }
            return;
        }
        let perf = self.perf.clone();
        let prog = Arc::new(AtomicU8::new(0));
        let baseline = if self.perf_baseline_valid {
            Some(self.perf_baseline.clone())
        } else {
            None
        };
        if let Some(rx) = self.hid.write_performance_diff_with_progress(
            perf,
            baseline,
            self.cached_keymap_indices.clone(),
            Some(prog.clone()),
        ) {
            let lbl = format!("{} performans tabloları", self.selected_profile_name);
            self.pending.push(PendingJob {
                label: lbl.clone(),
                reply: JobReply::PerformanceWrite(rx),
            });
            if show_overlay {
                let mut q = VecDeque::new();
                q.push_back(lbl);
                self.write_overlay = Some(ProfileWriteOverlay {
                    profile_name: self.selected_profile_name.clone(),
                    source_label: "Manuel".into(),
                    rate_label: self
                        .poll_rate
                        .map(|r| format!("{r} Hz"))
                        .unwrap_or_else(|| "Aktif".into()),
                    total_jobs: 1,
                    completed_jobs: 0,
                    tracked_labels: q,
                    step_label: "Seyahat & Rapid Trigger tabloları yazılıyor…".into(),
                    perf_progress: Some(prog),
                    started_at: Instant::now(),
                    finished_at: None,
                    error: None,
                    already_synced: false,
                });
            }
        } else if show_overlay {
            self.write_overlay = Some(ProfileWriteOverlay {
                profile_name: self.selected_profile_name.clone(),
                source_label: "Manuel".into(),
                rate_label: self
                    .poll_rate
                    .map(|r| format!("{r} Hz"))
                    .unwrap_or_else(|| "Aktif".into()),
                total_jobs: 0,
                completed_jobs: 0,
                tracked_labels: VecDeque::new(),
                step_label: "Tüm ayarlar zaten klavye belleğinde güncel!".into(),
                perf_progress: None,
                started_at: Instant::now(),
                finished_at: Some(Instant::now()),
                error: None,
                already_synced: true,
            });
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        if let Some(rx) = self.startup_scan_rx.take() {
            match rx.try_recv() {
                Ok((ifaces, procs)) => {
                    self.interfaces = ifaces;
                    self.conflicts = procs;
                }
                Err(TryRecvError::Empty) => {
                    self.startup_scan_rx = Some(rx);
                }
                Err(TryRecvError::Disconnected) => {}
            }
        }
        if self.last_tick_at.elapsed() >= Duration::from_secs(5)
            && self.settings.hotplug_auto_reconnect
        {
            self.hid.reconnect();
        }
        self.last_tick_at = Instant::now();

        let was_connected = self.status.connected;
        self.status = self.hid.status();
        if self.status.connected && !was_connected {
            let reconnected = self.had_ever_connected;
            self.had_ever_connected = true;
            if reconnected {
                self.hotplug_reconnect_count = self.hotplug_reconnect_count.saturating_add(1);
            }
            // Snapshot first: profile writes are queued until the ghost-slot
            // baseline from this connection has been captured.
            self.request_snapshot();
            if reconnected
                && self.settings.hotplug_auto_reconnect
                && self.settings.auto_reapply_on_reconnect
            {
                if let Some(p) = self.profiles.find(&self.selected_profile_name).cloned() {
                    self.apply_profile_to_keyboard_with_source(&p, true, ProfileSource::HotPlug);
                    self.push_toast(
                        format!("Hot-Plug: {} snapshot sonrası yeniden yüklenecek", p.name),
                        false,
                    );
                }
            }
        }
        if !self.status.connected {
            self.initial_snapshot_requested = false;
            self.snapshot_ready = false;
            self.perf_baseline_valid = false;
            self.focus_live_running = false;
        }

        let win_focused = ctx.input(|i| i.focused) && !self.hidden_to_tray;
        // Poll raw OP_LIVE over MI_02 only on Performance / Live Test / Calibration tabs so normal
        // typing and Lighting browsing never flood the keyboard MCU with 150 Feature Reports/sec.
        let want_hid_live = self.live_active
            || self.zero_cal.is_some()
            || (win_focused
                && self.tab == Tab::LiveCalibration
                && self.settings.foreground_key_viz
                && self.status.connected
                && self.pending.is_empty());
        if want_hid_live != self.focus_live_running {
            self.hid.set_live(want_hid_live);
            self.focus_live_running = want_hid_live;
            if !want_hid_live {
                self.live = [0; MATRIX_SIZE];
            }
        }

        if want_hid_live {
            if let Some(frame) = self.hid.drain_live() {
                if let Some(z) = &mut self.zero_cal {
                    z.samples += 1;
                    for i in 0..MATRIX_SIZE {
                        z.max_idle[i] = z.max_idle[i].max(frame.values[i].min(120));
                    }
                    if z.started.elapsed() >= Duration::from_millis(1500) {
                        self.settings.zero_offsets = z.max_idle.to_vec();
                        let _ = self.settings.save(&self.paths);
                        self.zero_cal = None;
                        self.push_toast("Sıfır noktası (sıcaklık kayması) kalibre edildi", false);
                    }
                }
                for i in 0..MATRIX_SIZE {
                    let off = self.settings.zero_offsets.get(i).copied().unwrap_or(0);
                    let calibrated = frame.values[i].saturating_sub(off);
                    self.live[i] = calibrated;
                    if calibrated < 25 {
                        self.switch_idle_max[i] = self.switch_idle_max[i].max(calibrated);
                    }
                    if i < self.settings.switch_bottom_peaks.len()
                        && calibrated >= 25
                        && calibrated > self.settings.switch_bottom_peaks[i]
                    {
                        self.settings.switch_bottom_peaks[i] = calibrated;
                    }
                }
                if let Some((cnt, _max_delta)) = self.auto_drift.tick(
                    self.settings.auto_zero_drift,
                    &frame.values,
                    &self.keymap.indices(),
                    &self.os_pressed,
                    &mut self.settings.zero_offsets,
                ) {
                    if cnt > 0 {
                        let _ = self.settings.save(&self.paths);
                    }
                }
            }
        }

        // Feed real USB polling / key-event timing intervals when app window sees active input or live frames
        if self.tab == Tab::LiveCalibration {
            let input_ev_count = ctx.input(|i| {
                i.events
                    .iter()
                    .filter(|e| matches!(e, egui::Event::Key { .. }))
                    .count()
            });
            for _ in 0..input_ev_count {
                self.polling_verifier.record_event();
            }
            self.polling_stats = self.polling_verifier.stats(self.poll_rate);
        }

        self.os_pressed = if win_focused && self.settings.foreground_key_viz {
            collect_focused_os_keys(ctx)
        } else {
            HashSet::new()
        };

        let mut pressed_now = self.os_pressed.clone();
        if want_hid_live {
            for idx in self.keymap.indices() {
                if self.live.get(idx as usize).copied().unwrap_or(0) >= 25 {
                    pressed_now.insert(idx);
                }
            }
        }
        let newest = pressed_now
            .difference(&self.prev_pressed)
            .copied()
            .max_by_key(|&idx| self.live.get(idx as usize).copied().unwrap_or(0));
        if let Some(idx) = newest {
            let mm = self.live.get(idx as usize).copied().unwrap_or(0);
            let now = Instant::now();
            let gap_ms = self
                .last_tap_instant
                .map(|prev| now.duration_since(prev).as_millis())
                .unwrap_or(0);
            self.last_tap_instant = Some(now);
            self.last_keystroke = Some((idx, now, mm));
            if (idx as usize) < MATRIX_SIZE {
                self.heatmap_counts[idx as usize] =
                    self.heatmap_counts[idx as usize].saturating_add(1);
                if (idx as usize) < self.settings.switch_press_counts.len() {
                    self.settings.switch_press_counts[idx as usize] =
                        self.settings.switch_press_counts[idx as usize].saturating_add(1);
                }
            }
            let lbl = self.keymap.label_for(Some(idx));
            self.keystroke_log.push_front((lbl, idx, mm, gap_ms));
            while self.keystroke_log.len() > 10 {
                self.keystroke_log.pop_back();
            }
            if let Some(key) = self.keymap.key(idx) {
                self.reactive_levels[idx as usize] = 1.0;
                self.ripple_events
                    .push((key.x, key.row as f32, Instant::now()));
                if self.ripple_events.len() > 8 {
                    self.ripple_events.remove(0);
                }
            }
        } else if !pressed_now.is_empty() {
            if let Some((cur_idx, _, _)) = self.last_keystroke {
                if pressed_now.contains(&cur_idx) {
                    let mm = self.live.get(cur_idx as usize).copied().unwrap_or(0);
                    self.last_keystroke = Some((cur_idx, Instant::now(), mm));
                } else if let Some(&any_idx) = pressed_now.iter().next() {
                    let mm = self.live.get(any_idx as usize).copied().unwrap_or(0);
                    self.last_keystroke = Some((any_idx, Instant::now(), mm));
                }
            } else if let Some(&any_idx) = pressed_now.iter().next() {
                let mm = self.live.get(any_idx as usize).copied().unwrap_or(0);
                self.last_keystroke = Some((any_idx, Instant::now(), mm));
            }
        } else if let Some((_, at, _)) = self.last_keystroke {
            if at.elapsed() > Duration::from_millis(1800) {
                self.last_keystroke = None;
            }
        }
        let active_prof = self.profiles.find(&self.selected_profile_name).cloned();
        let guard_ms = active_prof.as_ref().map(|p| p.rebound_guard_ms).unwrap_or(0);
        let now_ms = self.hw_preview_started.elapsed().as_millis() as u64;
        for &idx in pressed_now.difference(&self.prev_pressed) {
            let mm = self.live.get(idx as usize).copied().unwrap_or(0);
            let st = self.rebound_states.entry(idx).or_default();
            if !evaluate_rebound_guard(st, guard_ms, now_ms, mm, true, false) {
                self.rebound_suppressed_count = self.rebound_suppressed_count.saturating_add(1);
            }
        }
        for &idx in self.prev_pressed.difference(&pressed_now) {
            let mm = self.live.get(idx as usize).copied().unwrap_or(0);
            let st = self.rebound_states.entry(idx).or_default();
            evaluate_rebound_guard(st, guard_ms, now_ms, mm, false, true);
        }

        self.prev_pressed = pressed_now;
        self.rhythm_trainer.update(&self.prev_pressed);

        // Live Switch Cross-Section Simulator physics (real Hall mm if polling, else smooth spring)
        let active_sim_idx = self
            .prev_pressed
            .iter()
            .copied()
            .max_by_key(|&idx| self.live.get(idx as usize).copied().unwrap_or(0))
            .or_else(|| self.last_keystroke.map(|(i, _, _)| i));
        if let Some(idx) = active_sim_idx {
            self.sim_key_idx = Some(idx);
        } else if self.sim_key_idx.is_none() {
            self.sim_key_idx = self.selection.sorted().first().copied();
        }
        let target_mm = if let Some(idx) = self.sim_key_idx {
            let hw = self.live.get(idx as usize).copied().unwrap_or(0);
            if hw > 0 {
                hw as f32
            } else if self.prev_pressed.contains(&idx)
                || self
                    .last_keystroke
                    .is_some_and(|(li, at, _)| li == idx && at.elapsed() < Duration::from_millis(95))
            {
                350.0
            } else {
                0.0
            }
        } else {
            0.0
        };
        let dt = self.sim_last_step.elapsed().as_secs_f32().clamp(0.001, 0.1);
        self.sim_last_step = Instant::now();
        let hw_direct = self
            .sim_key_idx
            .is_some_and(|i| self.live.get(i as usize).copied().unwrap_or(0) > 0);
        if hw_direct {
            self.sim_travel_mm = target_mm;
        } else {
            let rate = if target_mm > self.sim_travel_mm { 32.0 } else { 18.0 };
            let alpha = (rate * dt).clamp(0.0, 1.0);
            self.sim_travel_mm += (target_mm - self.sim_travel_mm) * alpha;
            if self.sim_travel_mm < 1.5 && target_mm == 0.0 {
                self.sim_travel_mm = 0.0;
            }
        }

        // Oscilloscope rolling trace (tracks first selected key, else deepest active key)
        if want_hid_live || self.live_active {
            let watch_idx = self
                .selection
                .sorted()
                .first()
                .copied()
                .or_else(|| self.last_keystroke.map(|(i, _, _)| i));
            let val = watch_idx
                .and_then(|i| self.live.get(i as usize).copied())
                .unwrap_or(0);
            let act = watch_idx
                .and_then(|i| self.perf.actuation.get(i as usize).copied())
                .unwrap_or(150);
            let is_trig = watch_idx
                .map(|i| self.os_pressed.contains(&i) || val >= act)
                .unwrap_or(false);
            if self.osc_samples.len() >= 120 {
                self.osc_samples.pop_front();
            }
            self.osc_samples.push_back((val, is_trig));
        }

        // Poll Logitech DEX battery + TR UTC+3 Event Timer + 1s RGB pulse restore
        if let Some(batt) = self.peripherals.poll().cloned() {
            self.dex_battery = Some(batt);
        }

        if let Some(prof) = &active_prof {
            self.rappy_states = evaluate_rappy_snappy(&prof.rappy_snappy, &self.live, &self.perf);

            let fn_idx = self.keymap.fn_index();
            let fn_held = self.live.get(fn_idx as usize).copied().unwrap_or(0) >= 60;
            if fn_held {
                let any_other = self
                    .cached_keymap_indices
                    .iter()
                    .any(|&i| i != fn_idx && self.live.get(i as usize).copied().unwrap_or(0) >= 35);
                if any_other {
                    self.fn_saw_combo = true;
                }
            } else if self.fn_prev_held {
                if prof.layer_behavior.oneshot_fn && !self.fn_saw_combo {
                    self.osl_armed = !self.osl_armed;
                    if self.osl_armed {
                        self.notify_osd(
                            "TahaKey · One-Shot Layer",
                            "Fn HAZIR: Sıradaki tuş üst katmandan gönderilecek",
                            [0x38, 0xBD, 0xF8],
                        );
                    }
                }
                self.fn_saw_combo = false;
            }
            self.fn_prev_held = fn_held;
            if self.osl_armed
                && !fn_held
                && self
                    .keymap
                    .indices()
                    .iter()
                    .any(|&i| i != fn_idx && self.prev_pressed.contains(&i))
            {
                self.osl_armed = false;
            }

            let lock_idx = prof.layer_behavior.lock_shortcut_idx;
            let lock_combo = fn_held && self.live.get(lock_idx as usize).copied().unwrap_or(0) >= 25;
            if prof.layer_behavior.layer_lock_enabled && lock_combo && !self.lock_combo_prev {
                self.toggle_layer_lock();
            }
            self.lock_combo_prev = lock_combo;

            let cyc_idx = self.settings.cycle_shortcut_key;
            let cyc_combo = fn_held && self.live.get(cyc_idx as usize).copied().unwrap_or(0) >= 25;
            if self.settings.cycle_shortcut_enabled && cyc_combo && !self.cycle_combo_prev {
                self.cycle_next_profile();
            }
            self.cycle_combo_prev = cyc_combo;
        } else {
            self.rappy_states.clear();
        }

        // Update reactive / ripple animation levels (simulates effects 5, 8, 19 on UI canvas)
        let decay = 0.05 + (self.light.speed as f32) * 0.025;
        for &idx in &self.prev_pressed {
            if (idx as usize) < MATRIX_SIZE {
                self.reactive_levels[idx as usize] = 1.0;
            }
        }
        self.ripple_events
            .retain(|(_, _, t)| t.elapsed() < Duration::from_millis(950));
        let is_ripple = self.light.effect == 5;
        for idx in self.keymap.indices() {
            let i = idx as usize;
            if i < MATRIX_SIZE && !self.prev_pressed.contains(&idx) {
                self.reactive_levels[i] = (self.reactive_levels[i] - decay).max(0.0);
            }
            if is_ripple {
                if let Some(key) = self.keymap.key(idx) {
                    for &(rx, ry, rt) in &self.ripple_events {
                        let age = rt.elapsed().as_secs_f32();
                        let speed_units = 8.0 + (self.light.speed as f32) * 3.5;
                        let wave_r = age * speed_units;
                        let dist = ((key.x - rx).powi(2) + (key.row as f32 - ry).powi(2)).sqrt();
                        if (dist - wave_r).abs() < 1.35 {
                            let amp = (1.0 - age).clamp(0.0, 1.0);
                            self.reactive_levels[i] = self.reactive_levels[i].max(amp);
                        }
                    }
                }
            }
        }

        // Dynamic RGB modes: suppressed cleanly while Tachyon Mode or Hookless Auto Game-Boost is active
        let fg_lower = self.last_foreground.to_ascii_lowercase();
        let in_comp_exe = fg_lower.contains("cs2.exe") || fg_lower.contains("knightonline");
        self.game_boost_active = self.settings.auto_game_boost && in_comp_exe;
        let want_usb_guard = self.settings.usb_suspend_guard
            && (in_comp_exe || self.poll_rate.unwrap_or(1000) >= 4000);
        self.sys_perf_guard.sync(want_usb_guard, self.game_boost_active);

        let in_game = self.settings.viz_pause_in_games
            && matches!(
                self.active_auto_profile.as_deref(),
                Some("CS2") | Some("Knight Online — Archer") | Some("Knight Online — CC Priest")
            );
        let viz_on = !self.tachyon.enabled
            && !self.game_boost_active
            && self.settings.rgb_mode == DynamicRgbMode::WasapiVisualizer
            && !in_game;
        self.audio_viz.set_enabled(viz_on);

        let ambi_pause = if self.game_boost_active {
            Some("Auto Game-Boost aktif (CPU oyuna ayrıldı)")
        } else {
            should_pause_ambilight(
                self.tachyon.enabled,
                active_prof.as_ref(),
                &self.last_foreground,
            )
        };
        self.ambilight_paused_reason = ambi_pause;
        let ambi_on = self.settings.rgb_mode == DynamicRgbMode::Ambilight && ambi_pause.is_none();
        self.ambilight.set_enabled(ambi_on);

        if ambi_on {
            self.layer_last_fn_active = None;
            self.ambilight_preview_colors =
                self.ambilight.sample_colors(&self.keymap, self.settings.ambilight_gain);
        } else if viz_on {
            self.viz_frame = self.audio_viz.poll().clone();
            self.viz_preview_colors = render_spectrum_colors(
                &self.keymap,
                &self.viz_frame.bands,
                self.settings.viz_bottom_rgb,
                self.settings.viz_top_rgb,
                self.settings.viz_gain,
                self.settings.viz_idle_dim,
            );
        } else if !self.tachyon.enabled && self.settings.rgb_mode == DynamicRgbMode::LayerAware {
            let fn_idx = self.keymap.fn_index();
            let fn_held = self.live.get(fn_idx as usize).copied().unwrap_or(0) >= 25
                || self.osl_armed
                || self.layer_locked
                || (self.tab == Tab::RemapMacros && self.macro_editor.remap_layer_fn);
            self.layer_preview_colors = self.compute_layer_colors(fn_held);
            if self.layer_last_fn_active != Some(fn_held) {
                self.layer_last_fn_active = Some(fn_held);
                if self.settings.viz_hw_sync && self.status.connected && self.pending.is_empty() {
                    let mut custom = self.light.clone();
                    custom.effect = 13;
                    if let Some(rx) = self.hid.write_colors(self.layer_preview_colors.clone(), custom) {
                        self.pending.push(PendingJob {
                            label: if fn_held { "Katman RGB: Fn Aktif" } else { "Katman RGB: Normal" }.into(),
                            reply: JobReply::ColorsWrite(rx),
                        });
                    }
                }
            }
        } else {
            self.layer_last_fn_active = None;
        }
        if self.tab == Tab::Lighting && !self.tachyon.enabled {
            let preview_animating = self.light.effect != 0
                && self.light.effect != 1
                && self.light.effect != crate::hid::protocol::EFFECT_CUSTOM;
            if self.hw_preview_dirty
                || preview_animating
                || !self.os_pressed.is_empty()
                || !self.ripple_events.is_empty()
            {
                let elapsed = self.hw_preview_started.elapsed().as_secs_f32();
                render_hardware_preview_into(
                    &self.keymap,
                    &self.light,
                    &self.colors,
                    &self.reactive_levels,
                    &self.ripple_events,
                    elapsed,
                    self.settings.rgb_brightness_pct,
                    &mut self.hw_preview_colors,
                );
                self.hw_preview_dirty = false;
            }
        }
        let _ = (win_focused, ambi_on, viz_on);
        self.poll_file_dialog();
        if let Some((restore_at, prev_light)) = self.event_rgb_restore.clone() {
            if Instant::now() >= restore_at {
                self.event_rgb_restore = None;
                self.hw_custom_mode_active =
                    prev_light.effect == crate::hid::protocol::EFFECT_CUSTOM;
                let _ = self.hid.write_light(prev_light);
            }
        }
        if self.settings.event_timer_enabled && self.event_last_poll.elapsed() >= Duration::from_secs(1) {
            self.event_last_poll = Instant::now();
            let (day_id, tr_min, tr_clock) = current_tr_time();
            self.tr_clock = tr_clock;
            let (up, alert) = self.event_scheduler.tick(day_id, tr_min);
            self.tr_upcoming = up;
            if let Some((ev_name, mins_left)) = alert {
                let msg = format!("KO Etkinlik Uyarısı: {ev_name} başlamasına {mins_left} dk!");
                self.push_toast(msg.clone(), false);
                if self.settings.event_rgb_pulse && self.status.connected && self.event_rgb_restore.is_none() {
                    let prev = self.light.clone();
                    let mut pulse = prev.clone();
                    pulse.effect = 1; // Solid color flash
                    pulse.bright = 4;
                    pulse.rainbow = false;
                    pulse.rgb = [250, 204, 21];
                    if self.hid.write_light(pulse).is_some() {
                        self.hw_custom_mode_active = false;
                        self.event_rgb_restore = Some((Instant::now() + Duration::from_secs(1), prev));
                    }
                }
            }
        }
        if let Some(tray) = &self.tray {
            let mut tip = format!("TahaKey · Yüklü: {}", self.hw_loaded_profile_name);
            if let Some(r) = self.poll_rate {
                tip.push_str(&format!(" · {r} Hz"));
            }
            if let Some(b) = &self.dex_battery {
                tip.push_str(&format!(" | DEX %{}", b.percent));
            }
            if self.settings.event_timer_enabled {
                tip.push_str(&format!(" | {}: {} dk", self.tr_upcoming.name, self.tr_upcoming.mins_left));
            }
            if tip != self.last_tray_tooltip {
                tray.set_tooltip(&tip);
                self.last_tray_tooltip = tip;
            }
        }

        // AFK / Screen Lock (Win + L) Smart Idle RGB Dimming
        if self.idle_last_poll.elapsed() >= Duration::from_millis(350) {
            self.idle_last_poll = Instant::now();
            let (locked, idle_ms) = query_windows_idle_and_lock();
            if let Some(target_light) = self.idle_rgb.evaluate(
                self.settings.idle_rgb_enabled,
                self.settings.idle_timeout_mins,
                self.settings.idle_off_mode,
                locked,
                idle_ms,
                &self.light,
            ) {
                if self.status.connected {
                    self.hw_custom_mode_active =
                        target_light.effect == crate::hid::protocol::EFFECT_CUSTOM;
                    let _ = self.hid.write_light(target_light);
                }
            }
        }

        // Localhost REST / WebSocket Automation API sync & command poll
        if self.settings.api_enabled && self.settings.api_token.trim().is_empty() {
            self.settings.api_token = crate::api::generate_token();
            let _ = self.settings.save(&self.paths);
        }
        match self.api_server.sync_config(
            self.settings.api_enabled,
            self.settings.api_port,
            &self.settings.api_token,
        ) {
            Ok(()) => self.api_last_err = None,
            Err(e) => self.api_last_err = Some(e),
        }
        if self.settings.api_enabled && self.api_last_push.elapsed() >= Duration::from_millis(250) {
            self.api_last_push = Instant::now();
            if let Ok(mut g) = self.api_server.shared_status.lock() {
                *g = ApiStatusSnapshot {
                    connected: self.status.connected,
                    loaded_profile: self.hw_loaded_profile_name.clone(),
                    profile_source: self.hw_loaded_source.label().into(),
                    polling_hz: self.poll_rate,
                    tachyon: self.tachyon.enabled,
                    layer_locked: self.layer_locked,
                    osl_armed: self.osl_armed,
                    dex_battery: self.dex_battery.as_ref().map(|b| b.percent),
                    dirty_changes: self.cached_dirty_keys.len(),
                };
            }
        }
        while let Ok(cmd) = self.api_server.rx.try_recv() {
            match cmd {
                ApiCommand::SwitchProfile(name) => {
                    if let Some(p) = self.profiles.find(&name).cloned() {
                        tabs::profiles::select_profile(self, &p);
                        self.apply_profile_to_keyboard_with_source(&p, true, ProfileSource::LocalApi);
                        self.trigger_profile_flash(p.flash_rgb);
                        self.notify_osd(
                            format!("TahaKey · {}", p.name),
                            "Yerel API ile klavyeye yüklendi",
                            p.flash_rgb,
                        );
                    }
                }
                ApiCommand::ToggleTachyon => {
                    self.set_tachyon(!self.tachyon.enabled);
                }
            }
        }

        if let Some(fg) = self.watcher.poll() {
            if fg.exe.trim().is_empty() {
                // Own/unknown window: never fall back to the default profile.
                self.last_foreground.clear();
                self.pending_auto_exe = None;
            } else if fg.exe != self.last_foreground {
                self.last_foreground = fg.exe.clone();
                if fg.exe == crate::macro_engine::window_watcher::UNREADABLE_FOREGROUND {
                    // Protected / anti-cheat guarded window: we cannot tell what it is, so
                    // keep the current hardware profile untouched.
                    self.pending_auto_exe = None;
                } else if self.settings.auto_enabled {
                    // Wait 650ms for window focus to settle so brief alt-tabs never stall typing.
                    self.pending_auto_exe =
                        Some((fg.exe.clone(), Instant::now() + Duration::from_millis(650)));
                }
            }
        }
        if let Some((exe, due)) = self.pending_auto_exe.clone() {
            if Instant::now() >= due && self.pending.is_empty() {
                self.pending_auto_exe = None;
                if self.settings.auto_enabled {
                    self.apply_auto_profile(&exe);
                }
            }
        }

        let tray_actions: Vec<TrayAction> = if let Some(tray) = &self.tray {
            std::iter::from_fn(|| tray.poll()).collect()
        } else {
            Vec::new()
        };
        for action in tray_actions {
            match action {
                TrayAction::Show => {
                    self.hidden_to_tray = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayAction::Hide => {
                    self.hidden_to_tray = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
                TrayAction::Auto(on) => {
                    self.settings.auto_enabled = on;
                    let _ = self.settings.save(&self.paths);
                    self.push_toast(
                        if on {
                            "Otomatik oyun profili aktif"
                        } else {
                            "Otomatik profil duraklatıldı"
                        },
                        false,
                    );
                }
                TrayAction::Quit => {
                    self.should_quit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

        self.toast
            .retain(|(_, at, _)| at.elapsed() < Duration::from_secs(6));

        self.poll_pending_jobs();

        // Debounced immediate auto-write to keyboard hardware & active profile on any edit
        if self.settings.auto_write_keyboard && self.status.connected && self.pending.is_empty() {
            let now = Instant::now();
            if self.perf_auto_sync_due.is_some_and(|t| now >= t) {
                self.perf_auto_sync_due = None;
                self.persist_active_profile_state();
                self.write_current_perf();
            } else if self.colors_auto_sync_due.is_some_and(|t| now >= t) {
                self.colors_auto_sync_due = None;
                let need_header = !self.hw_custom_mode_active
                    || self.light.effect != crate::hid::protocol::EFFECT_CUSTOM;
                self.light.effect = crate::hid::protocol::EFFECT_CUSTOM;
                if self.light.bright == 0 && self.settings.rgb_brightness_pct > 0 {
                    self.light.bright = 4;
                }
                self.persist_active_profile_state();
                self.settings.saved_per_key_colors = Some(self.colors.clone());
                let _ = self.settings.save(&self.paths);
                if let Some(rx) =
                    self.hid
                        .write_colors_ex(self.colors.clone(), self.light.clone(), need_header, false)
                {
                    self.hw_custom_mode_active = true;
                    let (_, _, clock) = current_tr_time();
                    self.last_hw_write_at = Some(clock);
                    self.pending.push(PendingJob {
                        label: "Per-Key RGB (Oto-Kayıt)".into(),
                        reply: JobReply::ColorsWrite(rx),
                    });
                }
            } else if self.light_auto_sync_due.is_some_and(|t| now >= t) {
                self.light_auto_sync_due = None;
                self.persist_active_profile_state();
                if let Some(rx) = self.hid.write_light(self.light.clone()) {
                    self.hw_custom_mode_active =
                        self.light.effect == crate::hid::protocol::EFFECT_CUSTOM;
                    let (_, _, clock) = current_tr_time();
                    self.last_hw_write_at = Some(clock);
                    self.pending.push(PendingJob {
                        label: "RGB Aydınlatma (Oto-Kayıt)".into(),
                        reply: JobReply::LightWrite(rx),
                    });
                }
            }
        }
        self.flush_profile_save_if_due(Instant::now());
    }

    pub fn set_per_key_base_colors(&mut self, next_base: Vec<[u8; 3]>) {
        self.hw_preview_dirty = true;
        if next_base.len() == MATRIX_SIZE {
            self.base_colors = next_base;
        } else {
            self.base_colors.resize(MATRIX_SIZE, [0, 0, 0]);
        }
        self.rescale_colors_from_brightness();
    }

    pub fn rescale_colors_from_brightness(&mut self) {
        let pct = self.settings.rgb_brightness_pct.min(100) as u16;
        if self.base_colors.len() != MATRIX_SIZE {
            self.base_colors = self.colors.clone();
            self.base_colors.resize(MATRIX_SIZE, [0, 0, 0]);
        }
        if self.colors.len() != MATRIX_SIZE {
            self.colors.resize(MATRIX_SIZE, [0, 0, 0]);
        }
        for i in 0..MATRIX_SIZE {
            let [r, g, b] = self.base_colors[i];
            self.colors[i] = [
                ((r as u16 * pct + 50) / 100) as u8,
                ((g as u16 * pct + 50) / 100) as u8,
                ((b as u16 * pct + 50) / 100) as u8,
            ];
        }
    }

    pub fn mark_perf_dirty(&mut self, delay_ms: u64) {
        self.persist_active_profile_state();
        if self.settings.auto_write_keyboard && !self.settings.tournament_mode {
            self.perf_auto_sync_due = Some(Instant::now() + Duration::from_millis(delay_ms));
        }
    }

    pub fn mark_light_dirty(&mut self, delay_ms: u64) {
        self.hw_preview_dirty = true;
        self.persist_active_profile_state();
        if self.settings.auto_write_keyboard && !self.settings.tournament_mode {
            self.light_auto_sync_due = Some(Instant::now() + Duration::from_millis(delay_ms));
        }
    }

    pub fn mark_colors_dirty(&mut self, delay_ms: u64) {
        self.hw_preview_dirty = true;
        self.persist_active_profile_state();
        if self.settings.auto_write_keyboard && !self.settings.tournament_mode {
            self.colors_auto_sync_due = Some(Instant::now() + Duration::from_millis(delay_ms));
        }
    }

    /// Update the in-memory profile immediately; defer the JSON write by one
    /// second so slider drags cannot hammer the SSD with full-profile saves.
    fn persist_active_profile_state(&mut self) {
        if let Some(prof) = self
            .profiles
            .profiles
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(&self.selected_profile_name))
        {
            prof.performance = self.perf.clone();
            prof.lighting = Some(self.light.clone());
            self.profile_save_due = Some(Instant::now() + Duration::from_secs(1));
        }
    }

    fn flush_profile_save_now(&mut self) {
        self.profile_save_due = None;
        let _ = self.profiles.save(&self.paths);
    }

    fn flush_profile_save_if_due(&mut self, now: Instant) {
        if self.profile_save_due.is_some_and(|t| now >= t) {
            self.profile_save_due = None;
            let _ = self.profiles.save(&self.paths);
        }
    }

    fn apply_auto_profile(&mut self, exe: &str) {
        let target = self
            .profiles
            .match_exe(exe)
            .or_else(|| self.profiles.default_profile())
            .cloned();
        let Some(profile) = target else { return };
        if self.active_auto_profile.as_deref() == Some(&profile.name) {
            return;
        }
        self.active_auto_profile = Some(profile.name.clone());
        self.selected_profile_name = profile.name.clone();
        self.apply_profile_to_keyboard_with_source(&profile, true, ProfileSource::AutoExe);
        self.notify_osd(
            format!("TahaKey · {}", profile.name),
            format!(
                "Otomatik (.exe) · {}",
                profile
                    .rate
                    .map(|r| format!("{r} Hz"))
                    .unwrap_or_else(|| "Aktif".into())
            ),
            profile.flash_rgb,
        );
        self.push_toast(format!("Otomatik profil: {}", profile.name), false);
    }

    pub fn notify_osd(&self, title: impl Into<String>, subtitle: impl Into<String>, accent: [u8; 3]) {
        if self.settings.osd_enabled {
            self.osd.show(title, subtitle, accent, self.settings.osd_top_right);
        }
    }

    pub fn compute_layer_colors(&self, fn_active: bool) -> Vec<[u8; 3]> {
        let mut out = vec![[0u8; 3]; MATRIX_SIZE];
        let active_rgb = self.settings.layer_active_rgb;
        let dim = (self.settings.layer_dim_pct as f32 / 100.0).clamp(0.02, 0.6);
        let fn_idx = self.keymap.fn_index();
        for idx in self.keymap.indices() {
            let i = idx as usize;
            if i >= MATRIX_SIZE {
                continue;
            }
            let fn_four = self.fn_actions.get(i).copied().unwrap_or([0; 4]);
            let has_fn = fn_four != [0, 0, 0, 0];
            if idx == fn_idx || (fn_active && has_fn) {
                out[i] = active_rgb;
            } else if !fn_active && has_fn {
                out[i] = [
                    (active_rgb[0] as f32 * 0.45).round() as u8,
                    (active_rgb[1] as f32 * 0.45).round() as u8,
                    (active_rgb[2] as f32 * 0.45).round() as u8,
                ];
            } else {
                out[i] = [
                    (active_rgb[0] as f32 * dim).round() as u8,
                    (active_rgb[1] as f32 * dim).round() as u8,
                    (active_rgb[2] as f32 * dim).round() as u8,
                ];
            }
        }
        out
    }

    pub fn start_import_json_dialog(&mut self) {
        self.spawn_file_dialog(
            FileDialogAction::ImportThemeJson,
            false,
            "JSON Tema Dosyası Seç",
            &[("JSON Tema (*.json)", "*.json"), ("Tüm Dosyalar (*.*)", "*.*")],
            None,
            None,
        );
    }

    pub fn start_export_json_dialog(&mut self) {
        self.spawn_file_dialog(
            FileDialogAction::ExportThemeJson,
            true,
            "JSON Tema Dışa Aktar",
            &[("JSON Tema (*.json)", "*.json")],
            Some("tahakey_theme.json"),
            Some("json"),
        );
    }

    pub fn start_export_zip_dialog(&mut self) {
        self.spawn_file_dialog(
            FileDialogAction::ExportZipBackup,
            true,
            "Tam ZIP Yedeği Dışa Aktar",
            &[("ZIP Yedeği (*.zip)", "*.zip")],
            Some("TahaKey_Yedek.zip"),
            Some("zip"),
        );
    }

    pub fn start_import_zip_dialog(&mut self) {
        self.spawn_file_dialog(
            FileDialogAction::ImportZipBackup,
            false,
            "ZIP Yedeğinden Geri Yükle",
            &[("ZIP Arşivi (*.zip)", "*.zip")],
            None,
            None,
        );
    }

    fn spawn_file_dialog(
        &mut self,
        action: FileDialogAction,
        save: bool,
        title: &'static str,
        filters: &[(&'static str, &'static str)],
        default_name: Option<&'static str>,
        default_ext: Option<&'static str>,
    ) {
        if self.file_dialog_rx.is_some() {
            return;
        }
        let filters_owned: Vec<(String, String)> =
            filters.iter().map(|(a, b)| ((*a).to_string(), (*b).to_string())).collect();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("kb900l-file-dlg".into())
            .spawn(move || {
                let pairs: Vec<(&str, &str)> = filters_owned
                    .iter()
                    .map(|(a, b)| (a.as_str(), b.as_str()))
                    .collect();
                let res = if save {
                    pick_save_file(title, &pairs, default_name, default_ext)
                } else {
                    pick_open_file(title, &pairs)
                };
                let _ = tx.send(res);
            })
            .ok();
        self.file_dialog_rx = Some((action, rx));
    }

    pub fn force_write_custom_colors_now(&mut self, label: &str) {
        self.colors_auto_sync_due = None;
        self.light.effect = crate::hid::protocol::EFFECT_CUSTOM;
        if self.light.bright == 0 && self.settings.rgb_brightness_pct > 0 {
            self.light.bright = 4;
        }
        self.hw_custom_mode_active = false;
        self.persist_active_profile_state();
        self.settings.saved_per_key_colors = Some(self.colors.clone());
        let _ = self.settings.save(&self.paths);
        if self.status.connected {
            if let Some(rx) =
                self.hid
                    .write_colors_ex(self.colors.clone(), self.light.clone(), true, false)
            {
                self.hw_custom_mode_active = true;
                let (_, _, clock) = current_tr_time();
                self.last_hw_write_at = Some(clock);
                self.pending.push(PendingJob {
                    label: label.to_string(),
                    reply: JobReply::ColorsWrite(rx),
                });
            }
        }
    }

    fn poll_file_dialog(&mut self) {
        let Some((action, rx)) = self.file_dialog_rx.take() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(Some(path))) => match action {
                FileDialogAction::ImportThemeJson => match import_theme_json_file(&path) {
                    Ok(theme) => {
                        self.set_per_key_base_colors(theme.colors);
                        self.light.effect = theme.effect;
                        self.light.speed = theme.speed;
                        self.light.bright = theme.bright;
                        self.light.rainbow = theme.rainbow;
                        self.light.rgb = theme.rgb;
                        self.settings.rgb_mode = DynamicRgbMode::HardwareEffect;
                        let _ = self.settings.save(&self.paths);
                        if self.light.effect == crate::hid::protocol::EFFECT_CUSTOM {
                            self.mark_colors_dirty(80);
                        } else {
                            self.mark_light_dirty(80);
                        }
                        self.push_toast(format!("JSON tema yüklendi: {}", theme.name), false);
                    }
                    Err(e) => {
                        self.push_toast(format!("Tema okunamadı: {e}"), true);
                    }
                },
                FileDialogAction::ExportThemeJson => {
                    let theme = LightingJsonTheme {
                        schema_version: 1,
                        name: path
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "KB900L Tema".into()),
                        effect: self.light.effect,
                        speed: self.light.speed,
                        bright: self.light.bright,
                        rainbow: self.light.rainbow,
                        rgb: self.light.rgb,
                        colors: self.colors.clone(),
                        rgb_mode: DynamicRgbMode::HardwareEffect,
                    };
                    match export_theme_json(&path, &theme) {
                        Ok(()) => self.push_toast(format!("Tema dışa aktarıldı: {}", path.display()), false),
                        Err(e) => self.push_toast(format!("Dışa aktarma hatası: {e}"), true),
                    }
                }
                FileDialogAction::ExportZipBackup => match export_data_zip(&self.paths, &path) {
                    Ok(cnt) => self.push_toast(
                        format!("Tam ZIP yedeği oluşturuldu ({cnt} dosya): {}", path.display()),
                        false,
                    ),
                    Err(e) => self.push_toast(format!("ZIP yedek hatası: {e}"), true),
                },
                FileDialogAction::ImportZipBackup => match restore_data_zip(&self.paths, &path) {
                    Ok(cnt) => {
                        self.settings = AppSettings::load(&self.paths);
                        self.profiles = load_profiles(&self.paths, &mut self.settings).unwrap_or_default();
                        self.backups = list_backups(&self.paths);
                        self.exports = list_exports(&self.paths);
                        self.theme_dirty = true;
                        if let Some(def) = self.profiles.default_profile().cloned() {
                            tabs::profiles::select_profile(self, &def);
                        }
                        self.push_toast(
                            format!("ZIP yedeğinden {cnt} dosya geri yüklendi"),
                            false,
                        );
                    }
                    Err(e) => self.push_toast(format!("ZIP geri yükleme hatası: {e}"), true),
                },
            },
            Ok(Ok(None)) => {}
            Ok(Err(e)) => self.push_toast(format!("Dosya seçici hatası: {e}"), true),
            Err(TryRecvError::Empty) => {
                self.file_dialog_rx = Some((action, rx));
            }
            Err(TryRecvError::Disconnected) => {}
        }
    }

    pub fn trigger_profile_flash(&mut self, rgb: [u8; 3]) {
        if !self.status.connected || self.settings.tournament_mode {
            return;
        }
        let prev = self
            .event_rgb_restore
            .as_ref()
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| self.light.clone());
        let mut flash = prev.clone();
        flash.effect = 1; // Solid confirmation flash
        flash.bright = 4;
        flash.rainbow = false;
        flash.rgb = rgb;
        if self.hid.write_light(flash).is_some() {
            self.hw_custom_mode_active = false;
            self.event_rgb_restore = Some((Instant::now() + Duration::from_millis(500), prev));
        }
    }

    pub fn cycle_next_profile(&mut self) {
        let len = self.profiles.profiles.len();
        if len == 0 {
            return;
        }
        let cur = self
            .profiles
            .profiles
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(&self.selected_profile_name))
            .unwrap_or(0);
        let next = self.profiles.profiles[(cur + 1) % len].clone();
        self.layer_locked = false;
        self.selected_profile_name = next.name.clone();
        self.active_auto_profile = Some(next.name.clone());
        self.profile_edit_name = next.name.clone();
        self.profile_edit_exe = next.exe.clone();
        self.profile_edit_rate = next.rate;
        self.profile_edit_fn_f1_f8 = next.fn_f1_f8;
        self.apply_profile_to_keyboard_with_source(&next, true, ProfileSource::ShortcutCycle);
        self.trigger_profile_flash(next.flash_rgb);
        self.notify_osd(
            format!("TahaKey · {}", next.name),
            format!(
                "Kısayol Geçişi · {}",
                next.rate.map(|r| format!("{r} Hz")).unwrap_or_else(|| "Aktif".into())
            ),
            next.flash_rgb,
        );
        self.push_toast(format!("Alt-Profil Geçişi: {}", next.name), false);
    }

    pub fn toggle_layer_lock(&mut self) {
        self.layer_locked = !self.layer_locked;
        let locked = self.layer_locked;
        // Write hardware layer lock across keys 1..=8 (HID 30..=37 <-> F1..F8 58..=65)
        let num_indices = [7u8, 13, 19, 25, 31, 37, 43, 49];
        let pairs: Vec<(u8, [u8; 4])> = num_indices
            .iter()
            .enumerate()
            .map(|(k, &idx)| {
                let hid = if locked {
                    58 + k as u8 // F1..F8
                } else {
                    30 + k as u8 // 1..8
                };
                self.keymap_actions[idx as usize] = [0, 0, hid, 0];
                (idx, [0, 0, hid, 0])
            })
            .collect();
        if let Some(rx) = self.hid.write_key_actions(self.hw_profile, pairs, false) {
            self.pending.push(PendingJob {
                label: if locked { "Fn Kilidi Açık (1..8=F1..F8)" } else { "Fn Kilidi Kapalı" }.into(),
                reply: JobReply::KeyActionsWrite(rx),
            });
        }
        self.notify_osd(
            "TahaKey · Katman Kilidi",
            if locked { "Fn Kilidi AÇIK (1–8 = F1–F8)" } else { "Fn Kilidi KAPALI (Normal)" },
            [0xA8, 0x55, 0xF7],
        );
        self.push_toast(
            if locked {
                "Fn Kilidi AÇIK: 1–8 artık kalıcı F1–F8"
            } else {
                "Fn Kilidi KAPALI: 1–8 normale döndü"
            },
            false,
        );
    }

    pub fn switch_stability_pct(&self, idx: usize) -> u8 {
        let measured = self.drift.get(&(idx as u8)).copied().unwrap_or(0);
        let wobble = measured.max(self.switch_idle_max.get(idx).copied().unwrap_or(0));
        (100u16.saturating_sub((wobble * 100) / 80)).min(100) as u8
    }

    pub fn set_tournament_mode(&mut self, on: bool) {
        self.settings.tournament_mode = on;
        self.hid.set_read_only(on);
        if on {
            self.live_active = false;
            self.hid.set_live(false);
            self.focus_live_running = false;
            self.perf_auto_sync_due = None;
            self.light_auto_sync_due = None;
            self.colors_auto_sync_due = None;
        }
        let _ = self.settings.save(&self.paths);
        self.push_toast(
            if on {
                "Turnuva / salt-okunur modu açık: tüm donanım yazımları engellendi"
            } else {
                "Turnuva / salt-okunur modu kapalı: donanım yazımı yeniden etkin"
            },
            on,
        );
    }

    pub fn set_tachyon(&mut self, on: bool) {
        if self.settings.tournament_mode {
            self.push_toast("Turnuva modunda Tachyon değiştirilemez", true);
            return;
        }
        if on {
            if let Some((static_light, mode)) =
                self.tachyon
                    .enable(&self.light, self.settings.rgb_mode, [0xA8, 0x55, 0xF7])
            {
                self.audio_viz.set_enabled(false);
                self.settings.rgb_mode = mode;
                self.light = static_light.clone();
                self.hw_custom_mode_active = false;
                if let Some(rx) = self.hid.write_light(static_light) {
                    self.pending.push(PendingJob {
                        label: "Tachyon Modu (Statik RGB)".into(),
                        reply: JobReply::LightWrite(rx),
                    });
                }
                self.notify_osd(
                    "TahaKey · Tachyon Modu AÇIK",
                    "8000 Hz Tarama Öncelikli Statik RGB",
                    [0xA8, 0x55, 0xF7],
                );
                self.push_toast("Tachyon Modu aktif: Tarama öncelikli statik RGB", false);
            }
        } else if let Some((restored_light, restored_mode)) = self.tachyon.disable() {
            self.settings.rgb_mode = restored_mode;
            self.light = restored_light.clone();
            self.hw_custom_mode_active =
                restored_light.effect == crate::hid::protocol::EFFECT_CUSTOM;
            if let Some(rx) = self.hid.write_light(restored_light) {
                self.pending.push(PendingJob {
                    label: "Tachyon kapandı (RGB geri yükleniyor)".into(),
                    reply: JobReply::LightWrite(rx),
                });
            }
            self.notify_osd(
                "TahaKey · Tachyon Modu KAPALI",
                "Önceki RGB aydınlatma efekti geri yüklendi",
                [0x38, 0xBD, 0xF8],
            );
            self.push_toast("Tachyon Modu kapatıldı: Önceki RGB efekti geri yüklendi", false);
        }
        self.hw_preview_dirty = true;
        self.settings.tachyon = self.tachyon.clone();
        let _ = self.settings.save(&self.paths);
    }

    pub fn scan_focus_indices(&mut self) -> HashSet<u8> {
        let p = self.profiles.find(&self.selected_profile_name);
        let enabled = p.map(|x| x.high_scan_enabled).unwrap_or(false);
        if self.cached_scan_focus.0 != self.selected_profile_name || self.cached_scan_focus.1 != enabled {
            self.cached_scan_focus = (
                self.selected_profile_name.clone(),
                enabled,
                high_scan_indices_for_profile(p),
            );
        }
        self.cached_scan_focus.2.clone()
    }

    pub fn is_knight_online_active(&self) -> bool {
        if !self.settings.show_ko_badges {
            return false;
        }
        let lower = self.selected_profile_name.to_ascii_lowercase();
        lower.contains("knight online") || lower.contains("rogue")
    }

    pub fn active_keycap_palette(&self) -> theme::KeycapPalette {
        let accent = theme::parse_hex_color(&self.settings.accent_hex);
        theme::keycap_palette(self.settings.keycap_theme, accent)
    }

    pub fn graceful_shutdown(&mut self) {
        // Persist any debounced profile edits and the Tachyon restore point.
        self.flush_profile_save_now();
        self.settings.tachyon = self.tachyon.clone();
        let _ = self.settings.save(&self.paths);
        if self.tachyon.enabled && !self.settings.tournament_mode {
            if let Some(light) = self.tachyon.saved_light.clone() {
                if let Some(rx) = self.hid.write_light(light) {
                    let _ = rx.recv_timeout(Duration::from_millis(1500));
                }
            }
            // The RGB effect has been restored on the hardware, so the next
            // launch must not believe Tachyon is still active.
            self.tachyon.enabled = false;
            self.settings.tachyon = self.tachyon.clone();
            let _ = self.settings.save(&self.paths);
        }
        self.hid.shutdown();
    }

    pub fn set_mini_mode(&mut self, ctx: &egui::Context, on: bool) {
        self.mini_mode = on;
        if on {
            self.pre_mini_size = ctx.input(|i| {
                i.viewport()
                    .inner_rect
                    .map(|r| [r.size().x, r.size().y])
            });
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(1.0, 1.0)));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(340.0, 54.0)));
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(1080.0, 700.0)));
            let size = self
                .pre_mini_size
                .take()
                .map(|[w, h]| egui::vec2(w.max(1080.0), h.max(700.0)))
                .unwrap_or_else(|| egui::vec2(1280.0, 820.0));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }
    }

    pub fn start_zero_calibration(&mut self) {
        self.zero_cal = Some(ZeroCalState {
            started: Instant::now(),
            max_idle: [0; MATRIX_SIZE],
            samples: 0,
        });
        self.push_toast("Tüm tuşları bırakın (1.5 sn sıfır noktası kalibrasyonu)…", false);
    }

    pub fn apply_profile_to_keyboard(&mut self, profile: &GameProfile, include_rate: bool) {
        self.apply_profile_to_keyboard_with_source(profile, include_rate, ProfileSource::Manual);
    }

    pub fn apply_profile_to_keyboard_with_source(
        &mut self,
        profile: &GameProfile,
        include_rate: bool,
        source: ProfileSource,
    ) {
        if self.settings.tournament_mode {
            self.push_toast(
                "Turnuva / salt-okunur modu aktif: donanıma yazım engellendi",
                true,
            );
            return;
        }
        if !self.snapshot_ready {
            self.pending_profile_apply = Some((profile.clone(), include_rate, source));
            self.push_toast(
                format!("{}: bağlantı/snapshot bekleniyor, profil sıraya alındı", profile.name),
                false,
            );
            return;
        }
        self.hw_preview_dirty = true;
        self.hw_loaded_profile_name = profile.name.clone();
        self.hw_loaded_source = source;
        let (_, _, clock) = current_tr_time();
        self.last_hw_write_at = Some(clock);
        let pending_start = self.pending.len();
        let perf_prog = Arc::new(AtomicU8::new(0));
        let mut tracked_perf_prog = false;
        let mut next = self.perf.clone();
        for &idx in &self.cached_keymap_indices {
            let i = idx as usize;
            if i < MATRIX_SIZE {
                next.actuation[i] = profile.performance.actuation[i];
                next.release[i] = profile.performance.release[i];
                next.rt_press[i] = profile.performance.rt_press[i];
                next.rt_lift[i] = profile.performance.rt_lift[i];
                next.dead[i] = profile.performance.dead[i];
                next.mode[i] = profile.performance.mode[i];
            }
        }
        if profile.high_scan_enabled && profile.rate.unwrap_or(1000) >= 4000 {
            let focus = high_scan_indices_for_profile(Some(profile));
            apply_selective_scan_priority(&mut next, &self.keymap, &focus);
        }
        self.perf = next.clone();
        self.recompute_health();
        self.sync_drafts_from_selection();
        let baseline = if matches!(source, ProfileSource::HotPlug) || !self.perf_baseline_valid {
            None
        } else {
            Some(self.perf_baseline.clone())
        };
        if let Some(rx) = self.hid.write_performance_diff_with_progress(
            next.clone(),
            baseline,
            self.cached_keymap_indices.clone(),
            Some(perf_prog.clone()),
        ) {
            tracked_perf_prog = true;
            self.pending.push(PendingJob {
                label: format!("{} performans", profile.name),
                reply: JobReply::PerformanceWrite(rx),
            });
        } else {
            self.perf_baseline = next;
        }
        if self.win_lock_toggle != profile.win_lock {
            self.win_lock_toggle = profile.win_lock;
            let four = if profile.win_lock {
                [0u8, 0, 0, 0]
            } else {
                [0u8, 0, 227, 0]
            };
            self.keymap_actions[17] = four;
            if let Some(rx) = self.hid.write_key_actions(self.hw_profile, vec![(17, four)], false) {
                self.pending.push(PendingJob {
                    label: if profile.win_lock { "Win-Key Kilidi Açık" } else { "Win-Key Kilidi Kapalı" }.into(),
                    reply: JobReply::KeyActionsWrite(rx),
                });
            }
        }
        if profile.tachyon_mode != self.tachyon.enabled {
            if !profile.tachyon_mode {
                // Restore this profile's lighting, not a stale previous restore point.
                if let Some(light) = &profile.lighting {
                    self.tachyon.saved_light = Some(light.clone());
                    self.tachyon.saved_rgb_mode = Some(self.settings.rgb_mode);
                }
                self.set_tachyon(false);
            } else {
                if let Some(light) = &profile.lighting {
                    self.light = light.clone();
                }
                self.set_tachyon(true);
            }
        } else if self.tachyon.enabled {
            // Tachyon stays on across a profile switch: keep the static low-load
            // frame, but move the restore point to the newly selected profile.
            if let Some(light) = &profile.lighting {
                self.tachyon.saved_light = Some(light.clone());
                self.tachyon.saved_rgb_mode = Some(self.settings.rgb_mode);
                self.settings.tachyon = self.tachyon.clone();
                let _ = self.settings.save(&self.paths);
            }
        } else if let Some(light) = &profile.lighting {
            if light.normalized() != self.light.normalized() {
                self.light = light.clone();
                self.hw_custom_mode_active =
                    light.effect == crate::hid::protocol::EFFECT_CUSTOM;
                if let Some(rx) = self.hid.write_light(light.clone()) {
                    self.pending.push(PendingJob {
                        label: format!("{} RGB", profile.name),
                        reply: JobReply::LightWrite(rx),
                    });
                }
            }
        }
        if profile.fn_f1_f8 {
            let actions = fn_f1_f8_actions();
            let mut diff = Vec::new();
            for &(idx, four) in &actions {
                if (idx as usize) < MATRIX_SIZE && self.fn_actions[idx as usize] != four {
                    self.fn_actions[idx as usize] = four;
                    diff.push((idx, four));
                }
            }
            if !diff.is_empty() {
                if let Some(rx) = self.hid.write_key_actions(self.hw_profile, diff, true) {
                    self.pending.push(PendingJob {
                        label: "Fn+1..8 -> F1..F8".into(),
                        reply: JobReply::KeyActionsWrite(rx),
                    });
                }
            }
        } else if profile.fn_productivity {
            let actions = productivity_fn_actions();
            let mut diff = Vec::new();
            for &(idx, four) in &actions {
                if (idx as usize) < MATRIX_SIZE && self.fn_actions[idx as usize] != four {
                    self.fn_actions[idx as usize] = four;
                    diff.push((idx, four));
                }
            }
            if !diff.is_empty() {
                if let Some(rx) = self.hid.write_key_actions(self.hw_profile, diff, true) {
                    self.pending.push(PendingJob {
                        label: "Productivity Fn Katmanı".into(),
                        reply: JobReply::KeyActionsWrite(rx),
                    });
                }
            }
        }
        if include_rate {
            if let Some(rate) = profile.rate {
                if self.poll_rate != Some(rate) {
                    if let Some(rx) = self.hid.write_rate(rate) {
                        self.pending.push(PendingJob {
                            label: format!("{rate} Hz"),
                            reply: JobReply::RateWrite(rate, rx),
                        });
                    }
                }
            }
        }

        let tracked_labels: VecDeque<String> = self.pending[pending_start..]
            .iter()
            .map(|j| j.label.clone())
            .collect();
        let total_jobs = tracked_labels.len();
        let rate_label = profile
            .rate
            .or(self.poll_rate)
            .map(|r| format!("{r} Hz"))
            .unwrap_or_else(|| "Aktif".into());
        if total_jobs > 0 {
            let first_step = tracked_labels
                .front()
                .map(|l| format!("İşleniyor: {l}…"))
                .unwrap_or_else(|| "Klavyeye yazılıyor…".into());
            self.write_overlay = Some(ProfileWriteOverlay {
                profile_name: profile.name.clone(),
                source_label: source.label().into(),
                rate_label,
                total_jobs,
                completed_jobs: 0,
                tracked_labels,
                step_label: first_step,
                perf_progress: tracked_perf_prog.then_some(perf_prog),
                started_at: Instant::now(),
                finished_at: None,
                error: None,
                already_synced: false,
            });
        } else if matches!(
            source,
            ProfileSource::Manual | ProfileSource::ShortcutCycle | ProfileSource::LocalApi
        ) {
            self.write_overlay = Some(ProfileWriteOverlay {
                profile_name: profile.name.clone(),
                source_label: source.label().into(),
                rate_label,
                total_jobs: 0,
                completed_jobs: 0,
                tracked_labels,
                step_label: "Tüm profil ayarları klavye belleğinde doğrulandı & senkronize!".into(),
                perf_progress: None,
                started_at: Instant::now(),
                finished_at: Some(Instant::now()),
                error: None,
                already_synced: true,
            });
        }
    }

    pub fn recompute_health(&mut self) {
        self.health = analyze_health(&self.keymap, &self.perf, &self.drift);
    }

    fn poll_pending_jobs(&mut self) {
        let jobs = std::mem::take(&mut self.pending);
        let mut remaining = Vec::with_capacity(jobs.len());
        for job in jobs {
            match job.reply {
                JobReply::Snapshot(ref rx) => match rx.try_recv() {
                    Ok(Ok(snap)) => {
                        self.perf = snap.performance();
                        self.perf_baseline = self.perf.clone();
                        self.light = snap.light.clone();
                        if snap.light.effect != crate::hid::protocol::EFFECT_CUSTOM {
                            self.settings.rgb_brightness_pct = snap.light.bright.min(4) * 25;
                        }
                        self.hw_custom_mode_active =
                            snap.light.effect == crate::hid::protocol::EFFECT_CUSTOM;
                        self.hw_preview_dirty = true;
                        self.base_colors = snap.colors.clone();
                        self.colors = snap.colors.clone();
                        self.keymap_actions = snap.keymap.clone();
                        self.fn_actions = snap.fn_layer.clone();
                        self.hw_macros = snap.macros.clone();
                        self.hw_profile = snap.profile;
                        self.poll_rate = snap.rate;
                        self.last_snapshot = Some(snap);
                        self.snapshot_ready = true;
                        self.perf_baseline_valid = true;
                        self.initial_snapshot_requested = false;
                        self.recompute_health();
                        self.sync_drafts_from_selection();
                        // A hot-plug or startup profile apply was waiting for the
                        // ghost-slot baseline; it is safe to write now.
                        if let Some((profile, include_rate, source)) =
                            self.pending_profile_apply.take()
                        {
                            self.apply_profile_to_keyboard_with_source(
                                &profile,
                                include_rate,
                                source,
                            );
                        }
                        self.push_toast("Klavye durumu senkronize edildi", false);
                    }
                    Ok(Err(e)) => {
                        self.initial_snapshot_requested = false;
                        self.snapshot_ready = false;
                        self.perf_baseline_valid = false;
                        self.push_toast(format!("{}: {e}", job.label), true)
                    }
                    Err(TryRecvError::Empty) => remaining.push(job),
                    Err(_) => {}
                },
                JobReply::PerformanceWrite(ref rx) => {
                    match rx.try_recv() {
                        Ok(Ok(perf)) => {
                            self.perf = perf.clone();
                            self.perf_baseline = perf;
                            self.perf_baseline_valid = true;
                            self.recompute_health();
                            self.sync_drafts_from_selection();
                            let (_, _, clock) = current_tr_time();
                            self.last_hw_write_at = Some(clock);
                            if let Some(ov) = &mut self.write_overlay {
                                ov.advance_job(&job.label, None);
                            }
                            self.push_toast(format!("{} tamamlandı", job.label), false);
                        }
                        Ok(Err(e)) => {
                            if let Some(ov) = &mut self.write_overlay {
                                ov.advance_job(&job.label, Some(e.clone()));
                            }
                            self.push_toast(format!("{}: {e}", job.label), true);
                        }
                        Err(TryRecvError::Empty) => remaining.push(job),
                        Err(_) => {
                            if let Some(ov) = &mut self.write_overlay {
                                ov.advance_job(&job.label, Some("HID bağlantısı kesildi".into()));
                            }
                        }
                    }
                }
                JobReply::LightWrite(ref rx) => match rx.try_recv() {
                    Ok(Ok(light)) => {
                        self.hw_custom_mode_active =
                            light.effect == crate::hid::protocol::EFFECT_CUSTOM;
                        let (_, _, clock) = current_tr_time();
                        self.last_hw_write_at = Some(clock);
                        if let Some(ov) = &mut self.write_overlay {
                            ov.advance_job(&job.label, None);
                        }
                        self.push_status_toast("(Oto-Kayıt)", "RGB aydınlatma klavyeye kaydedildi", false);
                    }
                    Ok(Err(e)) => {
                        if let Some(ov) = &mut self.write_overlay {
                            ov.advance_job(&job.label, Some(e.clone()));
                        }
                        self.push_toast(format!("RGB hatası: {e}"), true);
                    }
                    Err(TryRecvError::Empty) => remaining.push(job),
                    Err(_) => {
                        if let Some(ov) = &mut self.write_overlay {
                            ov.advance_job(&job.label, Some("RGB kanalı kapandı".into()));
                        }
                    }
                },
                JobReply::ColorsWrite(ref rx) => match rx.try_recv() {
                    Ok(Ok(())) => {
                        self.hw_custom_mode_active = true;
                        let (_, _, clock) = current_tr_time();
                        self.last_hw_write_at = Some(clock);
                        self.settings.saved_per_key_colors = Some(self.colors.clone());
                        let _ = self.settings.save(&self.paths);
                        self.push_status_toast("(Oto-Kayıt)", format!("{} kaydedildi", job.label), false);
                    }
                    Ok(Err(e)) => self.push_toast(format!("{}: {e}", job.label), true),
                    Err(TryRecvError::Empty) => remaining.push(job),
                    Err(_) => {}
                },
                JobReply::KeyActionsWrite(ref rx)
                | JobReply::SocdWrite(ref rx) => match rx.try_recv() {
                    Ok(Ok(())) => {
                        if let Some(ov) = &mut self.write_overlay {
                            ov.advance_job(&job.label, None);
                        }
                        self.push_toast(format!("{} tamamlandı", job.label), false);
                    }
                    Ok(Err(e)) => {
                        if let Some(ov) = &mut self.write_overlay {
                            ov.advance_job(&job.label, Some(e.clone()));
                        }
                        self.push_toast(format!("{}: {e}", job.label), true);
                    }
                    Err(TryRecvError::Empty) => remaining.push(job),
                    Err(_) => {
                        if let Some(ov) = &mut self.write_overlay {
                            ov.advance_job(&job.label, Some("Tuş katmanı kanalı kapandı".into()));
                        }
                    }
                },
                JobReply::SocdRead(ref rx) => match rx.try_recv() {
                    Ok(Ok(arr)) => self.snap_partners = arr,
                    Ok(Err(_)) => {}
                    Err(TryRecvError::Empty) => remaining.push(job),
                    Err(_) => {}
                },
                JobReply::MacroWrite(slot, ref rx) | JobReply::MacroRead(slot, ref rx) => {
                    match rx.try_recv() {
                        Ok(Ok(def)) => {
                            if let Some(entry) = self.hw_macros.get_mut(slot as usize) {
                                *entry = def;
                            }
                            self.push_toast(format!("Donanım makro slot {} eşitlendi", slot + 1), false);
                        }
                        Ok(Err(e)) => self.push_toast(format!("Makro slot {}: {e}", slot + 1), true),
                        Err(TryRecvError::Empty) => remaining.push(job),
                        Err(_) => {}
                    }
                }
                JobReply::RateWrite(rate, ref rx) => match rx.try_recv() {
                    Ok(Ok(r)) => {
                        self.poll_rate = Some(r);
                        if let Some(ov) = &mut self.write_overlay {
                            ov.advance_job(&job.label, None);
                        }
                        self.push_toast(format!("Yoklama hızı {rate} Hz yapıldı"), false);
                    }
                    Ok(Err(e)) => {
                        if let Some(ov) = &mut self.write_overlay {
                            ov.advance_job(&job.label, Some(e.clone()));
                        }
                        self.push_toast(format!("Polling hatası: {e}"), true);
                    }
                    Err(TryRecvError::Empty) => remaining.push(job),
                    Err(_) => {
                        if let Some(ov) = &mut self.write_overlay {
                            ov.advance_job(&job.label, Some("Polling kanalı kapandı".into()));
                        }
                    }
                },
                JobReply::ProfileSelect(p, ref rx) => match rx.try_recv() {
                    Ok(Ok(prof)) => {
                        self.hw_profile = prof;
                        self.push_toast(format!("Donanım profili {} aktif", p + 1), false);
                        self.request_snapshot();
                    }
                    Ok(Err(e)) => self.push_toast(format!("Profil değişmedi: {e}"), true),
                    Err(TryRecvError::Empty) => remaining.push(job),
                    Err(_) => {}
                },
                JobReply::Wobble(ref rx) => match rx.try_recv() {
                    Ok(Ok(scan)) => {
                        self.drift = scan.drift;
                        self.recompute_health();
                        self.health.touched = scan.touched;
                        self.push_toast(
                            format!("Wobble taraması tamamlandı ({} örnek)", scan.samples),
                            false,
                        );
                    }
                    Ok(Err(e)) => self.push_toast(format!("Tarama hatası: {e}"), true),
                    Err(TryRecvError::Empty) => remaining.push(job),
                    Err(_) => {}
                },
                JobReply::Probe(ref rx) => match rx.try_recv() {
                    Ok(Ok(ver)) => {
                        self.push_toast(
                            format!("Cihaz {:#06X} · FW {}", ver.device_id, ver.firmware_string()),
                            false,
                        );
                    }
                    Ok(Err(e)) => self.push_toast(format!("Probe hatası: {e}"), true),
                    Err(TryRecvError::Empty) => remaining.push(job),
                    Err(_) => {}
                },
                JobReply::Restore(ref rx) => match rx.try_recv() {
                    Ok(Ok(())) => {
                        self.push_toast("Yedek klavyeye geri yüklendi", false);
                        self.request_snapshot();
                    }
                    Ok(Err(e)) => self.push_toast(format!("Geri yükleme hatası: {e}"), true),
                    Err(TryRecvError::Empty) => remaining.push(job),
                    Err(_) => {}
                },
                JobReply::ManualBackupRead(ref rx) => match rx.try_recv() {
                    Ok(Ok(snap)) => match save_user_backup(&self.paths, &snap) {
                        Ok(path) => {
                            self.backups = list_backups(&self.paths);
                            self.last_snapshot = Some(snap);
                            self.push_toast(format!("Kaydedildi: {}", path.display()), false);
                        }
                        Err(e) => self.push_toast(format!("Yedek kaydı başarısız: {e}"), true),
                    },
                    Ok(Err(e)) => self.push_toast(format!("Okuma hatası: {e}"), true),
                    Err(TryRecvError::Empty) => remaining.push(job),
                    Err(_) => {}
                },
            }
        }
        self.pending = remaining;
    }

    pub fn sync_drafts_from_selection(&mut self) {
        let Some(first) = self.selection.sorted().first().copied() else {
            return;
        };
        let i = first as usize;
        if i >= MATRIX_SIZE {
            return;
        }
        self.draft_actuation = self.perf.actuation[i];
        self.draft_release = self.perf.release[i];
        self.draft_rt_on = self.perf.rt_on(i);
        self.draft_rt_press = self.perf.rt_press[i].max(10);
        self.draft_rt_lift = self.perf.rt_lift[i].max(10);
        self.draft_dead = self.perf.dead[i];
        self.continuous_rt = self.draft_rt_on && self.draft_release <= 5;
        if let Some(c) = self.colors.get(i) {
            self.draft_color = *c;
        }
    }

    /// 68 px narrow left rail matching Wootility v5 layout.
    fn draw_nav_rail(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("woot_nav_rail")
            .exact_width(68.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::RAIL)
                    .stroke(Stroke::new(1.0_f32, theme::RAIL_BORDER))
                    .inner_margin(egui::Margin::symmetric(0, 12)),
            )
            .show(ctx, |ui| {
                // Top: minimal KB900L geometric badge + wordmark
                ui.vertical_centered(|ui| {
                    let (logo_rect, logo_resp) =
                        ui.allocate_exact_size(egui::vec2(44.0, 38.0), Sense::click());
                    let logo_bg = Rect::from_center_size(logo_rect.center(), egui::vec2(34.0, 34.0));
                    ui.painter()
                        .rect_filled(logo_bg, 9.0, theme::YELLOW_SOFT);
                    ui.painter().rect_stroke(
                        logo_bg,
                        9.0,
                        Stroke::new(1.0_f32, theme::YELLOW.linear_multiply(0.55)),
                        StrokeKind::Inside,
                    );
                    icons::draw(ui.painter(), logo_rect.center(), 18.0, IconKind::Logo, theme::YELLOW);
                    if logo_resp.clicked() {
                        self.show_about = !self.show_about;
                    }
                    logo_resp.on_hover_text("TahaKey · Havit Gamenote KB900L · Saf Donanım Modu");
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("TahaKey")
                            .size(10.0)
                            .strong()
                            .color(theme::YELLOW),
                    );
                });

                ui.add_space(14.0);

                // Middle: 6 navigation buttons with 3px yellow left indicator
                for tab in Tab::ALL {
                    let selected = self.tab == tab;
                    let (item_rect, resp) =
                        ui.allocate_exact_size(egui::vec2(68.0, 52.0), Sense::click());
                    let hovered = resp.hovered();

                    if selected {
                        let inner = item_rect.shrink2(egui::vec2(6.0, 2.0));
                        ui.painter().rect_filled(inner, 8.0, theme::YELLOW_SOFT);
                        // Bright 3px active indicator strip on the left edge
                        let bar = Rect::from_min_max(
                            Pos2::new(item_rect.min.x, item_rect.min.y + 8.0),
                            Pos2::new(item_rect.min.x + 3.0, item_rect.max.y - 8.0),
                        );
                        ui.painter().rect_filled(bar, 1.5, theme::YELLOW);
                    } else if hovered {
                        let inner = item_rect.shrink2(egui::vec2(6.0, 2.0));
                        ui.painter().rect_filled(inner, 8.0, theme::SURFACE_HOVER);
                    }

                    let icon_col = if selected {
                        theme::YELLOW
                    } else if hovered {
                        theme::TEXT1
                    } else {
                        theme::TEXT2
                    };
                    let icon_center = Pos2::new(item_rect.center().x, item_rect.min.y + 19.0);
                    icons::draw(ui.painter(), icon_center, 18.0, tab.icon(), icon_col);

                    ui.painter().text(
                        Pos2::new(item_rect.center().x, item_rect.min.y + 39.0),
                        egui::Align2::CENTER_CENTER,
                        tab.short_label(),
                        egui::FontId::proportional(10.0),
                        if selected {
                            theme::TEXT1
                        } else if hovered {
                            theme::TEXT2
                        } else {
                            theme::TEXT3
                        },
                    );

                    if resp.clicked() {
                        self.tab = tab;
                        self.settings.last_tab = tab.index();
                        let _ = self.settings.save(&self.paths);
                    }
                    resp.on_hover_text(tab.label());
                    ui.add_space(2.0);
                }

                // Bottom: connection dot + rate + tray / quit controls
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.add_space(4.0);
                    if self.tray.is_some()
                        && theme::ghost_button(ui, "Tray")
                            .on_hover_text("Sistem tepsisine küçült")
                            .clicked()
                    {
                        self.hidden_to_tray = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    }
                    ui.add_space(2.0);
                    if theme::ghost_button(ui, "Çık")
                        .on_hover_text("Ayarları klavye belleğinde bırakıp tamamen kapat")
                        .clicked()
                    {
                        self.should_quit = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    ui.add_space(8.0);

                    // Connection indicator card
                    let (conn_rect, conn_resp) =
                        ui.allocate_exact_size(egui::vec2(56.0, 44.0), Sense::click());
                    let dot_color = if self.status.connected {
                        theme::GREEN
                    } else {
                        theme::RED
                    };
                    let bg_col = if self.status.connected {
                        theme::GREEN_SOFT
                    } else {
                        theme::RED_SOFT
                    };
                    ui.painter().rect_filled(conn_rect, 8.0, bg_col);
                    ui.painter().rect_stroke(
                        conn_rect,
                        8.0,
                        Stroke::new(1.0_f32, dot_color.linear_multiply(0.35)),
                        StrokeKind::Inside,
                    );
                    ui.painter()
                        .circle_filled(Pos2::new(conn_rect.center().x, conn_rect.min.y + 13.0), 4.0, dot_color);
                    let rate_txt = if self.status.connected {
                        self.poll_rate
                            .map(|r| {
                                if r >= 1000 {
                                    format!("{}K Hz", r / 1000)
                                } else {
                                    format!("{r}Hz")
                                }
                            })
                            .unwrap_or_else(|| "Bağlı".into())
                    } else {
                        "Yok".into()
                    };
                    ui.painter().text(
                        Pos2::new(conn_rect.center().x, conn_rect.min.y + 30.0),
                        egui::Align2::CENTER_CENTER,
                        rate_txt,
                        egui::FontId::proportional(10.0),
                        theme::TEXT1,
                    );
                    let tip = if self.status.connected {
                        format!(
                            "TahaKey · Yüklü: {} ({})\nKB900L Bağlı · {} · FW {} · {}",
                            self.hw_loaded_profile_name,
                            self.hw_loaded_source.label(),
                            self.status.interface,
                            self.status.firmware,
                            self.poll_rate
                                .map(|r| format!("{r} Hz"))
                                .unwrap_or_else(|| "Rate ?".into())
                        )
                    } else {
                        format!(
                            "TahaKey · Seçili: {}\nKB900L aranıyor (0x3151:0x502D MI_02) — Yeniden bağlanmak için tıkla",
                            self.hw_loaded_profile_name
                        )
                    };
                    if conn_resp.clicked() {
                        if self.status.connected {
                            self.request_snapshot();
                        } else {
                            self.hid.reconnect();
                        }
                    }
                    conn_resp.on_hover_text(tip);
                });
            });
    }

    /// 48 px compact top bar: Active profile selector + quick select + bright yellow Apply button.
    fn draw_top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("woot_top_bar")
            .exact_height(48.0)
            .frame(
                egui::Frame::new()
                    .fill(theme::RAIL)
                    .stroke(Stroke::new(1.0_f32, theme::RAIL_BORDER))
                    .inner_margin(egui::Margin::symmetric(18, 8)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    // Left: Profile dropdown + New Profile trigger
                    ui.label(
                        RichText::new("PROFİL")
                            .size(10.0)
                            .strong()
                            .color(theme::TEXT3),
                    );
                    let current_name = if self.selected_profile_name.is_empty() {
                        "Profil Seç"
                    } else {
                        self.selected_profile_name.as_str()
                    };
                    let mut picked_profile: Option<GameProfile> = None;
                    egui::ComboBox::from_id_salt("top_profile_combo")
                        .width(185.0)
                        .selected_text(
                            RichText::new(current_name)
                                .size(12.5)
                                .strong()
                                .color(theme::TEXT1),
                        )
                        .show_ui(ui, |ui| {
                            for p in &self.profiles.profiles {
                                let selected = p.name == self.selected_profile_name;
                                let suffix = p
                                    .rate
                                    .map(|r| format!(" ({r} Hz)"))
                                    .unwrap_or_default();
                                if ui
                                    .selectable_label(selected, format!("{}{}", p.name, suffix))
                                    .clicked()
                                {
                                    picked_profile = Some(p.clone());
                                }
                            }
                        });
                    if let Some(p) = picked_profile {
                        tabs::profiles::select_profile(self, &p);
                        self.apply_profile_to_keyboard(&p, true);
                    }

                    if theme::chip(ui, "+ Yeni", false, theme::YELLOW)
                        .on_hover_text("Yeni oyun profili oluştur")
                        .clicked()
                    {
                        self.profile_edit_name = format!("Profil {}", self.profiles.profiles.len() + 1);
                        self.profile_edit_exe.clear();
                        self.profile_edit_rate = Some(1000);
                        self.profile_edit_fn_f1_f8 = false;
                        self.tab = Tab::Profiles;
                    }

                    // Active HID job indicator + dry-run tag (hardware telemetry stays cleanly in subbar)
                    if !self.pending.is_empty() {
                        ui.add_space(6.0);
                        ui.spinner();
                        ui.label(
                            RichText::new(&self.pending[0].label)
                                .size(11.5)
                                .color(theme::CYAN),
                        );
                    } else if !self.status.connected {
                        ui.add_space(6.0);
                        theme::pill(ui, "○ Klavye Bağlı Değil", theme::RED, theme::RED_SOFT);
                    }

                    if self.status.dry_run {
                        theme::pill(ui, "DRY-RUN", theme::YELLOW, theme::YELLOW_SOFT);
                    }

                    // Right: Sleek unified utility pill + Primary Yellow Apply CTA
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let dirty_count = self.cached_dirty_keys.len();
                        let apply_lbl = if dirty_count > 0 {
                            format!("Klavyeye Yaz ({dirty_count})")
                        } else {
                            "Klavyeye Yaz".into()
                        };
                        if theme::primary_yellow_button(ui, &apply_lbl).clicked() {
                            self.write_current_perf_with_overlay(true);
                        }

                        if dirty_count > 0
                            && theme::chip(ui, "Geri Al", false, theme::RED)
                                .on_hover_text("Kaydedilmemiş taslak değişiklikleri geri al")
                                .clicked()
                        {
                            self.perf = self.perf_baseline.clone();
                            self.recompute_health();
                            self.sync_drafts_from_selection();
                        }

                        egui::Frame::new()
                            .fill(theme::WELL)
                            .stroke(Stroke::new(1.0_f32, theme::SURFACE_BORDER))
                            .corner_radius(egui::CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    let util_btn = |ui: &mut egui::Ui, label: &str, tip: &str| -> bool {
                                        ui.add(
                                            egui::Button::new(
                                                RichText::new(label).size(11.5).color(theme::TEXT2),
                                            )
                                            .fill(egui::Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE)
                                            .corner_radius(egui::CornerRadius::same(6))
                                            .min_size(egui::vec2(26.0, 24.0)),
                                        )
                                        .on_hover_text(tip)
                                        .clicked()
                                    };
                                    if util_btn(ui, "↻", "Klavyeden mevcut tabloları yeniden oku") {
                                        self.request_snapshot();
                                    }
                                    ui.label(RichText::new("·").color(theme::TEXT3));
                                    if util_btn(ui, "⌘ Ara", "Hızlı Komut Paleti (Ctrl+K)") {
                                        self.cmd_palette_open = !self.cmd_palette_open;
                                    }
                                    ui.label(RichText::new("·").color(theme::TEXT3));
                                    if util_btn(ui, "⊟ Mini", "340x54 px Kompakt Mini-Bar Moduna Geç") {
                                        self.set_mini_mode(ctx, true);
                                    }
                                });
                            });
                    });
                });
            });
    }

    fn draw_toast_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("woot_toast_bar")
            .frame(
                egui::Frame::new()
                    .fill(theme::RAIL)
                    .stroke(Stroke::new(1.0_f32, theme::RAIL_BORDER))
                    .inner_margin(egui::Margin::symmetric(18, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    // Dedicated bottom-left slot for live keystrokes (Basılı / Son Tuş) — works via HID live or OS input
                    let mut active_held: Vec<u8> = self.prev_pressed.iter().copied().collect();
                    for &idx in &self.os_pressed {
                        if !active_held.contains(&idx) {
                            active_held.push(idx);
                        }
                    }
                    active_held.sort_by_key(|&idx| {
                        std::cmp::Reverse(self.live.get(idx as usize).copied().unwrap_or(0))
                    });
                    if !active_held.is_empty() {
                        let summary: Vec<String> = active_held
                            .iter()
                            .take(4)
                            .map(|&idx| {
                                let mm = self.live.get(idx as usize).copied().unwrap_or(0);
                                let lbl = self.keymap.label_for(Some(idx));
                                if mm > 0 {
                                    format!("{lbl} ({:.2}mm)", mm as f32 / 100.0)
                                } else {
                                    lbl
                                }
                            })
                            .collect();
                        theme::pill(
                            ui,
                            &format!("⌨ Basılı: {}", summary.join(" + ")),
                            theme::CYAN,
                            theme::CYAN_SOFT,
                        );
                    } else if let Some((idx, _, mm)) = self.last_keystroke {
                        let lbl = self.keymap.label_for(Some(idx));
                        let txt = if mm > 0 {
                            format!("⌨ Son Tuş: {lbl} (#{idx} · {:.2}mm)", mm as f32 / 100.0)
                        } else {
                            format!("⌨ Son Tuş: {lbl} (#{idx})")
                        };
                        theme::pill(ui, &txt, theme::YELLOW, theme::YELLOW_SOFT);
                    } else {
                        ui.label(
                            RichText::new("⌨ Basılı / Son Tuş: Bekleniyor…")
                                .size(11.0)
                                .color(theme::TEXT3),
                        );
                    }

                    if let Some(batt) = &self.dex_battery {
                        let charge_sym = if batt.charging { "⚡" } else { "🔋" };
                        theme::pill(
                            ui,
                            &format!("{charge_sym} DEX %{}", batt.percent),
                            theme::GREEN,
                            theme::GREEN_SOFT,
                        );
                    }
                    if self.settings.event_timer_enabled {
                        theme::pill(
                            ui,
                            &format!(
                                "TR {} · {} {} dk",
                                self.tr_clock, self.tr_upcoming.name, self.tr_upcoming.mins_left
                            ),
                            theme::PURPLE,
                            theme::PURPLE_SOFT,
                        );
                    }

                    if self.osl_armed {
                        theme::pill(ui, "OSL: Fn HAZIR", theme::CYAN, theme::CYAN_SOFT);
                    }
                    if self.layer_locked {
                        theme::pill(ui, "FN KİLİT: F1–F8", theme::PURPLE, theme::PURPLE_SOFT);
                    }
                    if self.hotplug_reconnect_count > 0 {
                        theme::pill(
                            ui,
                            &format!("🔌 Hot-Plug ×{}", self.hotplug_reconnect_count),
                            theme::GREEN,
                            theme::GREEN_SOFT,
                        );
                    }

                    for (msg, _, err) in &self.toast {
                        let (fg, bg) = if *err {
                            (theme::RED, theme::RED_SOFT)
                        } else {
                            (theme::GREEN, theme::GREEN_SOFT)
                        };
                        theme::pill(ui, msg, fg, bg);
                    }
                });
            });
    }

    pub fn open_restore_confirm(&mut self, path: PathBuf, label: String, dry_run_only: bool) {
        let preview = load_backup(&path).map(|snap| {
            snap.diff_against(
                &self.perf,
                &self.light,
                &self.colors,
                &self.keymap_actions,
                &self.fn_actions,
                self.poll_rate,
                &self.cached_keymap_indices,
            )
        });
        self.confirm = Some(ConfirmAction::RestoreBackup {
            path,
            label,
            preview,
            dry_run_only,
        });
    }

    fn draw_modals(&mut self, ctx: &egui::Context) {
        if self.show_about {
            let mut open = self.show_about;
            egui::Window::new("TahaKey · Havit Gamenote KB900L")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("TahaKey — Havit Gamenote KB900L (67 Tuş %65 Hall Effect)")
                            .strong()
                            .color(theme::YELLOW),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Sürüm {} · VID:PID 0x3151:0x502D · MI_02",
                            env!("CARGO_PKG_VERSION")
                        ))
                        .small()
                        .color(theme::TEXT2),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Anti-Cheat & Donanım Güvenlik Garantisi:")
                            .strong()
                            .color(theme::GREEN),
                    );
                    ui.label("• Sıfır Win32 global hook (SetWindowsHookExW yok) ve sıfır SendInput.");
                    ui.label("• Sıfır firmware/DFU veya SET_RESET (0x01) komutu.");
                    ui.label("• İlk yazma öncesi otomatik initial_backup_*.json yedeği.");
                    ui.label("• Tüm ayarlar doğrudan klavye belleğine yazılır (uygulama kapalıyken de çalışır).");
                });
            self.show_about = open;
        }

        let Some(action) = self.confirm.clone() else {
            return;
        };
        let mut close = false;
        egui::Window::new("Donanım Yazma Onayı")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                match &action {
                    ConfirmAction::ApplySafeFix(fixed) => {
                        ui.label("67 aktif tuş için hesaplanan güvenli değerler klavyeye yazılsın mı?");
                        ui.label(
                            RichText::new(fixed.summary(&self.keymap.indices()))
                                .small()
                                .color(theme::YELLOW),
                        );
                    }
                    ConfirmAction::RestoreBackup {
                        label,
                        preview,
                        dry_run_only,
                        ..
                    } => {
                        let heading = if *dry_run_only {
                            format!("Salt-Okunur Yedek Doğrulama & Diff: {label}")
                        } else {
                            format!("Yedek geri yüklensin mi: {label}?")
                        };
                        ui.label(RichText::new(heading).strong());
                        match preview {
                            Ok(diff) => {
                                theme::pill(
                                    ui,
                                    "✓ Şema ve 67-tuş aralıkları doğrulandı",
                                    theme::GREEN,
                                    theme::GREEN_SOFT,
                                );
                                ui.label(
                                    RichText::new(format!("İçerik: {}", diff.snapshot_summary))
                                        .small()
                                        .color(theme::TEXT1),
                                );
                                let rate_txt = match diff.rate_change {
                                    Some((from, to)) => format!(
                                        "{} -> {} Hz",
                                        from.map(|r| r.to_string()).unwrap_or_else(|| "?".into()),
                                        to.map(|r| r.to_string()).unwrap_or_else(|| "?".into()),
                                    ),
                                    None => "Değişmiyor".into(),
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "Dry-Run Farkı (67 aktif tuş): Performans {} tuş · RGB {} tuş · Katman/Remap {} tuş · Efekt: {} · Polling: {}",
                                        diff.perf_changed_keys,
                                        diff.color_changed_keys,
                                        diff.remap_changed_keys,
                                        if diff.light_changed { "Değişecek" } else { "Aynı" },
                                        rate_txt
                                    ))
                                    .small()
                                    .color(theme::CYAN),
                                );
                            }
                            Err(e) => {
                                theme::pill(
                                    ui,
                                    &format!("Doğrulama hatası: {e}"),
                                    theme::RED,
                                    theme::RED_SOFT,
                                );
                            }
                        }
                        if !*dry_run_only {
                            ui.label(
                                RichText::new("Onaylarsanız önce mevcut durumun before_restore yedeği alınır (59 ghost slot korunur).")
                                    .small()
                                    .color(theme::TEXT2),
                            );
                        }
                    }
                    ConfirmAction::FactoryReset => {
                        ui.label("Tüm TahaKey ayarları ve kullanıcı profilleri fabrika varsayılanlarına sıfırlansın mı?");
                        ui.label(
                            RichText::new("Güvenlik yedeğiniz (backups/initial_backup_*.json) korunur.")
                                .small()
                                .color(theme::YELLOW),
                        );
                    }
                }
                ui.add_space(10.0);
                let can_write = match &action {
                    ConfirmAction::RestoreBackup { preview, .. } => {
                        preview.is_ok() && !self.settings.tournament_mode
                    }
                    ConfirmAction::ApplySafeFix(_) => !self.settings.tournament_mode,
                    ConfirmAction::FactoryReset => true,
                };
                ui.horizontal(|ui| {
                    let confirm_lbl = match &action {
                        ConfirmAction::RestoreBackup { dry_run_only: true, .. } => {
                            "Yedeği Şimdi Yükle"
                        }
                        _ => "Onayla ve Yaz",
                    };
                    if ui
                        .add_enabled_ui(can_write, |ui| theme::primary_yellow_button(ui, confirm_lbl))
                        .inner
                        .clicked()
                    {
                        match action.clone() {
                            ConfirmAction::ApplySafeFix(fixed) => {
                                self.perf = fixed.clone();
                                if let Some(rx) =
                                    self.hid.write_performance(fixed, self.keymap.indices())
                                {
                                    self.pending.push(PendingJob {
                                        label: "Güvenli düzeltme".into(),
                                        reply: JobReply::PerformanceWrite(rx),
                                    });
                                }
                            }
                            ConfirmAction::RestoreBackup { path, .. } => match load_backup(&path) {
                                Ok(snap) => {
                                    if let Some(curr) = &self.last_snapshot {
                                        let _ = save_with_prefix(&self.paths, "before_restore", curr);
                                        self.backups = list_backups(&self.paths);
                                    }
                                    if let Some(rx) =
                                        self.hid.restore_snapshot(snap, self.keymap.indices())
                                    {
                                        self.pending.push(PendingJob {
                                            label: "Yedek geri yükleniyor".into(),
                                            reply: JobReply::Restore(rx),
                                        });
                                    }
                                }
                                Err(e) => self.push_toast(format!("Yedek okunamadı: {e}"), true),
                            },
                            ConfirmAction::FactoryReset => match factory_reset_data(&self.paths) {
                                Ok((settings, profiles)) => {
                                    self.settings = settings;
                                    self.profiles = profiles;
                                    self.theme_dirty = true;
                                    if let Some(def) = self.profiles.default_profile().cloned() {
                                        tabs::profiles::select_profile(self, &def);
                                        self.apply_profile_to_keyboard(&def, true);
                                    }
                                    self.push_toast("TahaKey fabrika ayarlarına sıfırlandı", false);
                                }
                                Err(e) => self.push_toast(format!("Sıfırlama hatası: {e}"), true),
                            },
                        }
                        close = true;
                    }
                    if theme::ghost_button(ui, "Vazgeç").clicked() {
                        close = true;
                    }
                });
            });
        if close {
            self.confirm = None;
        }
    }
}

impl App {
    fn draw_write_overlay(&mut self, ctx: &egui::Context) {
        let Some(ov) = self.write_overlay.clone() else {
            return;
        };

        // Auto-dismiss cleanly 2.6 seconds after successful completion (or via Escape / button)
        if ov.error.is_none()
            && ov
                .finished_at
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(2600))
        {
            self.write_overlay = None;
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.write_overlay = None;
            return;
        }

        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("tahakey_write_backdrop"))
            .fixed_pos(screen.min)
            .order(egui::Order::Middle)
            .interactable(false)
            .show(ctx, |ui| {
                ui.painter().rect_filled(
                    screen,
                    0.0,
                    egui::Color32::from_black_alpha(135),
                );
            });

        let pct = ov.percent();
        let done = ov.finished_at.is_some();
        let failed = ov.error.is_some();
        let accent = if failed {
            theme::RED
        } else if done {
            theme::GREEN
        } else {
            theme::YELLOW
        };
        let elapsed_s = ov
            .finished_at
            .map(|f| f.duration_since(ov.started_at))
            .unwrap_or_else(|| ov.started_at.elapsed())
            .as_secs_f32();

        let mut dismiss = false;
        egui::Area::new(egui::Id::new("tahakey_write_overlay"))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::SURFACE)
                    .stroke(Stroke::new(1.8_f32, accent))
                    .corner_radius(egui::CornerRadius::same(14))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 28,
                        spread: 4,
                        color: egui::Color32::from_black_alpha(165),
                    })
                    .inner_margin(egui::Margin::symmetric(22, 18))
                    .show(ui, |ui| {
                        ui.set_width(420.0);

                        // Top header row: eyebrow + source & big percentage badge
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                theme::eyebrow(ui, "TAHAKEY DONANIM SENKRONİZASYONU");
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(&ov.profile_name)
                                        .size(18.0)
                                        .strong()
                                        .color(theme::TEXT1),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let (badge_fg, badge_bg) = if failed {
                                    (theme::RED, theme::RED_SOFT)
                                } else if done {
                                    (theme::GREEN, theme::GREEN_SOFT)
                                } else {
                                    (theme::YELLOW, theme::YELLOW_SOFT)
                                };
                                egui::Frame::new()
                                    .fill(badge_bg)
                                    .stroke(Stroke::new(1.2_f32, badge_fg))
                                    .corner_radius(egui::CornerRadius::same(10))
                                    .inner_margin(egui::Margin::symmetric(12, 6))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("%{pct}"))
                                                .monospace()
                                                .size(20.0)
                                                .strong()
                                                .color(badge_fg),
                                        );
                                    });
                            });
                        });

                        ui.add_space(12.0);

                        // Glowing custom progress track
                        let bar_w = ui.available_width();
                        let (bar_rect, _) =
                            ui.allocate_exact_size(egui::vec2(bar_w, 12.0), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(bar_rect, 6.0, theme::WELL);
                        p.rect_stroke(
                            bar_rect,
                            6.0,
                            Stroke::new(1.0_f32, theme::SURFACE_BORDER),
                            StrokeKind::Inside,
                        );
                        let frac = (pct as f32 / 100.0).clamp(0.0, 1.0);
                        if frac > 0.0 {
                            let fill_w = (bar_rect.width() * frac).max(12.0);
                            let fill_rect = Rect::from_min_max(
                                bar_rect.min,
                                Pos2::new(bar_rect.left() + fill_w, bar_rect.max.y),
                            );
                            p.rect_filled(fill_rect.expand(2.0), 7.0, accent.gamma_multiply(0.22));
                            p.rect_filled(fill_rect, 6.0, accent);
                            p.line_segment(
                                [
                                    Pos2::new(fill_rect.left() + 4.0, fill_rect.top() + 2.2),
                                    Pos2::new(fill_rect.right() - 4.0, fill_rect.top() + 2.2),
                                ],
                                Stroke::new(1.2_f32, egui::Color32::from_white_alpha(80)),
                            );
                        }

                        ui.add_space(10.0);

                        // Status headline + step progress
                        if let Some(err) = &ov.error {
                            ui.label(
                                RichText::new(format!("✕ Klavyeye yazma başarısız: {err}"))
                                    .size(13.0)
                                    .strong()
                                    .color(theme::RED),
                            );
                        } else if done {
                            let msg = if ov.already_synced {
                                format!("✓ {} klavye belleğinde güncel ve aktif!", ov.profile_name)
                            } else {
                                format!("✓ {} başarıyla klavyeye yazıldı!", ov.profile_name)
                            };
                            ui.label(
                                RichText::new(msg)
                                    .size(13.5)
                                    .strong()
                                    .color(theme::GREEN),
                            );
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(&ov.step_label)
                                    .small()
                                    .color(theme::TEXT2),
                            );
                        } else {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    RichText::new(&ov.step_label)
                                        .size(12.5)
                                        .color(theme::TEXT1),
                                );
                            });
                        }

                        ui.add_space(10.0);

                        // Bottom metadata pills + dismiss action
                        ui.horizontal(|ui| {
                            theme::pill(
                                ui,
                                &format!("Kaynak: {}", ov.source_label),
                                theme::CYAN,
                                theme::CYAN_SOFT,
                            );
                            theme::pill(ui, &ov.rate_label, theme::PURPLE, theme::PURPLE_SOFT);
                            if ov.total_jobs > 0 {
                                theme::pill(
                                    ui,
                                    &format!("Adım {}/{}", ov.completed_jobs, ov.total_jobs),
                                    theme::TEXT2,
                                    theme::WELL,
                                );
                            }
                            theme::pill(
                                ui,
                                &format!("{elapsed_s:.2} sn"),
                                theme::TEXT2,
                                theme::WELL,
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if done {
                                    if theme::primary_yellow_button(ui, "Tamam").clicked() {
                                        dismiss = true;
                                    }
                                } else if theme::ghost_button(ui, "Gizle").clicked() {
                                    dismiss = true;
                                }
                            });
                        });
                    });
            });

        if dismiss {
            self.write_overlay = None;
        }
    }

    fn draw_mini_bar(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::RAIL)
                    .stroke(Stroke::new(1.0_f32, theme::YELLOW.gamma_multiply(0.5)))
                    .inner_margin(egui::Margin::symmetric(8, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let mut picked: Option<GameProfile> = None;
                    egui::ComboBox::from_id_salt("mini_prof_pick")
                        .width(142.0)
                        .selected_text(RichText::new(&self.selected_profile_name).size(11.5).strong().color(theme::TEXT1))
                        .show_ui(ui, |ui| {
                            for p in &self.profiles.profiles {
                                if ui.selectable_label(p.name == self.selected_profile_name, &p.name).clicked() {
                                    picked = Some(p.clone());
                                }
                            }
                        });
                    if let Some(p) = picked {
                        tabs::profiles::select_profile(self, &p);
                        self.apply_profile_to_keyboard(&p, true);
                    }
                    let rate_txt = self
                        .poll_rate
                        .map(|r| format!("{r}Hz"))
                        .unwrap_or_else(|| "—".into());
                    theme::pill(ui, &rate_txt, theme::CYAN, theme::CYAN_SOFT);
                    if let Some(b) = &self.dex_battery {
                        theme::pill(ui, &format!("{}%", b.percent), theme::GREEN, theme::GREEN_SOFT);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::primary_yellow_button(ui, "↗").on_hover_text("Tam pencereye dön").clicked() {
                            self.set_mini_mode(ctx, false);
                        }
                    });
                });
            });
    }

    fn draw_command_palette(&mut self, ctx: &egui::Context) {
        if !self.cmd_palette_open {
            return;
        }
        let mut close = false;
        let q = self.cmd_query.trim().to_ascii_lowercase();
        egui::Window::new("⌘ Komut Paleti (Ctrl+K)")
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 96.0])
            .show(ctx, |ui| {
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.cmd_query)
                        .hint_text("Ara: ko, priest, cs2, 8000, kalibre, yedek, rgb, mini…")
                        .desired_width(f32::INFINITY),
                );
                resp.request_focus();
                ui.add_space(6.0);

                #[derive(Clone)]
                enum CmdAction {
                    Profile(Box<GameProfile>),
                    CycleProfile,
                    ToggleLayerLock,
                    Rate(u32),
                    ToggleTachyon,
                    Calibrate,
                    Backup,
                    Tab(Tab),
                    ToggleMini,
                }
                let mut entries: Vec<(String, CmdAction)> = Vec::new();
                entries.push((
                    "Alt-Profil Döngüsü (Sonraki Profile Geç + RGB Flaş)".into(),
                    CmdAction::CycleProfile,
                ));
                entries.push((
                    "Fn Katman Kilidi Aç / Kapat (1–8 <-> F1–F8)".into(),
                    CmdAction::ToggleLayerLock,
                ));
                let tach_lbl = if self.tachyon.enabled {
                    "Tachyon Modu Kapat (Düşük Gecikme / Low Latency)"
                } else {
                    "Tachyon Modu Aç (Düşük Gecikme / Low Latency 8000 Hz)"
                };
                entries.push((tach_lbl.into(), CmdAction::ToggleTachyon));
                for p in &self.profiles.profiles {
                    entries.push((format!("Profil Uygula: {}", p.name), CmdAction::Profile(Box::new(p.clone()))));
                }
                for r in [8000u32, 4000, 2000, 1000] {
                    entries.push((format!("Polling Rate: {r} Hz yap"), CmdAction::Rate(r)));
                }
                entries.push(("Kalibre Et: Sıfır Noktası (Sıcaklık Kayması)".into(), CmdAction::Calibrate));
                entries.push(("Yedek Al (Anlık Tam Snapshot)".into(), CmdAction::Backup));
                entries.push(("Aydınlatma & Fırça (RGB)".into(), CmdAction::Tab(Tab::Lighting)));
                entries.push(("Mini-Bar Moduna Geç (340x54)".into(), CmdAction::ToggleMini));

                let filtered: Vec<_> = entries
                    .into_iter()
                    .filter(|(lbl, _)| q.is_empty() || lbl.to_ascii_lowercase().contains(&q))
                    .take(8)
                    .collect();

                let enter_hit = ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close = true;
                }

                let mut chosen: Option<CmdAction> = None;
                for (i, (lbl, act)) in filtered.iter().enumerate() {
                    if ui.selectable_label(i == 0, lbl).clicked() || (i == 0 && enter_hit) {
                        chosen = Some(act.clone());
                    }
                }
                if let Some(act) = chosen {
                    match act {
                        CmdAction::ToggleTachyon => self.set_tachyon(!self.tachyon.enabled),
                        CmdAction::CycleProfile => self.cycle_next_profile(),
                        CmdAction::ToggleLayerLock => self.toggle_layer_lock(),
                        CmdAction::Profile(p) => {
                            tabs::profiles::select_profile(self, &p);
                            self.apply_profile_to_keyboard(&p, true);
                        }
                        CmdAction::Rate(r) => {
                            if let Some(rx) = self.hid.write_rate(r) {
                                self.pending.push(PendingJob {
                                    label: format!("Set {r} Hz"),
                                    reply: JobReply::RateWrite(r, rx),
                                });
                            }
                        }
                        CmdAction::Calibrate => {
                            self.tab = Tab::LiveCalibration;
                            self.start_zero_calibration();
                        }
                        CmdAction::Backup => {
                            if let Some(rx) = self.hid.read_snapshot(self.keymap.indices(), self.keymap.model.clone()) {
                                self.pending.push(PendingJob {
                                    label: "Manual backup".into(),
                                    reply: JobReply::ManualBackupRead(rx),
                                });
                            }
                        }
                        CmdAction::Tab(t) => self.tab = t,
                        CmdAction::ToggleMini => self.set_mini_mode(ctx, !self.mini_mode),
                    }
                    close = true;
                }
            });
        if close {
            self.cmd_palette_open = false;
            self.cmd_query.clear();
        }
    }

    fn draw_active_profile_subbar(&self, ui: &mut egui::Ui) {
        let dirty = self.cached_dirty_keys.len();
        let active_rt_keys = self
            .cached_keymap_indices
            .iter()
            .filter(|&&idx| self.perf.rt_on(idx as usize))
            .count();
        let rate_str = self
            .poll_rate
            .map(|r| format!("{r} Hz"))
            .unwrap_or_else(|| "Bilinmiyor".into());
        let latency_str = match self.poll_rate {
            Some(8000) => "0.125 ms".to_string(),
            Some(4000) => "0.250 ms".to_string(),
            Some(2000) => "0.500 ms".to_string(),
            Some(1000) => "1.000 ms".to_string(),
            Some(r) if r > 0 => format!("{:.2} ms", 1000.0 / r as f32),
            _ => "—".to_string(),
        };
        let layer_info = if self.layer_locked {
            "Fn Kilit (F1–F8)"
        } else if self.osl_armed {
            "One-Shot Fn"
        } else {
            "Normal Katman"
        };

        theme::subcard_full(ui, |ui| {
            ui.horizontal(|ui| {
                theme::metric_badge(
                    ui,
                    "YÜKLÜ",
                    &self.hw_loaded_profile_name,
                    theme::YELLOW,
                );
                theme::metric_badge(
                    ui,
                    "USB",
                    &format!("{rate_str} · {latency_str}"),
                    theme::CYAN,
                );
                theme::metric_badge(
                    ui,
                    "RT",
                    &format!("{active_rt_keys}/67 Tuş"),
                    if active_rt_keys > 0 { theme::CYAN } else { theme::TEXT2 },
                );
                theme::metric_badge(
                    ui,
                    "KATMAN",
                    layer_info,
                    if self.layer_locked || self.osl_armed { theme::PURPLE } else { theme::TEXT2 },
                );
                theme::pill(
                    ui,
                    &format!("Kaynak: {}", self.hw_loaded_source.label()),
                    theme::TEXT2,
                    theme::SURFACE,
                );
                if self.tachyon.enabled {
                    theme::pill(ui, "⚡ TACHYON", theme::PURPLE, theme::PURPLE_SOFT);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if dirty > 0 {
                        if self.settings.auto_write_keyboard && self.perf_auto_sync_due.is_some() {
                            theme::pill(ui, "⏳ Oto-Kayıt Uygulanıyor…", theme::CYAN, theme::CYAN_SOFT);
                        } else {
                            theme::pill(
                                ui,
                                &format!("● Kaydedilmemiş {dirty} tuş"),
                                theme::YELLOW,
                                theme::YELLOW_SOFT,
                            );
                        }
                    } else {
                        let sync_txt = if let Some(t) = &self.last_hw_write_at {
                            format!("✓ Senkronize ({t})")
                        } else {
                            "✓ Senkronize".into()
                        };
                        theme::pill(ui, &sync_txt, theme::GREEN, theme::GREEN_SOFT);
                    }
                });
            });
        });
    }
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.graceful_shutdown();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.theme_dirty || !self.dwm_applied {
            let accent = theme::parse_hex_color(&self.settings.accent_hex);
            theme::apply_visuals_with(ctx, self.settings.dark_theme, accent);
            theme::apply_win11_titlebar(self.settings.dark_theme);
            self.dwm_applied = true;
            self.theme_dirty = false;
        }

        if self.tray.is_some() {
            crate::ui::tray::register_window_context(ctx);
            if crate::ui::tray::take_show_requested() {
                self.hidden_to_tray = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            if crate::ui::tray::is_quit_requested() {
                self.should_quit = true;
            }
        }

        if ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command) && i.key_pressed(egui::Key::K)) {
            self.cmd_palette_open = !self.cmd_palette_open;
        }

        self.poll_background(ctx);
        self.refresh_dirty_keys();

        if !self.should_quit
            && self.settings.minimize_to_tray
            && self.tray.is_some()
            && ctx.input(|i| i.viewport().close_requested())
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hidden_to_tray = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if self.settings.hide_on_minimize
            && self.tray.is_some()
            && !self.hidden_to_tray
            && ctx.input(|i| i.viewport().minimized) == Some(true)
        {
            self.hidden_to_tray = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        // Zero UI layout or GPU tessellation overhead while minimized to the system tray.
        if self.hidden_to_tray {
            ctx.request_repaint_after(Duration::from_millis(450));
            return;
        }

        if self.mini_mode {
            self.draw_mini_bar(ctx);
            self.draw_command_palette(ctx);
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }

        self.draw_nav_rail(ctx);
        self.draw_top_bar(ctx);
        self.draw_toast_bar(ctx);

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(18, 10)),
            )
            .show(ctx, |ui| {
                self.draw_active_profile_subbar(ui);
                ui.add_space(6.0);
                match self.tab {
                    Tab::Performance => tabs::performance::show(self, ui),
                    Tab::Lighting => tabs::lighting::show(self, ui),
                    Tab::RemapMacros => tabs::remap_macros::show(self, ui),
                    Tab::Profiles => tabs::profiles::show(self, ui),
                    Tab::LiveCalibration => tabs::live_calibration::show(self, ui),
                    Tab::Diagnostics => tabs::diagnostics::show(self, ui),
                }
            });

        self.draw_modals(ctx);
        self.draw_write_overlay(ctx);
        self.draw_command_palette(ctx);

        let hw_preview_animating = self.tab == Tab::Lighting
            && !self.tachyon.enabled
            && self.light.effect != 0
            && self.light.effect != crate::hid::protocol::EFFECT_CUSTOM
            && self.light.effect != 1;
        let interval = if self.live_active
            || self.focus_live_running
            || !self.os_pressed.is_empty()
            || self.sim_travel_mm > 1.0
            || self.calibration.is_some()
            || self.zero_cal.is_some()
            || self.write_overlay.is_some()
            || hw_preview_animating
            || (!self.tachyon.enabled
                && matches!(
                    self.settings.rgb_mode,
                    DynamicRgbMode::WasapiVisualizer | DynamicRgbMode::Ambilight
                ))
            || !self.ripple_events.is_empty()
            || self.perf_auto_sync_due.is_some()
            || self.light_auto_sync_due.is_some()
            || self.colors_auto_sync_due.is_some()
        {
            Duration::from_millis(33)
        } else {
            Duration::from_millis(300)
        };
        ctx.request_repaint_after(interval);
    }
}

fn collect_focused_os_keys(ctx: &egui::Context) -> HashSet<u8> {
    let mut out = HashSet::new();
    ctx.input(|i| {
        for key in &i.keys_down {
            if let Some(idx) = egui_key_to_kb900l_idx(*key) {
                out.insert(idx);
            }
        }
        for ev in &i.events {
            match ev {
                egui::Event::Key {
                    key,
                    pressed: true,
                    ..
                } => {
                    if let Some(idx) = egui_key_to_kb900l_idx(*key) {
                        out.insert(idx);
                    }
                }
                egui::Event::Text(text) => {
                    for ch in text.chars() {
                        if let Some(idx) = turkish_text_to_kb900l_idx(ch) {
                            out.insert(idx);
                        }
                    }
                }
                _ => {}
            }
        }
        if i.modifiers.ctrl {
            out.insert(5);
        }
        if i.modifiers.shift {
            out.insert(4);
        }
        if i.modifiers.alt {
            out.insert(23);
        }
    });
    out
}

fn turkish_text_to_kb900l_idx(ch: char) -> Option<u8> {
    match ch {
        'ğ' | 'Ğ' => Some(68),
        'ü' | 'Ü' => Some(74),
        'ş' | 'Ş' => Some(63),
        'İ' => Some(69),
        'ö' | 'Ö' => Some(58),
        'ç' | 'Ç' => Some(64),
        _ => None,
    }
}

fn egui_key_to_kb900l_idx(key: egui::Key) -> Option<u8> {
    use egui::Key;
    Some(match key {
        Key::Escape => 1,
        Key::Num1 => 7,
        Key::Num2 => 13,
        Key::Num3 => 19,
        Key::Num4 => 25,
        Key::Num5 => 31,
        Key::Num6 => 37,
        Key::Num7 => 43,
        Key::Num8 => 49,
        Key::Num9 => 55,
        Key::Num0 => 61,
        Key::Minus => 67,
        Key::Equals => 73,
        Key::Backspace => 79,
        Key::Insert => 85,
        Key::Tab => 2,
        Key::Q => 8,
        Key::W => 14,
        Key::E => 20,
        Key::R => 26,
        Key::T => 32,
        Key::Y => 38,
        Key::U => 44,
        Key::I => 50,
        Key::O => 56,
        Key::P => 62,
        Key::OpenBracket => 68,
        Key::CloseBracket => 74,
        Key::Backslash => 80,
        Key::Delete => 86,
        Key::A => 9,
        Key::S => 15,
        Key::D => 21,
        Key::F => 27,
        Key::G => 33,
        Key::H => 39,
        Key::J => 45,
        Key::K => 51,
        Key::L => 57,
        Key::Semicolon => 63,
        Key::Quote => 69,
        Key::Enter => 81,
        Key::PageUp => 87,
        Key::Z => 16,
        Key::X => 22,
        Key::C => 28,
        Key::V => 34,
        Key::B => 40,
        Key::N => 46,
        Key::M => 52,
        Key::Comma => 58,
        Key::Period => 64,
        Key::Slash => 70,
        Key::ArrowUp => 82,
        Key::PageDown => 88,
        Key::Space => 41,
        Key::ArrowLeft => 77,
        Key::ArrowDown => 83,
        Key::ArrowRight => 89,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_write_overlay_tracks_percentage_and_completion() {
        let perf_prog = Arc::new(AtomicU8::new(50));
        let mut q = VecDeque::new();
        q.push_back("CS2 performans".to_string());
        q.push_back("8000 Hz".to_string());
        let mut ov = ProfileWriteOverlay {
            profile_name: "CS2".into(),
            source_label: "Manuel".into(),
            rate_label: "8000 Hz".into(),
            total_jobs: 2,
            completed_jobs: 0,
            tracked_labels: q,
            step_label: "İşleniyor".into(),
            perf_progress: Some(perf_prog.clone()),
            started_at: Instant::now(),
            finished_at: None,
            error: None,
            already_synced: false,
        };
        assert_eq!(ov.percent(), 25);
        perf_prog.store(100, Ordering::Relaxed);
        ov.advance_job("CS2 performans", None);
        assert!(ov.finished_at.is_none());
        assert!(ov.percent() >= 50 && ov.percent() < 100);
        ov.advance_job("8000 Hz", None);
        assert!(ov.finished_at.is_some());
        assert!(ov.error.is_none());
        assert_eq!(ov.percent(), 100);
    }
}
