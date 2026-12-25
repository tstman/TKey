//! Full keyboard snapshots, backup files, and the initial-backup write gate.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::profile::{Lighting, MacroDef, Performance};
use crate::config::{
    sanitize_component, timestamp_compact, timestamp_display, AppSettings, Keymap, Paths,
    MATRIX_SIZE,
};
use crate::config::profile::ProfilesFile;

pub const BACKUP_SCHEMA: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct TablesSnapshot {
    pub actuation: Vec<u16>,
    pub release: Vec<u16>,
    pub rt_press: Vec<u16>,
    pub rt_lift: Vec<u16>,
    pub dead: Vec<u16>,
    pub mode: Vec<u8>,
}

impl TablesSnapshot {
    pub fn validate(&self) -> Result<(), String> {
        for (name, len) in [
            ("actuation", self.actuation.len()),
            ("release", self.release.len()),
            ("rt_press", self.rt_press.len()),
            ("rt_lift", self.rt_lift.len()),
            ("dead", self.dead.len()),
            ("mode", self.mode.len()),
        ] {
            if len != MATRIX_SIZE {
                return Err(format!("backup table {name} has {len} entries, expected {MATRIX_SIZE}"));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct KbSnapshot {
    pub schema_version: u32,
    pub app: String,
    pub time: String,
    pub model: String,
    pub firmware: String,
    pub device_id: u16,
    pub profile: u8,
    pub tables: TablesSnapshot,
    /// 126 rows of four action bytes, normal layer.
    pub keymap: Vec<[u8; 4]>,
    /// 126 rows of four action bytes, Fn layer.
    pub fn_layer: Vec<[u8; 4]>,
    pub macros: Vec<MacroDef>,
    pub light: Lighting,
    pub rate: Option<u32>,
    /// 126 RGB triplets.
    pub colors: Vec<[u8; 3]>,
}

impl KbSnapshot {
    pub fn new() -> Self {
        Self {
            schema_version: BACKUP_SCHEMA,
            app: "KB900L Control".into(),
            time: timestamp_display(),
            model: "Havit Gamenote KB900L".into(),
            firmware: String::new(),
            device_id: 0,
            profile: 0,
            tables: TablesSnapshot {
                actuation: vec![200; MATRIX_SIZE],
                release: vec![120; MATRIX_SIZE],
                rt_press: vec![50; MATRIX_SIZE],
                rt_lift: vec![50; MATRIX_SIZE],
                dead: vec![30; MATRIX_SIZE],
                mode: vec![0; MATRIX_SIZE],
            },
            keymap: vec![[0, 0, 0, 0]; MATRIX_SIZE],
            fn_layer: vec![[0, 0, 0, 0]; MATRIX_SIZE],
            macros: (0..8).map(|_| MacroDef::default()).collect(),
            light: Lighting::default(),
            rate: None,
            colors: vec![[0, 0, 0]; MATRIX_SIZE],
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version == 0 || self.schema_version > BACKUP_SCHEMA {
            return Err(format!("unsupported backup schema {}", self.schema_version));
        }
        self.tables.validate()?;
        if self.keymap.len() != MATRIX_SIZE || self.fn_layer.len() != MATRIX_SIZE {
            return Err("backup keymap/Fn layer is the wrong length".into());
        }
        if self.colors.len() != MATRIX_SIZE {
            return Err("backup colour table is the wrong length".into());
        }
        if self.macros.len() > 8 {
            return Err("backup has more than 8 macros".into());
        }
        if self.profile > 3 {
            return Err("backup profile number is invalid".into());
        }
        Ok(())
    }

    pub fn performance(&self) -> Performance {
        Performance {
            actuation: self.tables.actuation.clone(),
            release: self.tables.release.clone(),
            rt_press: self.tables.rt_press.clone(),
            rt_lift: self.tables.rt_lift.clone(),
            dead: self.tables.dead.clone(),
            mode: self.tables.mode.clone(),
        }
    }

    pub fn summary(&self) -> String {
        format!(
            "profile {} · {} Hz · {} macros · effect {}",
            self.profile + 1,
            self.rate
                .map(|r| r.to_string())
                .unwrap_or_else(|| "unknown".into()),
            self.macros.iter().filter(|m| !m.events.is_empty()).count(),
            self.light.effect
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupDiffSummary {
    pub snapshot_summary: String,
    pub perf_changed_keys: usize,
    pub color_changed_keys: usize,
    pub remap_changed_keys: usize,
    pub light_changed: bool,
    pub rate_change: Option<(Option<u32>, Option<u32>)>,
}

impl KbSnapshot {
    #[allow(clippy::too_many_arguments)]
    pub fn diff_against(
        &self,
        perf: &Performance,
        light: &Lighting,
        colors: &[[u8; 3]],
        keymap_actions: &[[u8; 4]],
        fn_actions: &[[u8; 4]],
        rate: Option<u32>,
        valid_indices: &[u8],
    ) -> BackupDiffSummary {
        let mut perf_changed_keys = 0usize;
        let mut color_changed_keys = 0usize;
        let mut remap_changed_keys = 0usize;

        for &idx in valid_indices {
            let i = idx as usize;
            if i >= MATRIX_SIZE {
                continue;
            }
            if self.tables.actuation.get(i) != perf.actuation.get(i)
                || self.tables.release.get(i) != perf.release.get(i)
                || self.tables.rt_press.get(i) != perf.rt_press.get(i)
                || self.tables.rt_lift.get(i) != perf.rt_lift.get(i)
                || self.tables.dead.get(i) != perf.dead.get(i)
                || self.tables.mode.get(i) != perf.mode.get(i)
            {
                perf_changed_keys += 1;
            }
            if self.colors.get(i) != colors.get(i) {
                color_changed_keys += 1;
            }
            if self.keymap.get(i) != keymap_actions.get(i)
                || self.fn_layer.get(i) != fn_actions.get(i)
            {
                remap_changed_keys += 1;
            }
        }

        BackupDiffSummary {
            snapshot_summary: self.summary(),
            perf_changed_keys,
            color_changed_keys,
            remap_changed_keys,
            light_changed: &self.light != light,
            rate_change: if self.rate != rate {
                Some((rate, self.rate))
            } else {
                None
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct BackupEntry {
    pub path: PathBuf,
    pub name: String,
    pub label: String,
    pub bytes: u64,
    pub initial: bool,
}

pub fn initial_backup_exists(paths: &Paths) -> bool {
    fs::read_dir(&paths.backups)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            name.starts_with("initial_backup_") && name.ends_with(".json")
        })
}

pub fn latest_initial_backup(paths: &Paths) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(&paths.backups)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with("initial_backup_") && name.ends_with(".json") {
                Some(entry.path())
            } else {
                None
            }
        })
        .collect();
    found.sort();
    found.pop()
}

/// Save the one-time untouched backup. Returns the path, or the existing one.
pub fn save_initial(paths: &Paths, snapshot: &KbSnapshot) -> Result<PathBuf, String> {
    snapshot.validate()?;
    paths.ensure()?;
    if let Some(existing) = latest_initial_backup(paths) {
        return Ok(existing);
    }
    save_with_prefix(paths, "initial_backup", snapshot)
}

pub fn save_with_prefix(
    paths: &Paths,
    prefix: &str,
    snapshot: &KbSnapshot,
) -> Result<PathBuf, String> {
    snapshot.validate()?;
    paths.ensure()?;
    let base = format!(
        "{}_{}",
        sanitize_component(prefix),
        timestamp_compact()
    );
    let mut path = paths.backups.join(format!("{base}.json"));
    let mut n = 2;
    while path.exists() {
        path = paths.backups.join(format!("{base}_{n}.json"));
        n += 1;
    }
    let bytes = serde_json::to_vec_pretty(snapshot).map_err(|e| e.to_string())?;
    fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    if !prefix.starts_with("initial_backup") {
        prune_old_backups(paths, 30);
    }
    Ok(path)
}

/// Keep the newest `keep` automatic/manual snapshots and never touch the
/// initial untouched backup. Best-effort: deletion failures never block a save.
fn prune_old_backups(paths: &Paths, keep: usize) {
    let Ok(entries) = fs::read_dir(&paths.backups) else {
        return;
    };
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            name.ends_with(".json")
                && (name.starts_with("backup_")
                    || name.starts_with("before_write_")
                    || name.starts_with("before_restore_")
                    || name.starts_with("before_import_"))
        })
        .collect();
    candidates.sort();
    if candidates.len() > keep {
        let remove_count = candidates.len() - keep;
        for path in candidates.into_iter().take(remove_count) {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn save_user_backup(paths: &Paths, snapshot: &KbSnapshot) -> Result<PathBuf, String> {
    save_with_prefix(paths, "backup", snapshot)
}

pub fn load_backup(path: &Path) -> Result<KbSnapshot, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let snapshot: KbSnapshot =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    snapshot.validate()?;
    Ok(snapshot)
}

pub fn list_backups(paths: &Paths) -> Vec<BackupEntry> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(&paths.backups) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.to_ascii_lowercase().ends_with(".json") {
            continue;
        }
        let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let stem = name.trim_end_matches(".json");
        let initial = stem.starts_with("initial_backup_");
        let label = pretty_backup_label(stem);
        out.push(BackupEntry {
            path,
            name,
            label,
            bytes,
            initial,
        });
    }
    // Filenames contain local date/time, so lexical descending is newest first.
    out.sort_by_key(|b| std::cmp::Reverse(b.name.to_ascii_lowercase()));
    out
}

pub fn pretty_backup_label(stem: &str) -> String {
    if let Some(rest) = stem.strip_prefix("initial_backup_") {
        return format!("Initial untouched backup · {}", pretty_stamp(rest));
    }
    if let Some(rest) = stem.strip_prefix("backup_") {
        return format!("Manual backup · {}", pretty_stamp(rest));
    }
    if let Some(rest) = stem.strip_prefix("before_restore_") {
        return format!("Before restore · {}", pretty_stamp(rest));
    }
    if let Some(rest) = stem.strip_prefix("before_import_") {
        return format!("Before import · {}", pretty_stamp(rest));
    }
    stem.to_string()
}

fn pretty_stamp(stamp: &str) -> String {
    // YYYYMMDD_HHMMSS -> YYYY-MM-DD HH:MM:SS
    let clean = stamp.trim_end_matches(|c: char| c == '_' || !c.is_ascii_digit());
    let (date, time) = clean.split_once('_').unwrap_or((clean, ""));
    let date = if date.len() == 8 {
        format!("{}-{}-{}", &date[0..4], &date[4..6], &date[6..8])
    } else {
        date.to_string()
    };
    let time = if time.len() >= 6 {
        format!("{}:{}:{}", &time[0..2], &time[2..4], &time[4..6])
    } else {
        time.to_string()
    };
    if time.is_empty() {
        date
    } else {
        format!("{date} {time}")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppExport {
    pub app: String,
    pub version: u32,
    pub time: String,
    pub keyboard: KbSnapshot,
    pub settings: AppSettings,
    pub profiles: ProfilesFile,
    pub keymap: Keymap,
}

pub fn export_all(
    paths: &Paths,
    snapshot: &KbSnapshot,
    settings: &AppSettings,
    profiles: &ProfilesFile,
    keymap: &Keymap,
) -> Result<PathBuf, String> {
    paths.ensure()?;
    let export = AppExport {
        app: "KB900L Control".into(),
        version: 1,
        time: timestamp_display(),
        keyboard: snapshot.clone(),
        settings: settings.clone(),
        profiles: profiles.clone(),
        keymap: keymap.clone(),
    };
    let path = paths.exports.join(format!(
        "kb900l_export_{}.json",
        timestamp_compact()
    ));
    let bytes = serde_json::to_vec_pretty(&export).map_err(|e| e.to_string())?;
    fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

pub fn list_exports(paths: &Paths) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(&paths.exports)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().map(|e| e == "json").unwrap_or(false))
        .collect();
    out.sort();
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshot_roundtrip() {
        let snap = KbSnapshot::new();
        snap.validate().unwrap();
        let text = serde_json::to_string(&snap).unwrap();
        let back: KbSnapshot = serde_json::from_str(&text).unwrap();
        assert_eq!(snap, back);
    }

    #[test]
    fn pretty_labels() {
        assert_eq!(
            pretty_backup_label("initial_backup_20261212_101500"),
            "Initial untouched backup · 2026-12-12 10:15:00"
        );
    }

    #[test]
    fn diff_against_ignores_ghost_slots_and_counts_physical_changes() {
        let mut snap = KbSnapshot::new();
        let perf = Performance::default();
        let light = Lighting::default();
        let colors = vec![[0u8; 3]; MATRIX_SIZE];
        let keymap = vec![[0u8; 4]; MATRIX_SIZE];
        let fn_layer = vec![[0u8; 4]; MATRIX_SIZE];

        // Ghost slot difference only (slot 0 is ghost on KB900L)
        snap.tables.actuation[0] = 333;
        snap.colors[0] = [12, 34, 56];
        let valid = vec![1u8, 7, 13];
        let diff = snap.diff_against(&perf, &light, &colors, &keymap, &fn_layer, None, &valid);
        assert_eq!(diff.perf_changed_keys, 0);
        assert_eq!(diff.color_changed_keys, 0);
        assert_eq!(diff.remap_changed_keys, 0);

        // Modify two physical slots + rate
        snap.tables.actuation[1] = 20;
        snap.colors[7] = [250, 204, 21];
        snap.rate = Some(8000);
        let diff = snap.diff_against(&perf, &light, &colors, &keymap, &fn_layer, Some(1000), &valid);
        assert_eq!(diff.perf_changed_keys, 1);
        assert_eq!(diff.color_changed_keys, 1);
        assert_eq!(diff.rate_change, Some((Some(1000), Some(8000))));
    }
}
