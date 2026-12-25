//! TahaKey Pro-Performance engine: 7 pure-hardware / hookless latency, sensor, and USB modules.
//!
//! Anti-cheat guarantee: NEVER calls `OpenProcess`, `CreateRemoteThread`, `SetWindowsHookExW`,
//! or `SendInput`. Uses only standard Windows power/timer APIs and passive HID telemetry.

use std::collections::{HashSet, VecDeque};
use std::time::{Duration, Instant};

use crate::config::profile::{GameProfile, Performance};
use crate::config::{Keymap, MATRIX_SIZE};

/// Feature 1: Primary action key indices for Selective High-Scan Zone.
pub const CS2_HIGH_SCAN_KEYS: [u8; 12] = [14, 9, 15, 21, 41, 4, 5, 7, 13, 19, 25, 31];
pub const KO_HIGH_SCAN_KEYS: [u8; 15] = [7, 13, 19, 25, 31, 37, 43, 49, 55, 14, 9, 15, 21, 16, 26];

pub fn high_scan_indices_for_profile(profile: Option<&GameProfile>) -> HashSet<u8> {
    let mut set = HashSet::new();
    let Some(p) = profile else { return set };
    if !p.high_scan_enabled {
        return set;
    }
    if !p.high_scan_keys.is_empty() {
        set.extend(p.high_scan_keys.iter().copied());
        return set;
    }
    let name = p.name.to_ascii_lowercase();
    let exe = p.exe.to_ascii_lowercase();
    if name.contains("cs2") || exe.contains("cs2") {
        set.extend(CS2_HIGH_SCAN_KEYS);
    } else if name.contains("knight") || exe.contains("knightonline") {
        set.extend(KO_HIGH_SCAN_KEYS);
    } else {
        set.extend([14u8, 9, 15, 21, 41]);
    }
    set
}

/// Applies Selective High-Scan priority onto the keyboard performance tables at 4000/8000 Hz:
/// primary focus keys stay ultra-responsive while non-focus perimeter keys get a gentle noise margin.
pub fn apply_selective_scan_priority(
    perf: &mut Performance,
    keymap: &Keymap,
    focus: &HashSet<u8>,
) {
    if focus.is_empty() {
        return;
    }
    for idx in keymap.indices() {
        let i = idx as usize;
        if i >= MATRIX_SIZE {
            continue;
        }
        if !focus.contains(&idx) {
            if perf.dead[i] < 15 {
                perf.dead[i] = 15;
            }
            if !perf.rt_on(i) && perf.actuation[i] < 120 {
                perf.actuation[i] = 120;
            }
        }
    }
}

/// Features 2 & 4: Safe RAII guard for Windows USB Selective Suspend prevention (`SetThreadExecutionState`)
/// and Hookless Game-Boost (`0.5 ms` timer resolution + `BelowNormal` thread priority for TahaKey).
#[derive(Default)]
pub struct SystemPerfGuard {
    pub usb_awake_active: bool,
    pub timer_boost_active: bool,
    pub resolved_half_ms: bool,
}

impl SystemPerfGuard {
    pub fn sync(&mut self, want_usb_guard: bool, want_game_boost: bool) {
        if want_usb_guard != self.usb_awake_active {
            set_usb_execution_awake(want_usb_guard);
            self.usb_awake_active = want_usb_guard;
        }
        if want_game_boost != self.timer_boost_active {
            let half_ms = set_system_timer_boost(want_game_boost);
            set_self_thread_below_normal(want_game_boost);
            self.timer_boost_active = want_game_boost;
            self.resolved_half_ms = want_game_boost && half_ms;
        }
    }
}

impl Drop for SystemPerfGuard {
    fn drop(&mut self) {
        if self.usb_awake_active {
            set_usb_execution_awake(false);
        }
        if self.timer_boost_active {
            let _ = set_system_timer_boost(false);
            set_self_thread_below_normal(false);
        }
    }
}

#[cfg(windows)]
fn set_usb_execution_awake(enable: bool) {
    const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
    const ES_CONTINUOUS: u32 = 0x8000_0000;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetThreadExecutionState(es_flags: u32) -> u32;
    }
    let flags = if enable {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    unsafe {
        SetThreadExecutionState(flags);
    }
}

#[cfg(not(windows))]
fn set_usb_execution_awake(_enable: bool) {}

#[cfg(windows)]
fn set_self_thread_below_normal(enable: bool) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut std::ffi::c_void;
        fn SetThreadPriority(hthread: *mut std::ffi::c_void, priority: i32) -> i32;
    }
    let prio = if enable { -1 } else { 0 }; // THREAD_PRIORITY_BELOW_NORMAL (-1) / NORMAL (0)
    unsafe {
        SetThreadPriority(GetCurrentThread(), prio);
    }
}

