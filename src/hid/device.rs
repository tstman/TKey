//! HID discovery, transport, raw logging and the initial-backup write gate.
//!
//! Only the two vendor collections are ever opened:
//!
//! * usage page `0xFFFF`, usage `0x0001` (`MI_01&COL05`)
//! * usage page `0xFFFF`, usage `0x0002` (`MI_02`)
//!
//! Keyboard/mouse/consumer collections (`MI_00`, `MI_01&COL01..03`) are
//! filtered out before any handle is opened.

use std::time::{Duration, Instant};

use hidapi::{HidApi, HidDevice, HidError};

use crate::config::backup::{
    initial_backup_exists, save_initial, save_with_prefix, KbSnapshot,
};
use crate::config::profile::Performance;
use crate::config::{Paths, MATRIX_SIZE};
use crate::hid::protocol::{self, Frame, ProtocolError, Transport, REPORT_LEN};
use crate::hid::{push_raw, ConnectionStatus, RawDir, RawLog};

pub const VENDOR_USAGE_PAGE: u16 = 0xFFFF;
pub const VENDOR_USAGE_COL05: u16 = 0x0001;
pub const VENDOR_USAGE_MAIN: u16 = 0x0002;
pub const QUIET_AFTER_WRITE: Duration = Duration::from_millis(400);

#[derive(Clone, Debug)]
pub struct InterfaceInfo {
    pub usage_page: u16,
    pub usage: u16,
    pub interface: i32,
    pub path: String,
    pub product: String,
    pub manufacturer: String,
}

impl InterfaceInfo {
    pub fn is_allowed(&self) -> bool {
        self.usage_page == VENDOR_USAGE_PAGE
            && (self.usage == VENDOR_USAGE_COL05 || self.usage == VENDOR_USAGE_MAIN)
    }

    pub fn label(&self) -> String {
        let name = match (self.usage_page, self.usage) {
            (VENDOR_USAGE_PAGE, VENDOR_USAGE_MAIN) => "MI_02 (0xFFFF:0x0002)",
            (VENDOR_USAGE_PAGE, VENDOR_USAGE_COL05) => "MI_01&COL05 (0xFFFF:0x0001)",
            _ => "unrelated HID collection",
        };
        format!("{name}, interface {}", self.interface)
    }
}

/// Enumerate all HID collections for the target VID:PID. This is read-only and
/// safe to call before a device is opened.
pub fn list_interfaces(vid: u16, pid: u16) -> Result<Vec<InterfaceInfo>, String> {
    let mut api = HidApi::new().map_err(|e| format!("could not start HID: {e}"))?;
    api.refresh_devices()
        .map_err(|e| format!("could not enumerate HID devices: {e}"))?;
    Ok(api
        .device_list()
        .filter(|info| info.vendor_id() == vid && info.product_id() == pid)
        .map(|info| InterfaceInfo {
            usage_page: info.usage_page(),
            usage: info.usage(),
            interface: info.interface_number(),
            path: info.path().to_string_lossy().to_string(),
            product: info.product_string().unwrap_or_default().to_string(),
            manufacturer: info.manufacturer_string().unwrap_or_default().to_string(),
        })
        .collect())
}

#[derive(Clone, Debug)]
pub struct DeviceConfig {
    pub paths: Paths,
    pub vid: u16,
    pub pid: u16,
    pub dry_run: bool,
    pub valid_indices: Vec<u8>,
    pub fn_index: u8,
    pub model: String,
}

pub struct DeviceTransport {
    api: Option<HidApi>,
    dev: Option<HidDevice>,
    pub config: DeviceConfig,
    pub raw: RawLog,
    pub status: ConnectionStatus,
    last_mutation: Option<Instant>,
    last_tx_was_live: bool,
    gate_done: bool,
    gate_path: Option<String>,
    last_gate_error: Option<String>,
    read_only: bool,
    last_perf: Option<Performance>,
    last_colors: Option<Vec<[u8; 3]>>,
}

impl DeviceTransport {
    pub fn open(config: DeviceConfig, raw: RawLog) -> Result<Self, String> {
        let mut this = Self {
            api: Some(HidApi::new().map_err(|e| format!("could not start HID: {e}"))?),
            dev: None,
            status: ConnectionStatus {
                dry_run: config.dry_run,
                model: config.model.clone(),
                ..Default::default()
            },
            config,
            raw,
            last_mutation: None,
            last_tx_was_live: false,
            gate_done: false,
            gate_path: None,
            last_gate_error: None,
            read_only: false,
            last_perf: None,
            last_colors: None,
        };
        this.connect()?;
        Ok(this)
    }

