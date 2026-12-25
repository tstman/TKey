//! Read-only health checks, drift measurement and conflict detection.
//!
//! No function in this module mutates the keyboard. Suggested values are
//! returned to the UI, which asks the user before applying them.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crate::config::profile::{
    rt_safe_min, safe_release, Performance,
};
use crate::config::{Keymap, DEFAULT_DRIFT_FALLBACK, MATRIX_SIZE};
use crate::hid::protocol::{self, ProtocolError, Transport};

#[derive(Clone, Debug)]
pub struct WobbleScan {
    pub drift: HashMap<u8, u16>,
    pub touched: Vec<u8>,
    pub samples: u32,
    pub seconds: f32,
}

/// Rest-drift ("wobble") scan. Keys that move at all during the scan are marked
/// touched and excluded from the result. The longest rest deflection is stored
/// as that key's drift estimate.
pub fn scan_wobble<T: Transport>(
    t: &mut T,
    indices: &[u8],
    seconds: u64,
) -> Result<WobbleScan, ProtocolError> {
    let valid: HashSet<u8> = indices.iter().copied().filter(|i| (*i as usize) < MATRIX_SIZE).collect();
    let start = Instant::now();
    let mut max_seen: HashMap<u8, u16> = HashMap::new();
    let mut touched: HashSet<u8> = HashSet::new();
    let mut samples = 0u32;
    let mut consecutive_errors = 0;
    // Allow the firmware to settle after the previous command.
    t.sleep_ms(250);
    while start.elapsed() < Duration::from_secs(seconds) {
        match protocol::read_live(t) {
            Ok(values) => {
                consecutive_errors = 0;
                samples += 1;
                for &idx in &valid {
                    let v = values[idx as usize];
                    if v >= 100 {
                        touched.insert(idx);
                    } else if !touched.contains(&idx) {
                        let e = max_seen.entry(idx).or_insert(0);
                        *e = (*e).max(v);
                    }
                }
            }
            Err(ProtocolError::BadData(_)) => {
                // Mixed frame; ignore this sample but keep scanning.
                consecutive_errors += 1;
            }
            Err(e) => return Err(e),
        }
        if consecutive_errors >= 8 {
            return Err(ProtocolError::BadData(
                "too many unusable live frames during the drift scan".into(),
            ));
        }
        t.sleep_ms(33);
    }
    let mut drift = HashMap::new();
    for (&idx, &value) in &max_seen {
        if !touched.contains(&idx) {
            drift.insert(idx, value.min(150));
        }
    }
    let mut touched: Vec<u8> = touched.into_iter().collect();
    touched.sort_unstable();
    Ok(WobbleScan {
        drift,
        touched,
        samples,
        seconds: start.elapsed().as_secs_f32(),
    })
}

#[derive(Clone, Debug)]
pub struct HealthIssue {
    pub idx: u8,
    pub label: String,
    pub messages: Vec<String>,
    pub suggested_actuation: Option<u16>,
    pub suggested_release: Option<u16>,
    pub suggested_rt: Option<u16>,
    pub critical: bool,
}

#[derive(Clone, Debug, Default)]
pub struct HealthReport {
    pub issues: Vec<HealthIssue>,
    pub checked: usize,
    pub measured: bool,
    pub rest_drift: HashMap<u8, u16>,
    pub touched: Vec<u8>,
}

impl HealthReport {
    #[cfg(test)]
    pub fn has_issues(&self) -> bool {
        !self.issues.is_empty()
    }

    pub fn risky_indices(&self) -> HashSet<u8> {
        self.issues.iter().map(|i| i.idx).collect()
    }
}