#[cfg(not(windows))]
fn set_self_thread_below_normal(_enable: bool) {}

#[cfg(windows)]
fn set_system_timer_boost(enable: bool) -> bool {
    use std::ffi::c_void;
    unsafe extern "system" {
        fn LoadLibraryA(lp_lib_file_name: *const u8) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
        fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
    }
    let mut got_half_ms = false;
    unsafe {
        // winmm timeBeginPeriod(1) / timeEndPeriod(1)
        let winmm = LoadLibraryA(c"winmm.dll".as_ptr().cast());
        if !winmm.is_null() {
            let sym = if enable {
                c"timeBeginPeriod".as_ptr().cast()
            } else {
                c"timeEndPeriod".as_ptr().cast()
            };
            let p = GetProcAddress(winmm, sym);
            if !p.is_null() {
                let f: unsafe extern "system" fn(u32) -> u32 = std::mem::transmute(p);
                let _ = f(1);
            }
            FreeLibrary(winmm);
        }

        // ntdll NtSetTimerResolution(5000 = 0.5 ms in 100ns units, enable, &actual)
        let ntdll = LoadLibraryA(c"ntdll.dll".as_ptr().cast());
        if !ntdll.is_null() {
            let p = GetProcAddress(ntdll, c"NtSetTimerResolution".as_ptr().cast());
            if !p.is_null() {
                let f: unsafe extern "system" fn(u32, u8, *mut u32) -> i32 = std::mem::transmute(p);
                let mut actual = 0u32;
                let st = f(5000, u8::from(enable), &mut actual);
                if st == 0 && actual <= 5500 {
                    got_half_ms = true;
                }
            }
            FreeLibrary(ntdll);
        }
    }
    got_half_ms
}

#[cfg(not(windows))]
fn set_system_timer_boost(_enable: bool) -> bool {
    false
}

/// Feature 3: Automatic Temperature & Voltage Zero-Point Drift Compensator.
/// Updates rest zero offsets only after 10 seconds of complete keyboard idleness
/// and strictly within `<= 0.15 mm` (`15` centi-mm) safe threshold.
pub struct AutoZeroDriftTracker {
    idle_since: Instant,
    last_compensated_at: Option<Instant>,
    pub total_compensations: u32,
    pub last_max_delta_centi_mm: u16,
}

impl Default for AutoZeroDriftTracker {
    fn default() -> Self {
        Self {
            idle_since: Instant::now(),
            last_compensated_at: None,
            total_compensations: 0,
            last_max_delta_centi_mm: 0,
        }
    }
}

impl AutoZeroDriftTracker {
    pub const SAFE_MAX_DRIFT: u16 = 15; // 0.15 mm

    /// Evaluates raw live travel readings; returns `Some((adjusted_keys, max_delta))` when
    /// safe silent zero-point compensation was applied to `zero_offsets`.
    pub fn tick(
        &mut self,
        enabled: bool,
        raw_values: &[u16; MATRIX_SIZE],
        valid_indices: &[u8],
        os_pressed: &HashSet<u8>,
        zero_offsets: &mut [u16],
    ) -> Option<(usize, u16)> {
        if !enabled {
            self.idle_since = Instant::now();
            return None;
        }
        // If any active key has an OS key down OR raw reading > 25 (0.25 mm), keyboard is not idle
        if !os_pressed.is_empty()
            || valid_indices
                .iter()
                .any(|&idx| raw_values.get(idx as usize).copied().unwrap_or(0) > 25)
        {
            self.idle_since = Instant::now();
            return None;
        }
        if self.idle_since.elapsed() < Duration::from_secs(10) {
            return None;
        }
        if self
            .last_compensated_at
            .is_some_and(|t| t.elapsed() < Duration::from_secs(10))
        {
            return None;
        }
        self.apply_if_safe(raw_values, valid_indices, zero_offsets)
    }

