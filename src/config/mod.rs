//! Paths, persisted app settings, and the externally calibratable keymap.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::profile::{MacroDef, TachyonState};

pub mod backup;
pub mod profile;
pub mod share_code;
pub mod windows_integration;
pub mod zip_backup;

pub const MATRIX_SIZE: usize = 126;
pub const KEY_COUNT: usize = 67;
/// Baseline idle sensor noise estimate (0.05 mm) used before a real wobble scan.
pub const DEFAULT_DRIFT_FALLBACK: u16 = 5;

#[derive(Clone, Debug)]
pub struct Paths {
    pub base: PathBuf,
    pub assets: PathBuf,
    pub data: PathBuf,
    pub backups: PathBuf,
    pub logs: PathBuf,
    pub exports: PathBuf,
    pub keymap_override: PathBuf,
    pub settings: PathBuf,
    pub profiles: PathBuf,
    pub portable: bool,
}

impl Paths {
    pub fn discover() -> Self {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| cwd.clone());

        let mut env_home = None;
        if let Ok(home) = std::env::var("KB900L_HOME") {
            let p = PathBuf::from(home);
            if !p.as_os_str().is_empty() {
                env_home = Some(p);
            }
        }

        let mut asset_root = None;
        let mut candidates = vec![cwd.clone(), cwd.join("kb900l-ctl")];
        for ancestor in exe_dir.ancestors().take(4) {
            candidates.push(ancestor.to_path_buf());
        }
        for candidate in candidates {
            if candidate.join("assets").join("keymap_kb900l.json").is_file() {
                asset_root = Some(candidate);
                break;
            }
        }

        let legacy_portable = exe_dir.join("TahaKey_Data");
        let portable_dir = exe_dir.join("TKey_Data");
        if env_home.is_none() && !portable_dir.exists() && legacy_portable.is_dir() {
            let _ = fs::rename(&legacy_portable, &portable_dir);
        }
        let (base, portable) = if let Some(h) = env_home {
            (h, false)
        } else {
            let can_write_portable = fs::create_dir_all(&portable_dir).is_ok();
            if can_write_portable {
                (portable_dir, true)
            } else {
                let fallback = asset_root.clone().unwrap_or_else(|| {
                    let appdata = std::env::var_os("APPDATA")
                        .map(PathBuf::from)
                        .unwrap_or_else(|| cwd.clone());
                    let new_dir = appdata.join("TKey");
                    let old_dir = appdata.join("TahaKey");
                    if !new_dir.exists() && old_dir.is_dir() {
                        let _ = fs::rename(&old_dir, &new_dir);
                    }
                    new_dir
                });
                (fallback, false)
            }
        };