    /// Tournament / read-only mode: reject every mutating feature report at the
    /// transport boundary so no UI path can bypass the guard.
    pub fn set_read_only(&mut self, on: bool) {
        self.read_only = on;
    }

    /// Remember the last full snapshot so ghost slots (matrix entries that do
    /// not belong to one of the 67 physical keys) can be preserved verbatim.
    pub fn note_snapshot(&mut self, snapshot: &KbSnapshot) {
        self.last_perf = Some(snapshot.performance());
        if snapshot.colors.len() >= MATRIX_SIZE {
            self.last_colors = Some(snapshot.colors[..MATRIX_SIZE].to_vec());
        }
    }

    pub fn cache_performance(&mut self, perf: &Performance) {
        self.last_perf = Some(perf.clone());
    }

    pub fn cache_colors(&mut self, colors: &[[u8; 3]]) {
        if colors.len() >= MATRIX_SIZE {
            self.last_colors = Some(colors[..MATRIX_SIZE].to_vec());
        }
    }

    fn valid_mask(&self) -> [bool; MATRIX_SIZE] {
        let mut valid = [false; MATRIX_SIZE];
        for &idx in &self.config.valid_indices {
            if (idx as usize) < MATRIX_SIZE {
                valid[idx as usize] = true;
            }
        }
        valid
    }

    /// Copy the 59 ghost slots from the last hardware snapshot (or a fresh
    /// read) into the payload before any 126-entry performance table is sent.
    /// The firmware always receives all 126 entries, so this is the only way
    /// to guarantee that untouched calibration data cannot be overwritten.
    pub fn merge_ghost_performance(&mut self, perf: &mut Performance) -> protocol::Result<()> {
        if self.last_perf.is_none() {
            let valid = self.config.valid_indices.clone();
            self.last_perf = Some(protocol::read_performance(self, &valid)?);
        }
        let valid = self.valid_mask();
        if let Some(base) = &self.last_perf {
            merge_ghost_performance_from(base, perf, &valid);
        }
        Ok(())
    }

    /// Preserve ghost entries of the one-byte mode/SOCD table.
    pub fn merge_ghost_mode(&mut self, mode: &mut [u8; MATRIX_SIZE]) -> protocol::Result<()> {
        if self.last_perf.is_none() {
            let valid = self.config.valid_indices.clone();
            self.last_perf = Some(protocol::read_performance(self, &valid)?);
        }
        let valid = self.valid_mask();
        if let Some(base) = &self.last_perf {
            for (i, slot) in mode.iter_mut().enumerate() {
                if !valid[i] {
                    *slot = base.mode[i];
                }
            }
        }
        Ok(())
    }

    /// Same protection for the 126-entry RGB picture table.
    pub fn merge_ghost_colors(&mut self, colors: &mut [[u8; 3]]) -> protocol::Result<()> {
        if colors.len() < MATRIX_SIZE {
            return Err(ProtocolError::BadData(format!(
                "colour table has {} entries, expected {MATRIX_SIZE}",
                colors.len()
            )));
        }
        if self.last_colors.is_none() {
            self.last_colors = Some(protocol::read_colors(self)?);
        }
        let valid = self.valid_mask();
        if let Some(base) = &self.last_colors {
            merge_ghost_colors_from(base, colors, &valid);
        }
        Ok(())
    }

    pub fn status_snapshot(&self) -> ConnectionStatus {
        let mut st = self.status.clone();
        st.connected = self.dev.is_some();
        st.dry_run = self.config.dry_run;
        st.backup_path = self.gate_path.clone();
        if let Some(err) = &self.last_gate_error {
            st.last_error = Some(err.clone());
        }
        st
    }