    pub fn apply_if_safe(
        &mut self,
        raw_values: &[u16; MATRIX_SIZE],
        valid_indices: &[u8],
        zero_offsets: &mut [u16],
    ) -> Option<(usize, u16)> {
        // Double check no key is held/stuck past 0.15 mm safe bound
        for &idx in valid_indices {
            let i = idx as usize;
            if i >= MATRIX_SIZE || i >= zero_offsets.len() {
                continue;
            }
            let raw = raw_values[i];
            if raw > Self::SAFE_MAX_DRIFT + 10 {
                return None;
            }
        }

        let mut adjusted = 0usize;
        let mut max_delta = 0u16;
        for &idx in valid_indices {
            let i = idx as usize;
            if i >= MATRIX_SIZE || i >= zero_offsets.len() {
                continue;
            }
            let raw = raw_values[i];
            let prev = zero_offsets[i];
            let delta = raw.abs_diff(prev);
            if delta > 0 && delta <= Self::SAFE_MAX_DRIFT {
                zero_offsets[i] = raw.min(Self::SAFE_MAX_DRIFT);
                adjusted += 1;
                max_delta = max_delta.max(delta);
            }
        }
        self.last_compensated_at = Some(Instant::now());
        if adjusted > 0 {
            self.total_compensations = self.total_compensations.saturating_add(1);
            self.last_max_delta_centi_mm = max_delta;
            Some((adjusted, max_delta))
        } else {
            None
        }
    }
}

/// Feature 5: Adaptive Release Hysteresis / Rebound Guard (`0..=8 ms`).
/// Suppresses micro-chatter within `rebound_guard_ms` immediately after a deep bottom-out lift,
/// while passing deliberate repeated presses cleanly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReboundKeyState {
    pub reached_deep_bottom: bool,
    pub last_release_at_ms: Option<u64>,
}

pub fn evaluate_rebound_guard(
    state: &mut ReboundKeyState,
    rebound_guard_ms: u8,
    now_ms: u64,
    travel_centi_mm: u16,
    is_press_edge: bool,
    is_release_edge: bool,
) -> bool {
    let guard = rebound_guard_ms.min(8) as u64;
    if travel_centi_mm >= 300 {
        state.reached_deep_bottom = true;
    }
    if is_release_edge {
        state.last_release_at_ms = Some(now_ms);
    }
    if !is_press_edge || guard == 0 {
        return true;
    }
    let blocked = if state.reached_deep_bottom {
        state
            .last_release_at_ms
            .is_some_and(|rel| now_ms.saturating_sub(rel) <= guard)
    } else {
        false
    };
    state.reached_deep_bottom = false;
    !blocked
}

/// Feature 6: Asymmetric "Rapid Stop" braking preset (`Press: 0.25 mm`, `Release: 0.10 mm`).
/// 100% compliant with CS2 Valve and FACEIT rules (no null-bind / SOCD).
pub fn apply_asymmetric_rapid_stop(perf: &mut Performance, indices: &[u8]) {
    for &idx in indices {
        let i = idx as usize;
        if i >= MATRIX_SIZE {
            continue;
        }
        perf.set_rt(i, true);
        perf.rt_press[i] = 25; // 0.25 mm press sensitivity
        perf.rt_lift[i] = 10;  // 0.10 mm ultra-fast release cut
        if perf.actuation[i] < 20 {
            perf.actuation[i] = 20;
        }
        if perf.release[i] > 10 {
            perf.release[i] = 10;
        }
    }
}

/// Feature 7: Real USB 8000 Hz Polling & Jitter Verifier.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PollingStats {
    pub samples: usize,
    pub avg_hz: f32,
    pub min_ms: f32,
    pub max_ms: f32,
    pub jitter_ms: f32,
    pub drop_pct: f32,
    pub low_bandwidth_warning: bool,
}

#[derive(Default)]
pub struct PollingVerifier {
    last_event_at: Option<Instant>,
    intervals_us: VecDeque<u64>,
}

impl PollingVerifier {
    pub fn record_event(&mut self) {
        let now = Instant::now();
        if let Some(prev) = self.last_event_at {
            let dt = now.duration_since(prev).as_micros() as u64;
            // Filter gaps > 100 ms (human pause between keystrokes)
            if (50..=100_000).contains(&dt) {
                self.intervals_us.push_back(dt);
                while self.intervals_us.len() > 240 {
                    self.intervals_us.pop_front();
                }
            }
        }
        self.last_event_at = Some(now);
    }

    pub fn stats(&self, configured_hz: Option<u32>) -> PollingStats {
        let slice: Vec<u64> = self.intervals_us.iter().copied().collect();
        compute_polling_stats(&slice, configured_hz)
    }

    pub fn clear(&mut self) {
        self.last_event_at = None;
        self.intervals_us.clear();
    }
}