/// Audit every physical key against the safety rules. `drift` may be empty; in
/// that case the documented default estimate is used and `measured` is false.
pub fn analyze_health(
    keymap: &Keymap,
    perf: &Performance,
    drift: &HashMap<u8, u16>,
) -> HealthReport {
    let measured = !drift.is_empty();
    let mut issues = Vec::new();
    let mut checked = 0usize;
    for key in &keymap.keys {
        let Some(idx) = key.idx else { continue };
        let i = idx as usize;
        if i >= MATRIX_SIZE {
            continue;
        }
        checked += 1;
        let d = drift.get(&idx).copied().unwrap_or(DEFAULT_DRIFT_FALLBACK);
        let mut messages = Vec::new();
        let mut crit = false;

        let raw_a = perf.actuation[i];
        let a = raw_a.clamp(10, 340);
        let r = perf.release[i];
        let mut fix_a = a;
        let mut fix_r = r;
        let mut fix_rt: Option<u16> = None;

        if !(10..=340).contains(&raw_a) {
            messages.push(format!(
                "Actuation {:.2} mm is outside the safe 0.10–3.40 mm range.",
                raw_a as f32 / 100.0
            ));
            crit = true;
        }
        if d >= 100 {
            messages.push(format!(
                "Rest drift is {:.2} mm; the switch may be loose or the magnet misaligned.",
                d as f32 / 100.0
            ));
            crit = true;
        } else if (d >= 10 && a <= d + 20) || (d > 0 && a < d + 15) {
            messages.push(format!(
                "Press point {:.2} mm is too close to rest drift ({:.2} mm).",
                a as f32 / 100.0,
                d as f32 / 100.0
            ));
            fix_a = (d + 50).clamp(10, 340);
            crit = true;
        }

        if perf.rt_on(i) {
            let floor = rt_safe_min(d);
            let rtp = perf.rt_press[i];
            let rtl = perf.rt_lift[i];
            if rtp < floor || rtl < floor {
                messages.push(format!(
                    "Rapid Trigger sensitivity {:.2}/{:.2} mm is below the {:.2} mm drift floor.",
                    rtp as f32 / 100.0,
                    rtl as f32 / 100.0,
                    floor as f32 / 100.0
                ));
                fix_rt = Some(floor);
            }
            // RT still needs a release row strictly above press depth; allow Continuous RT (<=0.10mm) at shallow actuations.
            if r >= a || (a >= 50 && r.saturating_add(20) > a) {
                let safer = safe_release(a, r, None);
                if safer != r {
                    messages.push(format!(
                        "Release point {:.2} mm is at or too close to the press point {:.2} mm.",
                        r as f32 / 100.0,
                        a as f32 / 100.0
                    ));
                    fix_r = safer;
                }
            }
        } else {
            let safer = safe_release(a, r, Some(d));
            if safer != r {
                messages.push(format!(
                    "Release point {:.2} mm is unsafe for a {:.2} mm press point and {:.2} mm drift; \
                     use about {:.2} mm.",
                    r as f32 / 100.0,
                    a as f32 / 100.0,
                    d as f32 / 100.0,
                    safer as f32 / 100.0
                ));
                fix_r = safer;
                if r <= a / 2 {
                    crit = true;
                }
            }
        }
        if perf.dead[i] > 100 {
            messages.push(format!(
                "Deadzone {} is above the 100 (1.00 mm) limit.",
                perf.dead[i]
            ));
        }

        if !messages.is_empty() {
            issues.push(HealthIssue {
                idx,
                label: key.label.clone(),
                messages,
                suggested_actuation: (fix_a != raw_a).then_some(fix_a),
                suggested_release: (fix_r != r).then_some(fix_r),
                suggested_rt: fix_rt,
                critical: crit,
            });
        }
    }
    if !measured {
        // Make it explicit that this is a conservative estimate, not a scan.
        for issue in &mut issues {
            if issue.messages.len() < 4 {
                issue.messages.push(
                    "Drift has not been measured yet; this check uses the 0.05 mm baseline estimate."
                        .into(),
                );
            }
        }
    }
    HealthReport {
        issues,
        checked,
        measured,
        rest_drift: drift.clone(),
        touched: Vec::new(),
    }
}

/// Apply every suggestion from `analyze_health` to a copy. This does not send
/// anything; the caller decides when and whether to write it.
pub fn apply_safe_fix(
    perf: &Performance,
    drift: &HashMap<u8, u16>,
    indices: &[u8],
) -> Performance {
    let mut out = perf.clone();
    for &idx in indices {
        let i = idx as usize;
        if i >= MATRIX_SIZE {
            continue;
        }
        let d = drift.get(&idx).copied().unwrap_or(DEFAULT_DRIFT_FALLBACK);
        let mut a = out.actuation[i].clamp(10, 340);
        if (d >= 10 && a <= d + 20) || (d > 0 && a < d + 15) {
            a = (d + 50).clamp(10, 340);
        }
        out.actuation[i] = a;
        if out.rt_on(i) {
            out.release[i] = safe_release(a, out.release[i], None);
            let floor = rt_safe_min(d);
            out.rt_press[i] = out.rt_press[i].max(floor).clamp(5, 250);
            out.rt_lift[i] = out.rt_lift[i].max(floor).clamp(5, 250);
        } else {
            out.release[i] = safe_release(a, out.release[i], Some(d));
        }
        out.dead[i] = out.dead[i].min(100);
    }
    out
}