    /// Open the first vendor collection that answers `GET_USB_VERSION`.
    /// Prefers MI_02 (usage 2), then MI_01&COL05 (usage 1).
    pub fn connect(&mut self) -> Result<(), String> {
        if self.dev.is_some() {
            return Ok(());
        }
        let mut api = match self.api.take() {
            Some(api) => api,
            None => HidApi::new().map_err(|e| format!("could not start HID: {e}"))?,
        };
        if let Err(e) = api.refresh_devices() {
            self.api = Some(api);
            return Err(format!("could not enumerate HID devices: {e}"));
        }

        let mut candidates: Vec<hidapi::DeviceInfo> = api
            .device_list()
            .filter(|info| {
                info.vendor_id() == self.config.vid
                    && info.product_id() == self.config.pid
                    && info.usage_page() == VENDOR_USAGE_PAGE
                    && (info.usage() == VENDOR_USAGE_MAIN
                        || info.usage() == VENDOR_USAGE_COL05)
            })
            .cloned()
            .collect();
        candidates.sort_by_key(|info| if info.usage() == VENDOR_USAGE_MAIN { 0 } else { 1 });

        if candidates.is_empty() {
            self.api = Some(api);
            let msg = format!(
                "no vendor HID interface found for {:04X}:{:04X}. Plug the keyboard in directly \
                 (do not use a KVM) and close the official driver.",
                self.config.vid, self.config.pid
            );
            self.status.last_error = Some(msg.clone());
            return Err(msg);
        }

        let mut errors = Vec::new();
        for info in candidates {
            let usage = info.usage();
            let interface = info.interface_number();
            let path = info.path().to_string_lossy().to_string();
            let product = info.product_string().unwrap_or("KB900L").to_string();
            let label = if usage == VENDOR_USAGE_MAIN {
                "MI_02"
            } else {
                "MI_01&COL05"
            };
            let dev = match api.open_path(info.path()) {
                Ok(dev) => dev,
                Err(e) => {
                    errors.push(format!("{label}: open failed: {e}"));
                    continue;
                }
            };
            self.dev = Some(dev);
            push_raw(
                &self.raw,
                RawDir::Info,
                &[],
                &format!("opened {label} (interface {interface}, usage {usage:#06X})"),
            );
            match protocol::read_version(self) {
                Ok(version) => {
                    self.api = Some(api);
                    self.status.connected = true;
                    self.status.interface = label.to_string();
                    self.status.path = path;
                    self.status.product = product;
                    self.status.device_id = version.device_id;
                    self.status.firmware = version.firmware_string();
                    self.status.last_error = None;
                    return Ok(());
                }
                Err(e) => {
                    errors.push(format!("{label}: opened but did not answer: {e}"));
                    self.dev = None;
                }
            }
        }

        self.api = Some(api);
        self.dev = None;
        self.status.connected = false;
        let msg = format!("could not open the KB900L vendor interface: {}", errors.join("; "));
        self.status.last_error = Some(msg.clone());
        Err(msg)
    }

    fn handle_io_error(&mut self, err: &HidError) -> ProtocolError {
        let text = err.to_string();
        self.status.last_error = Some(text.clone());
        self.status.connected = false;
        self.dev = None;
        ProtocolError::Disconnected(text)
    }

    /// Before the first real mutation of this process, take a full snapshot and
    /// store it. If an untouched initial backup already exists, keep it and save
    /// this run's pre-write state as a separate `before_write_*` file.
    fn ensure_write_gate(&mut self) -> protocol::Result<()> {
        if self.gate_done {
            return Ok(());
        }
        push_raw(
            &self.raw,
            RawDir::Info,
            &[],
            "first real write: reading a full snapshot for the safety backup",
        );
        let valid_indices = self.config.valid_indices.clone();
        let model = self.config.model.clone();
        let snapshot: KbSnapshot = protocol::read_snapshot(self, &valid_indices, &model)?;
        self.note_snapshot(&snapshot);
        let saved = if initial_backup_exists(&self.config.paths) {
            save_with_prefix(&self.config.paths, "before_write", &snapshot)
        } else {
            save_initial(&self.config.paths, &snapshot)
        };
        match saved {
            Ok(path) => {
                self.gate_done = true;
                self.gate_path = Some(path.to_string_lossy().to_string());
                self.last_gate_error = None;
                push_raw(
                    &self.raw,
                    RawDir::Info,
                    &[],
                    &format!("safety backup saved to {}", path.display()),
                );
                Ok(())
            }
            Err(e) => {
                self.last_gate_error = Some(e.clone());
                Err(ProtocolError::Unsupported(format!(
                    "write refused: could not save the safety backup ({e})"
                )))
            }
        }
    }