pub fn compute_polling_stats(intervals_us: &[u64], configured_hz: Option<u32>) -> PollingStats {
    if intervals_us.is_empty() {
        return PollingStats::default();
    }
    let n = intervals_us.len() as f64;
    let mean_us = intervals_us.iter().map(|&v| v as f64).sum::<f64>() / n;
    let min_us = *intervals_us.iter().min().unwrap_or(&0) as f64;
    let max_us = *intervals_us.iter().max().unwrap_or(&0) as f64;
    let var = intervals_us
        .iter()
        .map(|&v| {
            let d = (v as f64 - mean_us) / 1000.0;
            d * d
        })
        .sum::<f64>()
        / n;
    let jitter_ms = var.sqrt() as f32;
    let avg_hz = if mean_us > 0.0 {
        (1_000_000.0 / mean_us) as f32
    } else {
        0.0
    };

    let expected_us = configured_hz
        .filter(|&hz| hz > 0)
        .map(|hz| 1_000_000.0 / hz as f64)
        .unwrap_or(mean_us);
    let dropped = intervals_us
        .iter()
        .filter(|&&v| (v as f64) > expected_us * 1.5)
        .count();
    let drop_pct = ((dropped as f64 / n) * 100.0) as f32;

    let low_bandwidth_warning =
        configured_hz == Some(8000) && intervals_us.len() >= 20 && avg_hz < 2000.0;

    PollingStats {
        samples: intervals_us.len(),
        avg_hz,
        min_ms: (min_us / 1000.0) as f32,
        max_ms: (max_us / 1000.0) as f32,
        jitter_ms,
        drop_pct,
        low_bandwidth_warning,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asymmetric_rapid_stop_sets_press_25_and_release_10() {
        let mut perf = Performance::default();
        apply_asymmetric_rapid_stop(&mut perf, &[9, 21]);
        assert!(perf.rt_on(9) && perf.rt_on(21));
        assert_eq!(perf.rt_press[9], 25);
        assert_eq!(perf.rt_lift[9], 10);
        assert_eq!(perf.rt_press[21], 25);
        assert_eq!(perf.rt_lift[21], 10);
        // Must NOT set SOCD bits (remains FACEIT / Valve compliant)
        assert_eq!(perf.mode[9] & 0x7F, 0);
    }

    #[test]
    fn auto_zero_drift_compensates_small_thermal_drift_and_skips_held_keys() {
        let km: Keymap = serde_json::from_str(include_str!("../assets/keymap_kb900l.json")).unwrap();
        let indices = km.indices();
        let mut offsets = vec![0u16; MATRIX_SIZE];
        let mut raw = [0u16; MATRIX_SIZE];
        raw[9] = 6;  // +0.06 mm thermal drift on A
        raw[21] = 8; // +0.08 mm thermal drift on D

        let mut tracker = AutoZeroDriftTracker::default();
        let res = tracker.apply_if_safe(&raw, &indices, &mut offsets).unwrap();
        assert_eq!(res.0, 2);
        assert_eq!(res.1, 8);
        assert_eq!(offsets[9], 6);
        assert_eq!(offsets[21], 8);

        // Held key > 0.25 mm must NOT touch offsets
        raw[14] = 45;
        assert!(tracker.apply_if_safe(&raw, &indices, &mut offsets).is_none());
        assert_eq!(offsets[14], 0);
    }

    #[test]
    fn rebound_guard_filters_bottom_out_bounce_but_passes_real_tap() {
        let mut st = ReboundKeyState::default();
        // Press hits 3.40 mm bottom-out then lifts
        evaluate_rebound_guard(&mut st, 4, 100, 340, false, false);
        evaluate_rebound_guard(&mut st, 4, 105, 180, false, true);
        // Chatter bounce after 2 ms (<= 4 ms guard) -> blocked
        assert!(!evaluate_rebound_guard(&mut st, 4, 107, 195, true, false));
        // Deliberate next tap after 20 ms (> 4 ms guard) -> passed
        evaluate_rebound_guard(&mut st, 4, 120, 320, false, false);
        evaluate_rebound_guard(&mut st, 4, 125, 150, false, true);
        assert!(evaluate_rebound_guard(&mut st, 4, 145, 190, true, false));
    }

    #[test]
    fn polling_stats_computes_hz_jitter_and_low_bandwidth_warning() {
        // Near-8000 Hz samples (~125 us)
        let fast = [125u64; 32];
        let s_fast = compute_polling_stats(&fast, Some(8000));
        assert!((s_fast.avg_hz - 8000.0).abs() < 10.0);
        assert!(s_fast.jitter_ms < 0.01);
        assert!(!s_fast.low_bandwidth_warning);

        // Bottlenecked at ~1000 Hz (1000 us) while 8000 Hz is configured -> warning fires
        let slow = [1000u64; 30];
        let s_slow = compute_polling_stats(&slow, Some(8000));
        assert!((s_slow.avg_hz - 1000.0).abs() < 10.0);
        assert!(s_slow.low_bandwidth_warning);
    }
}
