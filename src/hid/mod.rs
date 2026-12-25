//! HID actor: one dedicated thread owns `HidApi` and the device handle, so all
//! feature transfers are serialised. The UI talks to it through typed jobs and a
//! latest-value live channel.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::config::backup::KbSnapshot;
use crate::config::profile::{Lighting, MacroDef, Performance};
use crate::config::{Keymap, MATRIX_SIZE};
use crate::hid::device::{DeviceConfig, DeviceTransport};
use crate::hid::protocol::{ProtocolError, Transport, VersionInfo};

pub mod device;
pub mod peripherals;
pub mod protocol;
pub mod safety;

pub const RAW_LIMIT: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RawDir {
    Tx,
    Rx,
    Info,
}

impl RawDir {
    pub fn label(self) -> &'static str {
        match self {
            Self::Tx => "TX",
            Self::Rx => "RX",
            Self::Info => "INFO",
        }
    }
}

#[derive(Clone, Debug)]
pub struct RawEntry {
    pub at: Instant,
    pub dir: RawDir,
    pub bytes: Vec<u8>,
    pub note: String,
}

pub type RawLog = Arc<Mutex<VecDeque<RawEntry>>>;

pub fn new_raw_log() -> RawLog {
    Arc::new(Mutex::new(VecDeque::with_capacity(RAW_LIMIT)))
}

pub fn raw_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 3);
    for b in bytes.iter().take(REPORT_HEX_LIMIT) {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02X} ");
    }
    if bytes.len() > REPORT_HEX_LIMIT {
        out.push('…');
    }
    out.trim_end().to_string()
}

const REPORT_HEX_LIMIT: usize = 65;

pub fn push_raw(log: &RawLog, dir: RawDir, bytes: &[u8], note: &str) {
    let entry = RawEntry {
        at: Instant::now(),
        dir,
        bytes: bytes.to_vec(),
        note: note.to_string(),
    };
    match dir {
        RawDir::Info => tracing::info!(target: "hid.raw", "{note}"),
        RawDir::Tx => tracing::debug!(target: "hid.raw", "TX {} | {}", raw_hex(bytes), note),
        RawDir::Rx => tracing::debug!(target: "hid.raw", "RX {} | {}", raw_hex(bytes), note),
    }
    if let Ok(mut guard) = log.lock() {
        guard.push_back(entry);
        while guard.len() > RAW_LIMIT {
            guard.pop_front();
        }
    }
}