    fn payload_bytes(payload: &Frame) -> [u8; REPORT_LEN + 1] {
        let mut buf = [0u8; REPORT_LEN + 1];
        buf[1..].copy_from_slice(payload);
        buf
    }
}

impl Transport for DeviceTransport {
    fn send_payload(&mut self, payload: &Frame, mutating: bool) -> protocol::Result<()> {
        if self.dev.is_none() {
            return Err(ProtocolError::Disconnected(
                "the keyboard is not open".into(),
            ));
        }
        if mutating {
            if self.read_only {
                return Err(ProtocolError::Unsupported(
                    "write refused: read-only / tournament mode is active".into(),
                ));
            }
            if self.config.dry_run {
                push_raw(
                    &self.raw,
                    RawDir::Tx,
                    payload,
                    "dry-run: write suppressed (not sent)",
                );
                return Ok(());
            }
            self.ensure_write_gate()?;
        }

        let buf = Self::payload_bytes(payload);
        let is_live_query = !mutating
            && payload.len() >= 2
            && payload[0] == protocol::GET_MULTI
            && payload[1] == protocol::OP_LIVE;
        self.last_tx_was_live = is_live_query;
        if !is_live_query {
            push_raw(
                &self.raw,
                RawDir::Tx,
                &buf,
                if mutating { "write" } else { "query" },
            );
        }
        let Some(dev) = self.dev.as_ref() else {
            return Err(ProtocolError::Disconnected(
                "the keyboard disconnected".into(),
            ));
        };
        match dev.send_feature_report(&buf) {
            Ok(()) => {
                if mutating {
                    self.last_mutation = Some(Instant::now());
                }
                Ok(())
            }
            Err(e) => Err(self.handle_io_error(&e)),
        }
    }

    fn recv_payload(&mut self) -> protocol::Result<Frame> {
        if let Some(last) = self.last_mutation {
            let quiet = QUIET_AFTER_WRITE.saturating_sub(last.elapsed());
            if !quiet.is_zero() {
                std::thread::sleep(quiet);
            }
        }
        let Some(dev) = self.dev.as_ref() else {
            return Err(ProtocolError::Disconnected(
                "the keyboard is not open".into(),
            ));
        };
        let mut buf = [0u8; REPORT_LEN + 1];
        let suppress_raw = self.last_tx_was_live;
        self.last_tx_was_live = false;
        match dev.get_feature_report(&mut buf) {
            Ok(n) if n > REPORT_LEN => {
                let mut frame = [0u8; REPORT_LEN];
                frame.copy_from_slice(&buf[1..=REPORT_LEN]);
                if !suppress_raw {
                    push_raw(&self.raw, RawDir::Rx, &buf[..=REPORT_LEN], "reply");
                }
                Ok(frame)
            }
            Ok(n) if n == REPORT_LEN => {
                let mut frame = [0u8; REPORT_LEN];
                frame.copy_from_slice(&buf[..REPORT_LEN]);
                if !suppress_raw {
                    push_raw(&self.raw, RawDir::Rx, &buf[..REPORT_LEN], "reply without report ID");
                }
                Ok(frame)
            }
            Ok(n) => Err(ProtocolError::Io(format!(
                "keyboard returned a {n}-byte feature report"
            ))),
            Err(e) => Err(self.handle_io_error(&e)),
        }
    }