        let assets = asset_root.unwrap_or_else(|| base.clone()).join("assets");
        let data = base.join("data");
        let backups = base.join("backups");
        let logs = data.join("logs");
        let exports = data.join("exports");
        let keymap_override = data.join("keymap_kb900l.json");
        let settings = data.join("settings.json");
        let profiles = data.join("profiles.json");
        Self {
            base,
            assets,
            data,
            backups,
            logs,
            exports,
            keymap_override,
            settings,
            profiles,
            portable,
        }
    }

    pub fn ensure(&self) -> Result<(), String> {
        for dir in [&self.data, &self.backups, &self.logs, &self.exports] {
            fs::create_dir_all(dir)
                .map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct UsbIds {
    pub vid: String,
    pub pid: String,
}

impl UsbIds {
    pub fn vid_u16(&self) -> Result<u16, String> {
        parse_hex_u16(&self.vid).ok_or_else(|| format!("bad VID {:?}", self.vid))
    }
    pub fn pid_u16(&self) -> Result<u16, String> {
        parse_hex_u16(&self.pid).ok_or_else(|| format!("bad PID {:?}", self.pid))
    }
}

fn parse_hex_u16(s: &str) -> Option<u16> {
    let s = s.trim();
    let s = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);
    u16::from_str_radix(s, 16).ok()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KeyDef {
    /// Sparse index into the 126-entry hardware table. Can be learned by calibration.
    pub idx: Option<u8>,
    pub label: String,
    pub code: String,
    pub hid: u8,
    pub row: u8,
    pub x: f32,
    pub w: f32,
    /// True when this index/position is derived rather than physically verified.
    #[serde(default)]
    pub calibrate: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Keymap {
    pub schema_version: u32,
    pub model: String,
    pub usb: UsbIds,
    pub matrix_size: usize,
    pub travel_centi_mm: u16,
    pub layout_units_wide: f32,
    pub rows: u8,
    pub fn_index: u8,
    #[serde(default)]
    pub source: String,
    pub keys: Vec<KeyDef>,
}

impl Keymap {
    pub fn validate(&self) -> Result<(), String> {
        if self.matrix_size != MATRIX_SIZE {
            return Err(format!(
                "keymap matrix_size is {}, expected {MATRIX_SIZE}",
                self.matrix_size
            ));
        }
        if self.keys.len() != KEY_COUNT {
            return Err(format!(
                "keymap has {} keys, expected {KEY_COUNT}",
                self.keys.len()
            ));
        }
        let mut seen_idx = HashSet::new();
        let mut seen_labels = HashSet::new();
        for key in &self.keys {
            if let Some(idx) = key.idx {
                if idx as usize >= MATRIX_SIZE {
                    return Err(format!("{} has out-of-range matrix index {idx}", key.label));
                }
                if !seen_idx.insert(idx) {
                    return Err(format!("duplicate matrix index {idx} in keymap"));
                }
            }
            if !seen_labels.insert(key.label.to_ascii_lowercase()) {
                return Err(format!("duplicate key label {:?} in keymap", key.label));
            }
            if key.x < 0.0 || key.w <= 0.0 || key.row >= self.rows {
                return Err(format!("bad geometry for key {:?}", key.label));
            }
            if key.x + key.w > self.layout_units_wide + 0.001 {
                return Err(format!("key {:?} overflows the layout width", key.label));
            }
        }
        if !self.keys.iter().any(|k| k.idx == Some(self.fn_index)) {
            return Err("fn_index is not present in the keymap".into());
        }
        Ok(())
    }

    pub fn key(&self, idx: u8) -> Option<&KeyDef> {
        self.keys.iter().find(|k| k.idx == Some(idx))
    }

    pub fn key_mut(&mut self, idx: u8) -> Option<&mut KeyDef> {
        self.keys.iter_mut().find(|k| k.idx == Some(idx))
    }

    pub fn label_for(&self, idx: Option<u8>) -> String {
        idx.and_then(|i| self.key(i))
            .map(|k| k.label.clone())
            .unwrap_or_else(|| idx.map(|i| format!("index {i}")).unwrap_or_else(|| "unmapped".into()))
    }

    pub fn indices(&self) -> Vec<u8> {
        let mut v: Vec<u8> = self.keys.iter().filter_map(|k| k.idx).collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    pub fn fn_index(&self) -> u8 {
        self.fn_index
    }

    pub fn hid_for(&self, idx: u8) -> u8 {
        self.key(idx).map(|k| k.hid).unwrap_or(0)
    }

    pub fn save_calibrated(&self, paths: &Paths) -> Result<(), String> {
        write_json_atomic(&paths.keymap_override, self)
    }
}

pub fn load_keymap(paths: &Paths) -> Result<Keymap, String> {
    let candidates = [&paths.keymap_override, &paths.assets.join("keymap_kb900l.json")];
    let mut last_err = None;
    for path in candidates {
        if !path.is_file() {
            continue;
        }
        match fs::read_to_string(path)
            .map_err(|e| format!("{}: {e}", path.display()))
            .and_then(|s| serde_json::from_str::<Keymap>(&s).map_err(|e| format!("{}: {e}", path.display())))
        {
            Ok(keymap) => {
                keymap.validate()?;
                return Ok(keymap);
            }
            Err(e) => last_err = Some(e),
        }
    }
    let embedded = include_str!("../../assets/keymap_kb900l.json");
    let keymap: Keymap = serde_json::from_str(embedded)
        .map_err(|e| format!("embedded keymap is invalid: {e}"))?;
    keymap.validate()?;
    if let Some(err) = last_err {
        tracing::warn!("packaged/calibrated keymap could not be used ({err}); using embedded default");
    }
    Ok(keymap)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum DynamicRgbMode {
    /// Native MCU effects / solid colours. Old configs that still contain the
    /// removed SignalRGB/community values migrate here automatically.
    #[default]
    #[serde(alias = "CommunityEffect", alias = "SignalRgbHub")]
    HardwareEffect,
    WasapiVisualizer,
    Ambilight,
    LayerAware,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum KeycapTheme {
    #[default]
    ObsidianStealth,
    CyberYellow,
    GmkRedSamurai,
    KarusCrimson,
    ElMoradBlue,
}

impl KeycapTheme {
    pub const ALL: [KeycapTheme; 5] = [
        Self::ObsidianStealth,
        Self::CyberYellow,
        Self::GmkRedSamurai,
        Self::KarusCrimson,
        Self::ElMoradBlue,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ObsidianStealth => "Obsidian Stealth",
            Self::CyberYellow => "Cyber Yellow",
            Self::GmkRedSamurai => "GMK Red Samurai",
            Self::KarusCrimson => "Karus Crimson",
            Self::ElMoradBlue => "El Morad Blue",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub auto_enabled: bool,
    pub default_profile: Option<String>,
    pub minimize_to_tray: bool,
    pub hide_on_minimize: bool,
    pub start_live: bool,
    pub dark_theme: bool,
    pub accent_hex: String,
    pub keycap_theme: KeycapTheme,
    pub show_ko_badges: bool,
    pub foreground_key_viz: bool,
    pub event_timer_enabled: bool,
    pub event_rgb_pulse: bool,
    pub zero_offsets: Vec<u16>,
    pub rgb_mode: DynamicRgbMode,
    pub viz_bottom_rgb: [u8; 3],
    pub viz_top_rgb: [u8; 3],
    pub viz_gain: f32,
    pub viz_idle_dim: u8,
    pub viz_pause_in_games: bool,
    pub viz_hw_sync: bool,
    pub layer_active_rgb: [u8; 3],
    pub layer_dim_pct: u8,
    pub saved_per_key_colors: Option<Vec<[u8; 3]>>,
    #[serde(default = "default_brightness_pct")]
    pub rgb_brightness_pct: u8,
    pub guide_mode: bool,
    pub cycle_shortcut_enabled: bool,
    pub cycle_shortcut_key: u8,
    pub hotplug_auto_reconnect: bool,
    pub auto_reapply_on_reconnect: bool,
    #[serde(default = "default_true")]
    pub auto_write_keyboard: bool,
    #[serde(default = "default_true")]
    pub usb_suspend_guard: bool,
    #[serde(default = "default_true")]
    pub auto_zero_drift: bool,
    #[serde(default = "default_true")]
    pub auto_game_boost: bool,
    pub osd_enabled: bool,
    pub osd_top_right: bool,
    pub api_enabled: bool,
    pub api_port: u16,
    /// Token required by the localhost REST/WebSocket API (empty = disabled).
    #[serde(default)]
    pub api_token: String,
    /// Reject every hardware mutation while active (tournament / read-only).
    #[serde(default)]
    pub tournament_mode: bool,
    /// Last Tachyon restore point, persisted across restarts.
    #[serde(default)]
    pub tachyon: TachyonState,
    pub idle_rgb_enabled: bool,
    pub idle_timeout_mins: u16,
    pub idle_off_mode: bool,
    pub ambilight_gain: f32,
    pub switch_press_counts: Vec<u64>,
    pub switch_bottom_peaks: Vec<u16>,
    pub conflict_patterns: Vec<String>,
    pub macros: Vec<MacroDef>,
    pub last_tab: usize,
}

fn default_true() -> bool {
    true
}

fn default_brightness_pct() -> u8 {
    100
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            auto_enabled: false,
            default_profile: None,
            minimize_to_tray: true,
            hide_on_minimize: false,
            start_live: false,
            dark_theme: true,
            accent_hex: "#FACC15".into(),
            keycap_theme: KeycapTheme::ObsidianStealth,
            show_ko_badges: true,
            foreground_key_viz: true,
            event_timer_enabled: true,
            event_rgb_pulse: true,
            zero_offsets: vec![0; MATRIX_SIZE],
            rgb_mode: DynamicRgbMode::HardwareEffect,
            viz_bottom_rgb: [56, 189, 248],
            viz_top_rgb: [250, 204, 21],
            viz_gain: 1.6,
            viz_idle_dim: 12,
            viz_pause_in_games: true,
            viz_hw_sync: false,
            layer_active_rgb: [168, 85, 247],
            layer_dim_pct: 12,
            saved_per_key_colors: None,
            rgb_brightness_pct: 100,
            guide_mode: true,
            cycle_shortcut_enabled: true,
            cycle_shortcut_key: 76, // Right Shift (Fn + RShift)
            hotplug_auto_reconnect: true,
            auto_reapply_on_reconnect: true,
            auto_write_keyboard: true,
            usb_suspend_guard: true,
            auto_zero_drift: true,
            auto_game_boost: true,
            osd_enabled: true,
            osd_top_right: false,
            api_enabled: false,
            api_port: 39001,
            api_token: String::new(),
            tournament_mode: false,
            tachyon: TachyonState::default(),
            idle_rgb_enabled: true,
            idle_timeout_mins: 5,
            idle_off_mode: false,
            ambilight_gain: 1.25,
            switch_press_counts: vec![0; MATRIX_SIZE],
            switch_bottom_peaks: vec![0; MATRIX_SIZE],
            conflict_patterns: default_conflict_patterns(),
            macros: Vec::new(),
            last_tab: 0,
        }
    }
}

pub fn default_conflict_patterns() -> Vec<String> {
    [
        "havit",
        "gamenote",
        "kb900",
        "magic eagle",
        "rongyuan",
        "ry5088",
        "x68",
        "halljoy",
        "hallforge",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

impl AppSettings {
    pub fn load(paths: &Paths) -> Self {
        let candidate = if paths.settings.is_file() {
            &paths.settings
        } else {
            &paths.data.join("config.json")
        };
        match fs::read_to_string(candidate) {
            Ok(s) => match serde_json::from_str::<AppSettings>(&s) {
                Ok(mut v) => {
                    if v.conflict_patterns.is_empty() {
                        v.conflict_patterns = default_conflict_patterns();
                    }
                    if v.zero_offsets.len() != MATRIX_SIZE {
                        v.zero_offsets.resize(MATRIX_SIZE, 0);
                    }
                    if v.switch_press_counts.len() != MATRIX_SIZE {
                        v.switch_press_counts.resize(MATRIX_SIZE, 0);
                    }
                    if v.switch_bottom_peaks.len() != MATRIX_SIZE {
                        v.switch_bottom_peaks.resize(MATRIX_SIZE, 0);
                    }
                    if v.accent_hex.trim().is_empty() {
                        v.accent_hex = "#FACC15".into();
                    }
                    v.last_tab = v.last_tab.min(5);
                    v
                }
                Err(e) => {
                    tracing::warn!("settings.json is invalid: {e}; using defaults");
                    Self::default()
                }
            },
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, paths: &Paths) -> Result<(), String> {
        write_json_atomic(&paths.settings, self)?;
        let _ = write_json_atomic(&paths.data.join("config.json"), self);
        Ok(())
    }
}

pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    if path.exists() {
        // Windows rename does not replace an existing file.
        fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })
}

pub fn sanitize_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.') {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    let out = out.trim().trim_matches('.').to_string();
    if out.is_empty() {
        "unnamed".into()
    } else {
        out.chars().take(80).collect()
    }
}

pub fn now_parts() -> (u16, u16, u16, u16, u16, u16) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::SystemInformation::GetLocalTime;
        let st = GetLocalTime();
        (st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond)
    }
    #[cfg(not(windows))]
    {
        (1970, 1, 1, 0, 0, 0)
    }
}

pub fn timestamp_compact() -> String {
    let (y, mo, d, h, mi, s) = now_parts();
    format!("{y:04}{mo:02}{d:02}_{h:02}{mi:02}{s:02}")
}

pub fn timestamp_display() -> String {
    let (y, mo, d, h, mi, s) = now_parts();
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_keymap_is_valid() {
        let keymap: Keymap =
            serde_json::from_str(include_str!("../../assets/keymap_kb900l.json")).unwrap();
        keymap.validate().unwrap();
        assert_eq!(keymap.keys.len(), 67);
        assert_eq!(keymap.indices().len(), 67);
        assert_eq!(keymap.fn_index(), 71);
        assert!(!keymap.indices().contains(&59));
        for idx in [14u8, 9, 15, 21, 17, 65, 71, 85, 86, 87, 88] {
            assert!(keymap.indices().contains(&idx), "missing verified idx {idx}");
        }
    }

    #[test]
    fn keymap_geometry_rows_are_contiguous() {
        let keymap: Keymap =
            serde_json::from_str(include_str!("../../assets/keymap_kb900l.json")).unwrap();
        for key in &keymap.keys {
            assert!(key.x + key.w <= keymap.layout_units_wide + 0.001);
        }
    }

    #[test]
    fn usb_ids_parse() {
        let ids = UsbIds {
            vid: "0x3151".into(),
            pid: "0x502D".into(),
        };
        assert_eq!(ids.vid_u16().unwrap(), 0x3151);
        assert_eq!(ids.pid_u16().unwrap(), 0x502d);
    }

    #[test]
    fn sanitize_keeps_files_safe() {
        assert_eq!(sanitize_component("a/b:c*?"), "a_b_c__");
        assert_eq!(sanitize_component("   "), "unnamed");
    }
}