pub fn raw_snapshot(log: &RawLog) -> Vec<RawEntry> {
    log.lock()
        .map(|guard| guard.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn clear_raw(log: &RawLog) {
    if let Ok(mut guard) = log.lock() {
        guard.clear();
    }
}

#[derive(Clone, Debug)]
pub struct ConnectionStatus {
    pub connected: bool,
    pub interface: String,
    pub path: String,
    pub product: String,
    pub device_id: u16,
    pub firmware: String,
    pub dry_run: bool,
    pub last_error: Option<String>,
    pub backup_path: Option<String>,
    pub model: String,
    pub vid_pid: String,
}

impl Default for ConnectionStatus {
    fn default() -> Self {
        Self {
            connected: false,
            interface: String::new(),
            path: String::new(),
            product: String::new(),
            device_id: 0,
            firmware: String::new(),
            dry_run: false,
            last_error: None,
            backup_path: None,
            model: "Havit Gamenote KB900L".into(),
            vid_pid: "3151:502D".into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct LiveFrame {
    pub values: [u16; MATRIX_SIZE],
    pub at: Instant,
}

pub type JobFn = Box<dyn FnOnce(&mut DeviceTransport) -> Result<(), ProtocolError> + Send>;

pub struct Job {
    pub label: String,
    pub run: JobFn,
    pub on_err: Box<dyn FnOnce(String) + Send>,
}

enum Command {
    Job(Job),
    SetLive(bool),
    SetReadOnly(bool),
    Reconnect,
    Shutdown,
}

pub struct HidHandle {
    tx: Sender<Command>,
    live_rx: Receiver<LiveFrame>,
    pub raw: RawLog,
    pub status: Arc<Mutex<ConnectionStatus>>,
    next_id: AtomicU64,
}

impl HidHandle {
    pub fn spawn(config: DeviceConfig) -> Self {
        let (tx, rx) = mpsc::channel::<Command>();
        let (live_tx, live_rx) = mpsc::sync_channel::<LiveFrame>(4);
        let raw = new_raw_log();
        let status = Arc::new(Mutex::new(ConnectionStatus {
            dry_run: config.dry_run,
            model: config.model.clone(),
            vid_pid: format!("{:04X}:{:04X}", config.vid, config.pid),
            ..Default::default()
        }));
        let raw_thread = raw.clone();
        let status_thread = status.clone();
        std::thread::Builder::new()
            .name("kb900l-hid".into())
            .spawn(move || worker_loop(config, rx, live_tx, raw_thread, status_thread))
            .expect("could not start HID worker thread");
        Self {
            tx,
            live_rx,
            raw,
            status,
            next_id: AtomicU64::new(1),
        }
    }

    pub fn status(&self) -> ConnectionStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }

    pub fn drain_live(&self) -> Option<LiveFrame> {
        let mut latest = None;
        while let Ok(frame) = self.live_rx.try_recv() {
            latest = Some(frame);
        }
        latest
    }

    pub fn set_live(&self, on: bool) {
        let _ = self.tx.send(Command::SetLive(on));
    }

    pub fn reconnect(&self) {
        let _ = self.tx.send(Command::Reconnect);
    }

    /// Central hardware write guard for tournament / read-only mode.
    pub fn set_read_only(&self, on: bool) {
        let _ = self.tx.send(Command::SetReadOnly(on));
    }

    pub fn submit<T, F>(&self, label: impl Into<String>, f: F) -> Option<Receiver<Result<T, String>>>
    where
        T: Send + 'static,
        F: FnOnce(&mut DeviceTransport) -> Result<T, ProtocolError> + Send + 'static,
    {
        let (reply_tx, reply_rx) = mpsc::sync_channel::<Result<T, String>>(1);
        let err_tx = reply_tx.clone();
        let wrapped = move |t: &mut DeviceTransport| -> Result<(), ProtocolError> {
            let value = f(t)?;
            let _ = reply_tx.send(Ok(value));
            Ok(())
        };
        let job = Job {
            label: label.into(),
            run: Box::new(wrapped),
            on_err: Box::new(move |msg| {
                let _ = err_tx.send(Err(msg));
            }),
        };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let _ = id;
        if self.tx.send(Command::Job(job)).is_ok() {
            Some(reply_rx)
        } else {
            None
        }
    }

    pub fn probe(&self) -> Option<Receiver<Result<VersionInfo, String>>> {
        self.submit("Probe firmware", protocol::read_version)
    }

    pub fn read_snapshot(
        &self,
        valid_indices: Vec<u8>,
        model: String,
    ) -> Option<Receiver<Result<KbSnapshot, String>>> {
        self.submit("Read full snapshot", move |t| {
            let snap = protocol::read_snapshot(t, &valid_indices, &model)?;
            t.note_snapshot(&snap);
            Ok(snap)
        })
    }

    pub fn write_performance(
        &self,
        perf: Performance,
        valid_indices: Vec<u8>,
    ) -> Option<Receiver<Result<Performance, String>>> {
        self.write_performance_diff(perf, None, valid_indices)
    }

    /// Writes only the hardware performance tables whose 67 active-key values actually differ
    /// from `baseline`, eliminating multi-second Flash stalls and dropped keys on profile switches.
    pub fn write_performance_diff(
        &self,
        perf: Performance,
        baseline: Option<Performance>,
        valid_indices: Vec<u8>,
    ) -> Option<Receiver<Result<Performance, String>>> {
        self.write_performance_diff_with_progress(perf, baseline, valid_indices, None)
    }

    pub fn write_performance_diff_with_progress(
        &self,
        perf: Performance,
        baseline: Option<Performance>,
        valid_indices: Vec<u8>,
        progress: Option<Arc<AtomicU8>>,
    ) -> Option<Receiver<Result<Performance, String>>> {
        let plan = PerformanceWritePlan::compute(&perf, baseline.as_ref(), &valid_indices);
        if plan.is_empty() {
            return None;
        }
        let (w_act, w_rel, w_rtp, w_rtl, w_dead, w_mode) = (
            plan.actuation,
            plan.release,
            plan.rt_press,
            plan.rt_lift,
            plan.dead,
            plan.mode,
        );
        let total_tables = plan.table_count() as u8;
        if let Some(p) = &progress {
            p.store(6, Ordering::Relaxed);
        }
        self.submit("Write travel tables", move |t| {
            // Preserve the 59 ghost slots from the last hardware snapshot before
            // the 126-entry tables are sent. Firmware writes all entries, so a
            // payload built from defaults would otherwise clobber them.
            let mut perf = perf;
            t.merge_ghost_performance(&mut perf)?;
            let mut done = 0u8;
            let bump = |done: u8| {
                if let Some(p) = &progress {
                    let pct = 8 + ((done as u16 * 72) / total_tables.max(1) as u16) as u8;
                    p.store(pct.min(82), Ordering::Relaxed);
                }
            };
            if w_act {
                protocol::write_table_u16(t, protocol::OP_ACT, &to_array_u16(&perf.actuation)?)?;
                done += 1;
                bump(done);
            }
            if w_rel {
                protocol::write_table_u16(t, protocol::OP_REL, &to_array_u16(&perf.release)?)?;
                done += 1;
                bump(done);
            }
            if w_rtp {
                protocol::write_table_u16(t, protocol::OP_RT_PRESS, &to_array_u16(&perf.rt_press)?)?;
                done += 1;
                bump(done);
            }
            if w_rtl {
                protocol::write_table_u16(t, protocol::OP_RT_LIFT, &to_array_u16(&perf.rt_lift)?)?;
                done += 1;
                bump(done);
            }
            if w_dead {
                protocol::write_table_u16(t, protocol::OP_DEAD, &to_array_u16(&perf.dead)?)?;
                done += 1;
                bump(done);
            }
            if w_mode {
                protocol::write_table_u8(t, protocol::OP_MODE, &to_array_u8(&perf.mode)?)?;
                done += 1;
                bump(done);
            }
            let _ = done;
            if let Some(p) = &progress {
                p.store(85, Ordering::Relaxed);
            }
            if t.is_dry_run() {
                t.cache_performance(&perf);
                if let Some(p) = &progress {
                    p.store(100, Ordering::Relaxed);
                }
                return Ok(perf);
            }
            t.sleep_ms(380);
            if let Some(p) = &progress {
                p.store(94, Ordering::Relaxed);
            }
            let back = protocol::read_performance(t, &valid_indices)?;
            compare_performance(&perf, &back, &valid_indices)?;
            t.cache_performance(&back);
            if let Some(p) = &progress {
                p.store(100, Ordering::Relaxed);
            }
            Ok(back)
        })
    }

    pub fn read_live_once(&self) -> Option<Receiver<Result<[u16; MATRIX_SIZE], String>>> {
        self.submit("Read live travel", protocol::read_live)
    }

    pub fn write_light(
        &self,
        light: Lighting,
    ) -> Option<Receiver<Result<Lighting, String>>> {
        self.submit("Write lighting", move |t| {
            let norm = light.normalized();
            protocol::write_light(t, &norm)?;
            if t.is_dry_run() {
                return Ok(norm);
            }
            // Wait 350ms for firmware commit and return the normalized written config so a
            // lagging 1-packet-behind readback never reverts user RGB changes in UI.
            t.sleep_ms(350);
            let _ = protocol::read_light(t);
            Ok(norm)
        })
    }

    pub fn write_colors(
        &self,
        colors: Vec<[u8; 3]>,
        light: Lighting,
    ) -> Option<Receiver<Result<(), String>>> {
        self.write_colors_ex(colors, light, true, false)
    }

    /// Writes per-key RGB colors. Per `x68-control/server.py`, `SET_PIC` pages are written
    /// BEFORE `SET_LED(EFFECT_CUSTOM=13)` so the firmware latches and displays the new picture cleanly.
    pub fn write_colors_ex(
        &self,
        colors: Vec<[u8; 3]>,
        light: Lighting,
        send_custom_header: bool,
        _stream_fast: bool,
    ) -> Option<Receiver<Result<(), String>>> {
        self.submit("Write per-key colours", move |t| {
            if colors.len() < MATRIX_SIZE {
                return Err(ProtocolError::BadData(format!(
                    "colour table has {} entries, expected {MATRIX_SIZE}",
                    colors.len()
                )));
            }
            let mut colors = colors;
            t.merge_ghost_colors(&mut colors[..MATRIX_SIZE])?;
            protocol::write_colors_with_timing(t, &colors, 26, 280)?;
            if send_custom_header {
                protocol::write_custom_light(t, &light)?;
            }
            t.cache_colors(&colors);
            Ok(())
        })
    }

    pub fn write_key_actions(
        &self,
        profile: u8,
        actions: Vec<(u8, [u8; 4])>,
        fn_layer: bool,
    ) -> Option<Receiver<Result<(), String>>> {
        self.submit("Write key remap", move |t| {
            let fn_idx = t.config.fn_index;
            for (idx, four) in actions {
                if idx == fn_idx {
                    continue;
                }
                if fn_layer {
                    protocol::write_fn_action(t, idx, four)?;
                } else {
                    protocol::write_key_action(t, profile, idx, four)?;
                }
                t.sleep_ms(25);
            }
            Ok(())
        })
    }

    pub fn write_socd_pair(
        &self,
        mode: [u8; MATRIX_SIZE],
        updates: Vec<(u8, u8)>,
    ) -> Option<Receiver<Result<(), String>>> {
        self.submit("Write SOCD", move |t| {
            let mut mode = mode;
            t.merge_ghost_mode(&mut mode)?;
            protocol::write_table_u8(t, protocol::OP_MODE, &mode)?;
            for (idx, partner) in updates {
                protocol::write_snap_partner(t, idx, partner)?;
            }
            Ok(())
        })
    }

    pub fn read_snap_partner(&self) -> Option<Receiver<Result<[u8; MATRIX_SIZE], String>>> {
        self.submit("Read SOCD partners", protocol::read_snap_partner)
    }

    pub fn write_macro(
        &self,
        slot: u8,
        def: MacroDef,
    ) -> Option<Receiver<Result<MacroDef, String>>> {
        self.submit("Write macro", move |t| {
            protocol::write_macro(t, slot, &def)?;
            if t.is_dry_run() {
                return Ok(def);
            }
            t.sleep_ms(400);
            let back = protocol::read_macro(t, slot)?;
            if back.events.len() != def.events.len() {
                return Err(ProtocolError::BadData(
                    "macro read-back has a different number of steps".into(),
                ));
            }
            Ok(back)
        })
    }

    pub fn read_macro(&self, slot: u8) -> Option<Receiver<Result<MacroDef, String>>> {
        self.submit("Read macro", move |t| protocol::read_macro(t, slot))
    }

    pub fn write_rate(&self, rate: u32) -> Option<Receiver<Result<u32, String>>> {
        self.submit("Set polling rate", move |t| {
            protocol::write_rate(t, rate)?;
            Ok(rate)
        })
    }

    pub fn set_profile(&self, profile: u8) -> Option<Receiver<Result<u8, String>>> {
        self.submit("Select hardware profile", move |t| {
            protocol::set_profile(t, profile)?;
            Ok(profile)
        })
    }

    pub fn scan_wobble(
        &self,
        valid_indices: Vec<u8>,
        seconds: u64,
    ) -> Option<Receiver<Result<safety::WobbleScan, String>>> {
        self.submit("Measure rest drift", move |t| {
            safety::scan_wobble(t, &valid_indices, seconds)
        })
    }

    pub fn restore_snapshot(
        &self,
        snapshot: KbSnapshot,
        valid_indices: Vec<u8>,
    ) -> Option<Receiver<Result<(), String>>> {
        self.submit("Restore backup", move |t| {
            if !t.is_dry_run() {
                t.sleep_ms(200);
            }
            protocol::set_profile(t, snapshot.profile)?;
            t.sleep_ms(150);
            protocol::write_table_u16(t, protocol::OP_ACT, &to_array_u16(&snapshot.tables.actuation)?)?;
            protocol::write_table_u16(t, protocol::OP_REL, &to_array_u16(&snapshot.tables.release)?)?;
            protocol::write_table_u16(t, protocol::OP_RT_PRESS, &to_array_u16(&snapshot.tables.rt_press)?)?;
            protocol::write_table_u16(t, protocol::OP_RT_LIFT, &to_array_u16(&snapshot.tables.rt_lift)?)?;
            protocol::write_table_u16(t, protocol::OP_DEAD, &to_array_u16(&snapshot.tables.dead)?)?;
            protocol::write_table_u8(t, protocol::OP_MODE, &to_array_u8(&snapshot.tables.mode)?)?;
            let fn_idx = t.config.fn_index;
            for &i in &valid_indices {
                if i == fn_idx || (i as usize) >= protocol::MATRIX {
                    continue;
                }
                protocol::write_key_action(t, snapshot.profile, i, snapshot.keymap[i as usize])?;
                t.sleep_ms(15);
            }
            for &i in &valid_indices {
                if i == fn_idx || (i as usize) >= protocol::MATRIX {
                    continue;
                }
                protocol::write_fn_action(t, i, snapshot.fn_layer[i as usize])?;
                t.sleep_ms(15);
            }
            for (slot, def) in snapshot.macros.iter().enumerate().take(protocol::MACRO_SLOTS) {
                protocol::write_macro(t, slot as u8, def)?;
                t.sleep_ms(40);
            }
            protocol::write_colors(t, &snapshot.colors)?;
            protocol::write_custom_light(t, &snapshot.light)?;
            protocol::write_light(t, &snapshot.light)?;
            if let Some(rate) = snapshot.rate {
                let _ = protocol::write_rate(t, rate);
            }
            if !t.is_dry_run() {
                t.sleep_ms(500);
                let back = protocol::read_performance(t, &valid_indices)?;
                compare_performance(&snapshot.performance(), &back, &valid_indices)?;
            }
            Ok(())
        })
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(Command::Shutdown);
    }
}

impl Drop for HidHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(Command::Shutdown);
    }
}

/// Pure description of which hardware performance tables a write would touch.
/// Only the 67 physical-key slots are compared; the 59 ghost slots can never
/// trigger (or be part of) a table write. Used both by the real write path and by
/// the read-only "write plan" diagnostics card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PerformanceWritePlan {
    pub actuation: bool,
    pub release: bool,
    pub rt_press: bool,
    pub rt_lift: bool,
    pub dead: bool,
    pub mode: bool,
    /// Physical keys whose value differs in at least one table.
    pub changed_keys: Vec<u8>,
}

impl PerformanceWritePlan {
    pub fn compute(perf: &Performance, baseline: Option<&Performance>, valid: &[u8]) -> Self {
        let Some(base) = baseline else {
            return Self {
                actuation: true,
                release: true,
                rt_press: true,
                rt_lift: true,
                dead: true,
                mode: true,
                changed_keys: valid.to_vec(),
            };
        };
        let mut plan = Self::default();
        for &idx in valid {
            let i = idx as usize;
            let mut changed = false;
            if perf.actuation.get(i) != base.actuation.get(i) {
                plan.actuation = true;
                changed = true;
            }
            if perf.release.get(i) != base.release.get(i) {
                plan.release = true;
                changed = true;
            }
            if perf.rt_press.get(i) != base.rt_press.get(i) {
                plan.rt_press = true;
                changed = true;
            }
            if perf.rt_lift.get(i) != base.rt_lift.get(i) {
                plan.rt_lift = true;
                changed = true;
            }
            if perf.dead.get(i) != base.dead.get(i) {
                plan.dead = true;
                changed = true;
            }
            if perf.mode.get(i) != base.mode.get(i) {
                plan.mode = true;
                changed = true;
            }
            if changed {
                plan.changed_keys.push(idx);
            }
        }
        plan
    }

    pub fn table_count(&self) -> usize {
        [
            self.actuation,
            self.release,
            self.rt_press,
            self.rt_lift,
            self.dead,
            self.mode,
        ]
        .iter()
        .filter(|b| **b)
        .count()
    }

    pub fn is_empty(&self) -> bool {
        self.table_count() == 0
    }

    pub fn table_names(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.actuation {
            out.push("Actuation");
        }
        if self.release {
            out.push("Release");
        }
        if self.rt_press {
            out.push("RT Press");
        }
        if self.rt_lift {
            out.push("RT Release");
        }
        if self.dead {
            out.push("Deadzone");
        }
        if self.mode {
            out.push("Mod/SOCD");
        }
        out
    }
}

#[cfg(test)]
mod plan_tests {
    use super::*;

    #[test]
    fn write_plan_ignores_ghost_slots_and_names_changed_tables() {
        let valid: Vec<u8> = (0u8..67).collect();
        let base = Performance::default();
        let mut perf = base.clone();

        // Ghost-only differences must never create a write.
        perf.actuation[100] = 999;
        perf.mode[120] = 3;
        let plan = PerformanceWritePlan::compute(&perf, Some(&base), &valid);
        assert!(plan.is_empty());
        assert!(plan.changed_keys.is_empty());

        // A real key change selects exactly that table.
        perf.actuation[5] = base.actuation[5].wrapping_add(10);
        perf.rt_press[5] = base.rt_press[5].wrapping_add(5);
        let plan = PerformanceWritePlan::compute(&perf, Some(&base), &valid);
        assert_eq!(plan.table_names(), vec!["Actuation", "RT Press"]);
        assert_eq!(plan.changed_keys, vec![5]);

        // No baseline = full write of every table.
        let full = PerformanceWritePlan::compute(&perf, None, &valid);
        assert_eq!(full.table_count(), 6);
    }
}

fn to_array_u16(src: &[u16]) -> Result<[u16; MATRIX_SIZE], ProtocolError> {
    if src.len() != MATRIX_SIZE {
        return Err(ProtocolError::BadData(format!(
            "table has {} entries, expected {MATRIX_SIZE}",
            src.len()
        )));
    }
    let mut out = [0u16; MATRIX_SIZE];
    out.copy_from_slice(src);
    Ok(out)
}

fn to_array_u8(src: &[u8]) -> Result<[u8; MATRIX_SIZE], ProtocolError> {
    if src.len() != MATRIX_SIZE {
        return Err(ProtocolError::BadData(format!(
            "table has {} entries, expected {MATRIX_SIZE}",
            src.len()
        )));
    }
    let mut out = [0u8; MATRIX_SIZE];
    out.copy_from_slice(src);
    Ok(out)
}

fn compare_performance(
    wanted: &Performance,
    got: &Performance,
    valid: &[u8],
) -> Result<(), ProtocolError> {
    for &idx in valid {
        let i = idx as usize;
        if i >= MATRIX_SIZE {
            continue;
        }
        let pairs = [
            ("actuation", wanted.actuation[i], got.actuation[i]),
            ("release", wanted.release[i], got.release[i]),
            ("RT press", wanted.rt_press[i], got.rt_press[i]),
            ("RT lift", wanted.rt_lift[i], got.rt_lift[i]),
            ("deadzone", wanted.dead[i], got.dead[i]),
        ];
        for (name, w, g) in pairs {
            if w != g {
                return Err(ProtocolError::BadData(format!(
                    "read-back mismatch on key {idx}: {name} was {w}, keyboard reports {g}; \
                     nothing further was written"
                )));
            }
        }
        if wanted.mode[i] != got.mode[i] {
            return Err(ProtocolError::BadData(format!(
                "read-back mismatch on key {idx}: mode was {}, keyboard reports {}",
                wanted.mode[i], got.mode[i]
            )));
        }
    }
    Ok(())
}

fn publish(status: &Arc<Mutex<ConnectionStatus>>, transport: Option<&DeviceTransport>) {
    let mut guard = match status.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    match transport {
        Some(t) => *guard = t.status_snapshot(),
        None => {
            guard.connected = false;
        }
    }
}

fn describe_no_device(status: &ConnectionStatus) -> String {
    status
        .last_error
        .clone()
        .unwrap_or_else(|| "the keyboard is not connected".into())
}

fn worker_loop(
    config: DeviceConfig,
    rx: Receiver<Command>,
    live_tx: SyncSender<LiveFrame>,
    raw: RawLog,
    status: Arc<Mutex<ConnectionStatus>>,
) {
    let mut transport: Option<DeviceTransport> = None;
    let mut live = false;
    let mut read_only = false;
    let mut next_connect = Instant::now();
    let mut next_live = Instant::now();

    loop {
        let timeout = if live && transport.is_some() {
            next_live
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(10))
        } else {
            Duration::from_millis(20)
        };
        match rx.recv_timeout(timeout) {
            Ok(Command::Shutdown) => break,
            Ok(Command::SetLive(on)) => {
                live = on;
                next_live = Instant::now();
            }
            Ok(Command::SetReadOnly(on)) => {
                read_only = on;
                if let Some(t) = transport.as_mut() {
                    t.set_read_only(on);
                }
            }
            Ok(Command::Reconnect) => {
                if let Some(t) = transport.as_mut() {
                    t.status.connected = false;
                    t.status.last_error = Some("reconnecting on request".into());
                }
                transport = None;
                next_connect = Instant::now();
            }
            Ok(Command::Job(job)) => {
                if transport.is_none() {
                    transport = try_connect(&config, &raw, &status);
                    if let Some(t) = transport.as_mut() {
                        t.set_read_only(read_only);
                    }
                }
                match transport.as_mut() {
                    Some(t) => {
                        tracing::debug!(target: "kb900l", "job: {}", job.label);
                        let result = (job.run)(t);
                        publish(&status, Some(t));
                        if let Err(e) = result {
                            tracing::warn!(target: "kb900l", "{} failed: {e}", job.label);
                            if e.is_disconnected() {
                                transport = None;
                                publish(&status, None);
                            }
                            (job.on_err)(e.to_string());
                        }
                    }
                    None => {
                        let msg = describe_no_device(
                            &status.lock().map(|s| s.clone()).unwrap_or_default(),
                        );
                        (job.on_err)(msg);
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        if transport.is_none() && Instant::now() >= next_connect {
            next_connect = Instant::now() + Duration::from_secs(2);
            transport = try_connect(&config, &raw, &status);
            if let Some(t) = transport.as_mut() {
                t.set_read_only(read_only);
                live = false;
            }
        }

        if live && transport.is_some() && Instant::now() >= next_live {
            let started = Instant::now();
            if let Some(t) = transport.as_mut() {
                match protocol::read_live(t) {
                    Ok(values) => {
                        let _ = live_tx.try_send(LiveFrame {
                            values,
                            at: Instant::now(),
                        });
                    }
                    Err(ProtocolError::BadData(_)) => {}
                    Err(e) => {
                        if e.is_disconnected() {
                            tracing::warn!(target: "kb900l", "live read disconnected: {e}");
                            transport = None;
                            live = false;
                            publish(&status, None);
                        }
                    }
                }
            }
            let elapsed = started.elapsed();
            next_live = Instant::now() + Duration::from_millis(33).saturating_sub(elapsed);
        }
    }
    tracing::info!(target: "kb900l", "HID worker stopped");
}

fn try_connect(
    config: &DeviceConfig,
    raw: &RawLog,
    status: &Arc<Mutex<ConnectionStatus>>,
) -> Option<DeviceTransport> {
    match DeviceTransport::open(config.clone(), raw.clone()) {
        Ok(t) => {
            tracing::info!(
                target: "kb900l",
                "connected via {} · {} · firmware {}",
                t.status.interface,
                t.status.product,
                t.status.firmware
            );
            publish(status, Some(&t));
            Some(t)
        }
        Err(e) => {
            tracing::debug!(target: "kb900l", "connect failed: {e}");
            if let Ok(mut g) = status.lock() {
                let dry = g.dry_run;
                let model = g.model.clone();
                let vid_pid = g.vid_pid.clone();
                *g = ConnectionStatus {
                    connected: false,
                    dry_run: dry,
                    model,
                    vid_pid,
                    last_error: Some(e),
                    ..Default::default()
                };
            }
            None
        }
    }
}

/// A convenience used by the CLI and tests: open the keyboard synchronously.
pub fn open_sync(
    keymap: &Keymap,
    paths: &crate::config::Paths,
    vid: u16,
    pid: u16,
    dry_run: bool,
) -> Result<DeviceTransport, String> {
    let config = DeviceConfig {
        paths: paths.clone(),
        vid,
        pid,
        dry_run,
        valid_indices: keymap.indices(),
        fn_index: keymap.fn_index(),
        model: keymap.model.clone(),
    };
    DeviceTransport::open(config, new_raw_log())
}