    fn sleep_ms(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn is_dry_run(&self) -> bool {
        self.config.dry_run
    }
}

/// Pure ghost-slot merge for the performance tables: every slot that does not
/// belong to one of the physical keys is copied verbatim from the last hardware
/// snapshot so a 126-entry write can never clobber untouched calibration data.
pub fn merge_ghost_performance_from(
    base: &Performance,
    perf: &mut Performance,
    valid: &[bool; MATRIX_SIZE],
) {
    for (i, &is_valid) in valid.iter().enumerate() {
        if is_valid {
            continue;
        }
        perf.actuation[i] = base.actuation[i];
        perf.release[i] = base.release[i];
        perf.rt_press[i] = base.rt_press[i];
        perf.rt_lift[i] = base.rt_lift[i];
        perf.dead[i] = base.dead[i];
        perf.mode[i] = base.mode[i];
    }
}

/// Pure ghost-slot merge for the 126-entry RGB picture table.
pub fn merge_ghost_colors_from(
    base: &[[u8; 3]],
    colors: &mut [[u8; 3]],
    valid: &[bool; MATRIX_SIZE],
) {
    for (i, &is_valid) in valid.iter().enumerate() {
        if !is_valid && i < base.len() && i < colors.len() {
            colors[i] = base[i];
        }
    }
}

#[cfg(test)]
fn parse_firmware(s: &str) -> u16 {
    let trimmed = s.trim_start_matches(['V', 'v']);
    u16::from_str_radix(trimmed, 16).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kb_valid_mask() -> [bool; MATRIX_SIZE] {
        let keymap: crate::config::Keymap =
            serde_json::from_str(include_str!("../../assets/keymap_kb900l.json"))
                .expect("embedded keymap must parse");
        let mut mask = [false; MATRIX_SIZE];
        for idx in keymap.indices() {
            mask[idx as usize] = true;
        }
        mask
    }

    #[test]
    fn ghost_merge_preserves_59_ghost_slots_and_leaves_67_keys_alone() {
        let valid = kb_valid_mask();
        assert_eq!(valid.iter().filter(|v| **v).count(), 67);
        assert_eq!(valid.iter().filter(|v| !**v).count(), 59);

        let mut base = Performance::default();
        for i in 0..MATRIX_SIZE {
            base.actuation[i] = 11 + i as u16;
            base.release[i] = 21 + i as u16;
            base.rt_press[i] = 31 + i as u16;
            base.rt_lift[i] = 41 + i as u16;
            base.dead[i] = 5 + (i as u16 % 7);
            base.mode[i] = (i % 5) as u8;
        }
        let mut payload = Performance::default();
        let before = payload.clone();
        merge_ghost_performance_from(&base, &mut payload, &valid);
        for i in 0..MATRIX_SIZE {
            if valid[i] {
                assert_eq!(payload.actuation[i], before.actuation[i], "key slot {i} changed");
                assert_eq!(payload.mode[i], before.mode[i], "key slot {i} mode changed");
            } else {
                assert_eq!(payload.actuation[i], base.actuation[i], "ghost {i} act");
                assert_eq!(payload.release[i], base.release[i], "ghost {i} rel");
                assert_eq!(payload.rt_press[i], base.rt_press[i], "ghost {i} rtp");
                assert_eq!(payload.rt_lift[i], base.rt_lift[i], "ghost {i} rtl");
                assert_eq!(payload.dead[i], base.dead[i], "ghost {i} dead");
                assert_eq!(payload.mode[i], base.mode[i], "ghost {i} mode");
            }
        }
    }

    #[test]
    fn ghost_merge_preserves_ghost_colours() {
        let valid = kb_valid_mask();
        let base: Vec<[u8; 3]> = (0..MATRIX_SIZE).map(|i| [i as u8, 7, 9]).collect();
        let mut colors = vec![[250, 204, 21]; MATRIX_SIZE];
        merge_ghost_colors_from(&base, &mut colors, &valid);
        for i in 0..MATRIX_SIZE {
            if valid[i] {
                assert_eq!(colors[i], [250, 204, 21]);
            } else {
                assert_eq!(colors[i], base[i]);
            }
        }
    }

    #[test]
    fn firmware_strings_roundtrip() {
        assert_eq!(parse_firmware("V1A2B"), 0x1A2B);
        assert_eq!(parse_firmware("0x0"), 0);
    }

    #[test]
    fn only_vendor_usages_are_allowed() {
        let make = |page, usage| InterfaceInfo {
            usage_page: page,
            usage,
            interface: 2,
            path: String::new(),
            product: String::new(),
            manufacturer: String::new(),
        };
        assert!(make(0xFFFF, 0x0001).is_allowed());
        assert!(make(0xFFFF, 0x0002).is_allowed());
        assert!(!make(0x0001, 0x0006).is_allowed());
    }

    #[test]
    fn report_id_is_prepended() {
        let mut payload = [0u8; REPORT_LEN];
        payload[0] = 0x8F;
        payload[7] = 0x71;
        let buf = DeviceTransport::payload_bytes(&payload);
        assert_eq!(buf.len(), 65);
        assert_eq!(buf[0], 0);
        assert_eq!(buf[1], 0x8F);
        assert_eq!(buf[8], 0x71);
    }
}