#[derive(Clone, Debug)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
}

/// Heuristic conflict scan over running process names. It never terminates or
/// touches another process.
pub fn find_conflicts(patterns: &[String]) -> Vec<ProcessInfo> {
    let pats: Vec<String> = patterns
        .iter()
        .map(|p| p.trim().to_ascii_lowercase())
        .filter(|p| !p.is_empty())
        .collect();
    if pats.is_empty() {
        return Vec::new();
    }
    let own_pid = std::process::id();
    let own_name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
        .unwrap_or_default();

    #[cfg(windows)]
    {
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        };
        use windows::Win32::Foundation::CloseHandle;

        let mut out = Vec::new();
        unsafe {
            let snapshot = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                Ok(handle) => handle,
                Err(_) => return out,
            };
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut ok = Process32FirstW(snapshot, &mut entry).is_ok();
            while ok {
                let raw = &entry.szExeFile;
                let end = raw.iter().position(|c| *c == 0).unwrap_or(raw.len());
                let name = String::from_utf16_lossy(&raw[..end]);
                let lower = name.to_ascii_lowercase();
                if entry.th32ProcessID != own_pid
                    && lower != own_name
                    && pats.iter().any(|p| lower.contains(p))
                {
                    out.push(ProcessInfo {
                        pid: entry.th32ProcessID,
                        name,
                    });
                }
                ok = Process32NextW(snapshot, &mut entry).is_ok();
            }
            let _ = CloseHandle(snapshot);
        }
        return out;
    }
    #[allow(unreachable_code)]
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_keymap() -> Keymap {
        serde_json::from_str(include_str!("../../assets/keymap_kb900l.json")).unwrap()
    }

    #[test]
    fn default_health_has_no_issues_with_safe_values() {
        let keymap = test_keymap();
        let perf = Performance::default();
        let report = analyze_health(&keymap, &perf, &HashMap::new());
        assert_eq!(report.checked, 67);
        assert!(!report.has_issues());
    }

    #[test]
    fn unsafe_release_is_reported_and_fixed() {
        let keymap = test_keymap();
        let mut perf = Performance::default();
        let idx = 4usize; // A key
        perf.actuation[idx] = 200;
        perf.release[idx] = 195;
        let report = analyze_health(&keymap, &perf, &HashMap::new());
        assert!(report.issues.iter().any(|i| i.idx == 4));
        let fixed = apply_safe_fix(&perf, &HashMap::new(), &[4]);
        assert!(fixed.release[4] < fixed.actuation[4]);
        assert!(fixed.release[4] >= 5);
    }

    #[test]
    fn deep_drift_raises_actuation() {
        let mut perf = Performance::default();
        perf.actuation[4] = 40;
        let mut drift = HashMap::new();
        drift.insert(4u8, 30u16);
        let fixed = apply_safe_fix(&perf, &drift, &[4]);
        assert!(fixed.actuation[4] >= 80);
    }

    #[test]
    fn rt_floor_is_applied() {
        let mut perf = Performance::default();
        perf.set_rt(4, true);
        perf.rt_press[4] = 5;
        perf.rt_lift[4] = 5;
        let mut drift = HashMap::new();
        drift.insert(4u8, 60u16);
        let fixed = apply_safe_fix(&perf, &drift, &[4]);
        assert!(fixed.rt_press[4] >= rt_safe_min(60));
    }

    #[test]
    fn ko_rogue_archer_passes_health_check_and_flags_only_wobbly_key() {
        let keymap = test_keymap();
        let ko = crate::config::profile::builtin_profiles()
            .into_iter()
            .find(|p| p.exe.eq_ignore_ascii_case("KnightOnLine.exe"))
            .unwrap();
        // Clean baseline: 0.25mm actuation + 0.20mm RT produces zero warnings.
        let clean = analyze_health(&keymap, &ko.performance, &HashMap::new());
        assert!(!clean.has_issues(), "unexpected issues: {:?}", clean.issues);

        // Simulated wobble on key `3` (#19) only -> only key #19 is flagged.
        let mut drift = HashMap::new();
        drift.insert(19u8, 22u16);
        let wobbly = analyze_health(&keymap, &ko.performance, &drift);
        assert_eq!(wobbly.issues.len(), 1);
        assert_eq!(wobbly.issues[0].idx, 19);
        assert!(wobbly.issues[0].suggested_actuation.is_some());
        assert!(wobbly.issues[0].suggested_rt.is_some());
    }

}
