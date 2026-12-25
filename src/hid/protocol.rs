//! Exact RY5088 feature-report protocol, ported from `.refs/x68-control/server.py`.
//!
//! Nothing in this module touches a USB device directly. `Transport` is
//! implemented by `hid::device::Device`; the mock transport in the tests lets
//! the frame encoders be validated without hardware.

use std::fmt;

use crate::config::backup::{KbSnapshot, TablesSnapshot};
use crate::config::profile::{
    Lighting, MacroDef, MacroEvent, PlayMode, POLL_RATES,
};
use crate::config::MATRIX_SIZE;

pub const REPORT_LEN: usize = 64;
pub const MATRIX: usize = MATRIX_SIZE;
pub const MACRO_SLOTS: usize = 8;
pub const MACRO_BYTES: usize = 250;
pub const TABLE_CHUNK: usize = 56;

pub const GET_USB_VERSION: u8 = 0x8F;
pub const GET_PROFILE: u8 = 0x84;
pub const SET_KEYMATRIX: u8 = 0x0A;
pub const GET_KEYMATRIX: u8 = 0x8A;
pub const SET_MACRO: u8 = 0x0B;
pub const GET_MACRO: u8 = 0x8B;
pub const SET_MULTI: u8 = 0x65;
pub const GET_MULTI: u8 = 0xE5;
pub const SET_LED: u8 = 0x07;
pub const GET_LED: u8 = 0x87;
pub const SET_REPORT: u8 = 0x03;
pub const GET_REPORT: u8 = 0x83;
pub const SET_FN: u8 = 0x10;
pub const GET_FN: u8 = 0x90;
pub const SET_PROFILE: u8 = 0x04;
pub const SET_PIC: u8 = 0x0C;
pub const GET_PIC: u8 = 0x8C;
/// Firmware reset opcode from the vendor protocol. Hard red line: never used.
#[allow(dead_code)]
pub const SET_RESET: u8 = 0x01; // deliberately never sent

pub const OP_ACT: u8 = 0;
pub const OP_REL: u8 = 1;
pub const OP_RT_PRESS: u8 = 2;
pub const OP_RT_LIFT: u8 = 3;
pub const OP_DEAD: u8 = 6;
pub const OP_MODE: u8 = 7;
pub const OP_SNAP: u8 = 9;
pub const OP_LIVE: u8 = 254;
pub const EFFECT_CUSTOM: u8 = 13;

pub type Frame = [u8; REPORT_LEN];

#[derive(Debug, Clone)]
pub enum ProtocolError {
    Disconnected(String),
    Io(String),
    WrongReply { expected: u8, got: u8 },
    BadData(String),
    Unsupported(String),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disconnected(s) => write!(f, "keyboard not connected: {s}"),
            Self::Io(s) => write!(f, "HID transfer failed: {s}"),
            Self::WrongReply { expected, got } => {
                write!(f, "keyboard answered with 0x{got:02X}, expected 0x{expected:02X}")
            }
            Self::BadData(s) => write!(f, "keyboard returned unusable data: {s}"),
            Self::Unsupported(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for ProtocolError {}

impl ProtocolError {
    pub fn is_disconnected(&self) -> bool {
        matches!(self, Self::Disconnected(_))
    }
}

pub type Result<T> = std::result::Result<T, ProtocolError>;

pub trait Transport {
    /// Send a 64-byte payload. The implementation prepends report ID 0.
    /// If `mutating` is true and dry-run is active, it logs and discards it.
    fn send_payload(&mut self, payload: &Frame, mutating: bool) -> Result<()>;
    fn recv_payload(&mut self) -> Result<Frame>;
    fn sleep_ms(&mut self, ms: u64);
    fn is_dry_run(&self) -> bool;
}

/// `pack` from x68-control: checksum in byte 7 over bytes 0..7.
pub fn pack(data: &[u8]) -> Frame {
    let mut b = [0u8; REPORT_LEN];
    let n = data.len().min(REPORT_LEN);
    b[..n].copy_from_slice(&data[..n]);
    b[7] = checksum7(&b);
    b
}

pub fn checksum7(b: &[u8; REPORT_LEN]) -> u8 {
    (255u16 - (b[0..7].iter().map(|v| *v as u16).sum::<u16>() & 0xFF)) as u8
}

pub fn checksum8(b: &[u8; REPORT_LEN]) -> u8 {
    (255u16 - (b[0..8].iter().map(|v| *v as u16).sum::<u16>() & 0xFF)) as u8
}

fn xfer<T: Transport>(t: &mut T, data: &[u8], delay_ms: u64) -> Result<Frame> {
    let frame = pack(data);
    t.send_payload(&frame, false)?;
    t.sleep_ms(delay_ms);
    t.recv_payload()
}

fn send_frame<T: Transport>(t: &mut T, frame: Frame, delay_ms: u64) -> Result<()> {
    t.send_payload(&frame, true)?;
    t.sleep_ms(delay_ms);
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionInfo {
    pub device_id: u16,
    pub firmware: u16,
    pub raw: [u8; REPORT_LEN],
}

impl Default for VersionInfo {
    fn default() -> Self {
        Self {
            device_id: 0,
            firmware: 0,
            raw: [0u8; REPORT_LEN],
        }
    }
}

impl VersionInfo {
    pub fn firmware_string(&self) -> String {
        format!("V{:X}", self.firmware)
    }
}

pub fn read_version<T: Transport>(t: &mut T) -> Result<VersionInfo> {
    let mut last = None;
    for _ in 0..3 {
        let r = xfer(t, &[GET_USB_VERSION], 10)?;
        if r[0] == GET_USB_VERSION {
            return Ok(VersionInfo {
                device_id: u16::from_le_bytes([r[1], r[2]]),
                firmware: u16::from_le_bytes([r[7], r[8]]),
                raw: r,
            });
        }
        last = Some(r[0]);
        t.sleep_ms(20);
    }
    Err(ProtocolError::WrongReply {
        expected: GET_USB_VERSION,
        got: last.unwrap_or(0),
    })
}

pub fn read_profile<T: Transport>(t: &mut T) -> Result<u8> {
    let r = xfer(t, &[GET_PROFILE], 8)?;
    if r[0] == GET_PROFILE {
        Ok(r[1] & 3)
    } else {
        let r = xfer(t, &[GET_PROFILE], 12)?;
        if r[0] == GET_PROFILE {
            Ok(r[1] & 3)
        } else {
            Err(ProtocolError::WrongReply {
                expected: GET_PROFILE,
                got: r[0],
            })
        }
    }
}

fn decode_u16(buf: &[u8]) -> Vec<u16> {
    buf.chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect()
}

fn read_pages<T: Transport>(
    t: &mut T,
    command: u8,
    header: &[u8],
    pages: usize,
    page_delay: u64,
) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(pages * REPORT_LEN);
    for page in 0..pages {
        let mut data = Vec::with_capacity(header.len() + 2);
        data.extend_from_slice(header);
        if command == GET_MULTI {
            data.push(1);
        }
        data.push(page as u8);
        let r = xfer(t, &data, page_delay)?;
        out.extend_from_slice(&r);
    }
    Ok(out)
}

pub fn read_table_u16<T: Transport>(
    t: &mut T,
    op: u8,
    valid_indices: &[u8],
) -> Result<[u16; MATRIX]> {
    let (lo, hi) = sane_range(op);
    let pages = 5;
    let mut last_err = None;
    for attempt in 0..4 {
        if attempt > 0 {
            t.sleep_ms(300);
        }
        let mut previous: Option<Vec<u8>> = None;
        let mut good: Option<Vec<u8>> = None;
        for _ in 0..4 {
            let out = read_pages(t, GET_MULTI, &[GET_MULTI, op], pages, 6)?;
            if previous.as_ref() == Some(&out) {
                good = Some(out);
                break;
            }
            previous = Some(out);
        }
        let Some(buf) = good else {
            last_err = Some("two table reads did not agree".to_string());
            continue;
        };
        let vals = decode_u16(&buf);
        if vals.len() < MATRIX {
            last_err = Some(format!("table returned {} values", vals.len()));
            continue;
        }
        let mut out = [0u16; MATRIX];
        out.copy_from_slice(&vals[..MATRIX]);
        if valid_indices
            .iter()
            .all(|&i| (i as usize) < MATRIX && (lo..=hi).contains(&out[i as usize]))
        {
            return Ok(out);
        }
        last_err = Some("table values were outside the sane range".into());
    }
    Err(ProtocolError::BadData(
        last_err.unwrap_or_else(|| "mixed-up table replies".into()),
    ))
}

pub fn read_table_u8<T: Transport>(t: &mut T, op: u8, _valid_indices: &[u8]) -> Result<[u8; MATRIX]> {
    let mut last_err = None;
    for attempt in 0..4 {
        if attempt > 0 {
            t.sleep_ms(300);
        }
        let mut previous: Option<Vec<u8>> = None;
        let mut good: Option<Vec<u8>> = None;
        for _ in 0..4 {
            let out = read_pages(t, GET_MULTI, &[GET_MULTI, op], 3, 6)?;
            if previous.as_ref() == Some(&out) {
                good = Some(out);
                break;
            }
            previous = Some(out);
        }
        let Some(buf) = good else {
            last_err = Some("two table reads did not agree".to_string());
            continue;
        };
        if buf.len() < MATRIX {
            last_err = Some(format!("table returned {} values", buf.len()));
            continue;
        }
        let mut out = [0u8; MATRIX];
        out.copy_from_slice(&buf[..MATRIX]);
        return Ok(out);
    }
    Err(ProtocolError::BadData(
        last_err.unwrap_or_else(|| "mixed-up table replies".into()),
    ))
}

fn sane_range(op: u8) -> (u16, u16) {
    match op {
        OP_ACT => (10, 350),
        OP_REL => (1, 350),
        OP_RT_PRESS | OP_RT_LIFT => (0, 350),
        OP_DEAD => (0, 200),
        _ => (0, 65535),
    }
}

pub fn write_table_u16<T: Transport>(t: &mut T, op: u8, vals: &[u16; MATRIX]) -> Result<()> {
    let mut data = Vec::with_capacity(MATRIX * 2);
    for v in vals {
        data.push((*v & 0xFF) as u8);
        data.push((*v >> 8) as u8);
    }
    let pages: Vec<&[u8]> = data.chunks(TABLE_CHUNK).collect();
    for (page, chunk) in pages.iter().enumerate() {
        let last = if page + 1 == pages.len() { 1 } else { 0 };
        let header = pack(&[SET_MULTI, op, 1, page as u8, last]);
        let mut frame = [0u8; REPORT_LEN];
        frame[..8].copy_from_slice(&header[..8]);
        frame[8..8 + chunk.len()].copy_from_slice(chunk);
        send_frame(t, frame, 30)?;
    }
    t.sleep_ms(300);
    Ok(())
}

pub fn write_table_u8<T: Transport>(t: &mut T, op: u8, vals: &[u8; MATRIX]) -> Result<()> {
    let pages: Vec<&[u8]> = vals.chunks(TABLE_CHUNK).collect();
    for (page, chunk) in pages.iter().enumerate() {
        let last = if page + 1 == pages.len() { 1 } else { 0 };
        let header = pack(&[SET_MULTI, op, 1, page as u8, last]);
        let mut frame = [0u8; REPORT_LEN];
        frame[..8].copy_from_slice(&header[..8]);
        frame[8..8 + chunk.len()].copy_from_slice(chunk);
        send_frame(t, frame, 30)?;
    }
    t.sleep_ms(300);
    Ok(())
}

/// One-byte SOCD partner table. x68 sends `[SET_MULTI, 9, 0, index, last]`
/// packed, then the one partner byte after the 8-byte header.
pub fn write_snap_partner<T: Transport>(t: &mut T, index: u8, partner: u8) -> Result<()> {
    let header = pack(&[SET_MULTI, OP_SNAP, 0, index, 1]);
    let mut frame = [0u8; REPORT_LEN];
    frame[..8].copy_from_slice(&header[..8]);
    frame[8] = partner;
    send_frame(t, frame, 80)
}

pub fn read_snap_partner<T: Transport>(t: &mut T) -> Result<[u8; MATRIX]> {
    // x68 uses three pages for this one-byte table (same as mode).
    read_table_u8(t, OP_SNAP, &[])
}

fn plausible_action_row(row: &[u8; 4]) -> bool {
    row != &[0xFF; 4]
}

pub fn read_keymatrix<T: Transport>(t: &mut T, profile: u8) -> Result<Vec<[u8; 4]>> {
    let mut last = Vec::new();
    for _attempt in 0..4 {
        let out = read_pages(t, GET_KEYMATRIX, &[GET_KEYMATRIX, profile & 3, 255], 8, 6)?;
        let rows: Vec<[u8; 4]> = out
            .chunks_exact(4)
            .take(MATRIX)
            .map(|c| [c[0], c[1], c[2], c[3]])
            .collect();
        if rows.len() == MATRIX && rows.iter().all(plausible_action_row) {
            last = rows;
            break;
        }
    }
    if last.len() != MATRIX {
        return Err(ProtocolError::BadData("keymap read was incomplete".into()));
    }
    Ok(last)
}

pub fn read_fn_layer<T: Transport>(t: &mut T) -> Result<Vec<[u8; 4]>> {
    let mut last = Vec::new();
    for _attempt in 0..4 {
        let out = read_pages(t, GET_FN, &[GET_FN, 0, 0, 255], 8, 6)?;
        let rows: Vec<[u8; 4]> = out
            .chunks_exact(4)
            .take(MATRIX)
            .map(|c| [c[0], c[1], c[2], c[3]])
            .collect();
        if rows.len() == MATRIX && rows.iter().all(plausible_action_row) {
            last = rows;
            break;
        }
    }
    if last.len() != MATRIX {
        return Err(ProtocolError::BadData("Fn layer read was incomplete".into()));
    }
    Ok(last)
}

pub fn write_key_action<T: Transport>(
    t: &mut T,
    profile: u8,
    index: u8,
    four: [u8; 4],
) -> Result<()> {
    let mut b = [0u8; REPORT_LEN];
    b[0] = SET_KEYMATRIX;
    b[1] = profile & 3;
    b[2] = index;
    b[5] = 1;
    b[6] = 0;
    b[8..12].copy_from_slice(&four);
    let header = pack(&b[..7]);
    let mut frame = [0u8; REPORT_LEN];
    frame[..8].copy_from_slice(&header[..8]);
    frame[8..12].copy_from_slice(&four);
    send_frame(t, frame, 80)
}

pub fn write_fn_action<T: Transport>(t: &mut T, index: u8, four: [u8; 4]) -> Result<()> {
    let mut b = [0u8; REPORT_LEN];
    b[0] = SET_FN;
    b[3] = index;
    b[8..12].copy_from_slice(&four);
    let header = pack(&b[..7]);
    let mut frame = [0u8; REPORT_LEN];
    frame[..8].copy_from_slice(&header[..8]);
    frame[8..12].copy_from_slice(&four);
    send_frame(t, frame, 80)
}

pub fn encode_macro(def: &MacroDef) -> Result<Vec<u8>> {
    def.validate().map_err(ProtocolError::BadData)?;
    let mut out = Vec::with_capacity(def.encoded_len());
    out.push((def.repeat & 0xFF) as u8);
    out.push((def.repeat >> 8) as u8);
    for ev in &def.events {
        let delay = ev.delay_ms.clamp(1, 60000);
        if delay <= 127 {
            out.push(ev.hid);
            out.push((delay as u8) | if ev.down { 0x80 } else { 0 });
        } else {
            out.push(ev.hid);
            out.push(if ev.down { 0x80 } else { 0 });
            out.push((delay & 0xFF) as u8);
            out.push((delay >> 8) as u8);
        }
    }
    Ok(out)
}

pub fn decode_macro(buf: &[u8], slot: Option<u8>) -> MacroDef {
    let repeat = if buf.len() >= 2 {
        let r = u16::from_le_bytes([buf[0], buf[1]]);
        if r == 0 || r == 0xFFFF {
            1
        } else {
            r
        }
    } else {
        1
    };
    let mut events = Vec::new();
    let mut n = 2usize;
    while n + 1 < buf.len() {
        let code = buf[n];
        let flag = buf[n + 1];
        if !(4..=244).contains(&code) {
            break;
        }
        let down = flag & 0x80 != 0;
        let short = flag & 0x7F;
        if short != 0 {
            events.push(MacroEvent {
                hid: code,
                down,
                delay_ms: short as u16,
            });
            n += 2;
        } else {
            if n + 3 >= buf.len() {
                break;
            }
            let delay = u16::from_le_bytes([buf[n + 2], buf[n + 3]]).max(1);
            events.push(MacroEvent {
                hid: code,
                down,
                delay_ms: delay,
            });
            n += 4;
        }
    }
    MacroDef {
        name: slot
            .map(|s| format!("Macro {}", s + 1))
            .unwrap_or_else(|| "Macro".into()),
        repeat,
        events,
        play: PlayMode::Once,
        humanize: 0,
        enabled: false,
        slot,
        trigger: None,
    }
}

pub fn read_macro<T: Transport>(t: &mut T, slot: u8) -> Result<MacroDef> {
    let mut out = Vec::with_capacity(4 * REPORT_LEN);
    for page in 0..4u8 {
        let r = xfer(t, &[GET_MACRO, slot, page], 8)?;
        out.extend_from_slice(&r);
    }
    Ok(decode_macro(&out[..MACRO_BYTES.min(out.len())], Some(slot)))
}

pub fn write_macro<T: Transport>(t: &mut T, slot: u8, def: &MacroDef) -> Result<()> {
    let mut data = encode_macro(def)?;
    if data.is_empty() {
        data.resize(TABLE_CHUNK, 0);
    } else {
        let rem = data.len() % TABLE_CHUNK;
        if rem != 0 {
            data.resize(data.len() + (TABLE_CHUNK - rem), 0);
        }
    }
    let pages: Vec<&[u8]> = data.chunks(TABLE_CHUNK).collect();
    for (page, chunk) in pages.iter().enumerate() {
        let last = if page + 1 == pages.len() { 1 } else { 0 };
        let header = pack(&[SET_MACRO, slot.saturating_mul(2), page as u8, TABLE_CHUNK as u8, last]);
        let mut frame = [0u8; REPORT_LEN];
        frame[..8].copy_from_slice(&header[..8]);
        frame[8..8 + chunk.len()].copy_from_slice(chunk);
        send_frame(t, frame, 30)?;
    }
    t.sleep_ms(200);
    Ok(())
}

pub fn read_light<T: Transport>(t: &mut T) -> Result<Lighting> {
    let mut r = xfer(t, &[GET_LED], 10)?;
    if r[0] != GET_LED {
        r = xfer(t, &[GET_LED], 20)?;
    }
    if r[0] != GET_LED {
        return Err(ProtocolError::WrongReply {
            expected: GET_LED,
            got: r[0],
        });
    }
    let effect = r[1];
    if effect > 25 {
        return Err(ProtocolError::BadData(format!("lighting effect {effect}")));
    }
    let raw_rgb = [r[5], r[6], r[7]];
    let rgb = if raw_rgb == [0xFA, 0xFF, 0xFA] {
        [0xFF, 0xFF, 0xFF]
    } else {
        raw_rgb
    };
    Ok(Lighting {
        effect,
        speed: 4u8.saturating_sub(r[2]).min(4),
        bright: r[3].min(4),
        // Verified on KB900L (3151:502D) & x68-control: lower nibble 8 = Rainbow, 7 = Fixed solid RGB.
        rainbow: (r[4] & 0x0F) == 8,
        option: r[4] >> 4,
        rgb,
    })
}

pub fn write_light<T: Transport>(t: &mut T, light: &Lighting) -> Result<()> {
    let l = light.normalized();
    if l.effect == EFFECT_CUSTOM {
        return write_custom_light(t, &l);
    }
    let mut b = [0u8; REPORT_LEN];
    b[0] = SET_LED;
    b[1] = l.effect;
    b[2] = 4u8.saturating_sub(l.speed).min(4);
    b[3] = l.bright;
    b[4] = (l.option << 4) | if l.rainbow { 8 } else { 7 };
    let hw_rgb = if l.rgb == [0xFF, 0xFF, 0xFF] {
        [0xFA, 0xFF, 0xFA]
    } else {
        l.rgb
    };
    b[5..8].copy_from_slice(&hw_rgb);
    b[8] = checksum8(&b);
    send_frame(t, b, 100)
}

/// x68's custom picture mode: effect 13, no colour-mode bits, checksum at byte 8.
pub fn write_custom_light<T: Transport>(t: &mut T, light: &Lighting) -> Result<()> {
    write_custom_light_paced(t, light, 200)
}

pub fn write_custom_light_paced<T: Transport>(
    t: &mut T,
    light: &Lighting,
    delay_ms: u64,
) -> Result<()> {
    let l = light.normalized();
    let mut b = [0u8; REPORT_LEN];
    b[0] = SET_LED;
    b[1] = EFFECT_CUSTOM;
    b[2] = 4u8.saturating_sub(l.speed).min(4);
    b[3] = l.bright;
    b[4] = 0;
    b[5..8].copy_from_slice(&[0, 200, 200]);
    b[8] = checksum8(&b);
    send_frame(t, b, delay_ms)
}

pub fn read_colors<T: Transport>(t: &mut T) -> Result<Vec<[u8; 3]>> {
    let mut out = Vec::with_capacity(6 * REPORT_LEN);
    for page in 0..6u8 {
        let r = xfer(t, &[GET_PIC, 0, 255, page], 8)?;
        out.extend_from_slice(&r);
    }
    if out.len() < MATRIX * 3 {
        return Err(ProtocolError::BadData("colour read was short".into()));
    }
    Ok(out
        .chunks_exact(3)
        .take(MATRIX)
        .map(|c| [c[0], c[1], c[2]])
        .collect())
}

pub fn write_colors<T: Transport>(t: &mut T, colors: &[[u8; 3]]) -> Result<()> {
    write_colors_with_timing(t, colors, 30, 300)
}

pub fn write_colors_with_timing<T: Transport>(
    t: &mut T,
    colors: &[[u8; 3]],
    page_delay_ms: u64,
    settle_ms: u64,
) -> Result<()> {
    if colors.len() < MATRIX {
        return Err(ProtocolError::BadData(format!(
            "colour table has {} entries, expected {MATRIX}",
            colors.len()
        )));
    }
    let mut data = Vec::with_capacity(MATRIX * 3);
    for c in colors.iter().take(MATRIX) {
        data.extend_from_slice(c);
    }
    let pages: Vec<&[u8]> = data.chunks(TABLE_CHUNK).collect();
    for (page, chunk) in pages.iter().enumerate() {
        let last = if page + 1 == pages.len() { 1 } else { 0 };
        let header = pack(&[
            SET_PIC,
            0,
            255,
            page as u8,
            chunk.len() as u8,
            last,
        ]);
        let mut frame = [0u8; REPORT_LEN];
        frame[..8].copy_from_slice(&header[..8]);
        frame[8..8 + chunk.len()].copy_from_slice(chunk);
        send_frame(t, frame, page_delay_ms)?;
    }
    if settle_ms > 0 {
        t.sleep_ms(settle_ms);
    }
    Ok(())
}

pub fn read_rate<T: Transport>(t: &mut T) -> Result<Option<u32>> {
    let r = xfer(t, &[GET_REPORT], 10)?;
    if r[0] == GET_REPORT {
        let idx = r[2] as usize;
        if idx < POLL_RATES.len() {
            return Ok(Some(POLL_RATES[idx]));
        }
    }
    Ok(None)
}

pub fn write_rate<T: Transport>(t: &mut T, rate: u32) -> Result<()> {
    let idx = POLL_RATES
        .iter()
        .position(|r| *r == rate)
        .ok_or_else(|| ProtocolError::Unsupported(format!("unsupported polling rate {rate} Hz")))?;
    let frame = pack(&[SET_REPORT, 0, idx as u8]);
    // The keyboard may re-enumerate after this command.
    send_frame(t, frame, 700)
}

pub fn set_profile<T: Transport>(t: &mut T, profile: u8) -> Result<()> {
    if profile > 3 {
        return Err(ProtocolError::Unsupported("profile must be 0–3".into()));
    }
    let frame = pack(&[SET_PROFILE, profile]);
    send_frame(t, frame, 800)
}

pub fn read_live<T: Transport>(t: &mut T) -> Result<[u16; MATRIX]> {
    let mut out = Vec::with_capacity(5 * REPORT_LEN);
    for page in 0..5u8 {
        let r = xfer(t, &[GET_MULTI, OP_LIVE, 1, page], 1)?;
        out.extend_from_slice(&r);
    }
    let vals = decode_u16(&out);
    if vals.len() < MATRIX {
        return Err(ProtocolError::BadData("live frame was short".into()));
    }
    let mut table = [0u16; MATRIX];
    table.copy_from_slice(&vals[..MATRIX]);
    if table.iter().any(|v| *v > 400) {
        return Err(ProtocolError::BadData(
            "live frame mixed with another reply (value > 4.00 mm)".into(),
        ));
    }
    Ok(table)
}

pub fn read_snapshot<T: Transport>(
    t: &mut T,
    valid_indices: &[u8],
    model: &str,
) -> Result<KbSnapshot> {
    let mut snapshot = KbSnapshot::new();
    snapshot.model = model.to_string();
    snapshot.time = crate::config::timestamp_display();
    let version = read_version(t)?;
    snapshot.device_id = version.device_id;
    snapshot.firmware = version.firmware_string();
    snapshot.profile = read_profile(t)?;

    let act = read_table_u16(t, OP_ACT, valid_indices)?;
    let rel = read_table_u16(t, OP_REL, valid_indices)?;
    let rtp = read_table_u16(t, OP_RT_PRESS, valid_indices)?;
    let rtl = read_table_u16(t, OP_RT_LIFT, valid_indices)?;
    let dead = read_table_u16(t, OP_DEAD, valid_indices)?;
    let mode = read_table_u8(t, OP_MODE, valid_indices)?;
    snapshot.tables = TablesSnapshot {
        actuation: act.to_vec(),
        release: rel.to_vec(),
        rt_press: rtp.to_vec(),
        rt_lift: rtl.to_vec(),
        dead: dead.to_vec(),
        mode: mode.to_vec(),
    };
    snapshot.keymap = read_keymatrix(t, snapshot.profile)?;
    snapshot.fn_layer = read_fn_layer(t)?;
    let mut macros = Vec::with_capacity(MACRO_SLOTS);
    for slot in 0..MACRO_SLOTS as u8 {
        macros.push(read_macro(t, slot)?);
    }
    snapshot.macros = macros;
    snapshot.light = read_light(t)?;
    snapshot.rate = read_rate(t)?;
    snapshot.colors = read_colors(t)?;
    snapshot.validate().map_err(ProtocolError::BadData)?;
    Ok(snapshot)
}

/// Read the table values needed by safety checks without reading everything.
pub fn read_performance<T: Transport>(
    t: &mut T,
    valid_indices: &[u8],
) -> Result<crate::config::profile::Performance> {
    let act = read_table_u16(t, OP_ACT, valid_indices)?;
    let rel = read_table_u16(t, OP_REL, valid_indices)?;
    let rtp = read_table_u16(t, OP_RT_PRESS, valid_indices)?;
    let rtl = read_table_u16(t, OP_RT_LIFT, valid_indices)?;
    let dead = read_table_u16(t, OP_DEAD, valid_indices)?;
    let mode = read_table_u8(t, OP_MODE, valid_indices)?;
    Ok(crate::config::profile::Performance {
        actuation: act.to_vec(),
        release: rel.to_vec(),
        rt_press: rtp.to_vec(),
        rt_lift: rtl.to_vec(),
        dead: dead.to_vec(),
        mode: mode.to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Mock {
        dry: bool,
    }

    impl Transport for Mock {
        fn send_payload(&mut self, _payload: &Frame, _mutating: bool) -> Result<()> {
            Ok(())
        }
        fn recv_payload(&mut self) -> Result<Frame> {
            Err(ProtocolError::BadData("mock has no replies".into()))
        }
        fn sleep_ms(&mut self, _ms: u64) {}
        fn is_dry_run(&self) -> bool {
            self.dry
        }
    }

    #[test]
    fn pack_checksum_matches_reference() {
        let f = pack(&[GET_USB_VERSION]);
        assert_eq!(f[0], 0x8F);
        assert_eq!(f[7], 255 - 0x8F);
        assert_eq!(
            f[0..7].iter().map(|v| *v as u16).sum::<u16>() % 256 + f[7] as u16,
            255
        );
    }

    #[test]
    fn bit8_checksum_is_over_eight_bytes() {
        let mut b = [0u8; REPORT_LEN];
        b[0] = SET_LED;
        b[1] = 1;
        b[2] = 2;
        b[3] = 4;
        b[4] = 7;
        b[5] = 1;
        b[6] = 2;
        b[7] = 3;
        b[8] = checksum8(&b);
        assert_eq!(
            (b[0..8].iter().map(|v| *v as u16).sum::<u16>() + b[8] as u16) % 256,
            255
        );
    }

    #[test]
    fn macro_short_and_long_roundtrip() {
        let def = MacroDef {
            name: "test".into(),
            repeat: 2,
            events: vec![
                MacroEvent {
                    hid: 4,
                    down: true,
                    delay_ms: 10,
                },
                MacroEvent {
                    hid: 4,
                    down: false,
                    delay_ms: 200,
                },
                MacroEvent {
                    hid: 240,
                    down: true,
                    delay_ms: 5,
                },
                MacroEvent {
                    hid: 240,
                    down: false,
                    delay_ms: 300,
                },
            ],
            play: PlayMode::Once,
            humanize: 0,
            enabled: false,
            slot: None,
            trigger: None,
        };
        let bytes = encode_macro(&def).unwrap();
        assert_eq!(bytes.len(), 2 + 2 + 4 + 2 + 4);
        let back = decode_macro(&bytes, Some(0));
        assert_eq!(back.repeat, 2);
        assert_eq!(back.events, def.events);
    }

    #[test]
    fn macro_decode_stops_on_end_marker() {
        let mut buf = vec![1, 0, 4, 0x81, 0, 0, 0, 0];
        buf[4] = 0;
        let def = decode_macro(&buf, None);
        assert_eq!(def.events.len(), 1);
    }

    #[test]
    fn table_ranges_match_reference() {
        assert_eq!(sane_range(OP_ACT), (10, 350));
        assert_eq!(sane_range(OP_REL), (1, 350));
        assert_eq!(sane_range(OP_RT_PRESS), (0, 350));
        assert_eq!(sane_range(OP_RT_LIFT), (0, 350));
        assert_eq!(sane_range(OP_DEAD), (0, 200));
    }

    #[test]
    fn mock_dry_run_is_reported() {
        assert!(!Mock { dry: false }.is_dry_run());
        assert!(Mock { dry: true }.is_dry_run());
    }

    #[test]
    fn encode_rejects_oversized_macro() {
        let mut def = MacroDef::default();
        def.events = vec![
            MacroEvent {
                hid: 4,
                down: true,
                delay_ms: 1
            };
            130
        ];
        assert!(encode_macro(&def).is_err());
    }

    #[test]
    fn write_light_color_mode_bits_match_rongyuan_capture() {
        struct Capture(Vec<Frame>);
        impl Transport for Capture {
            fn send_payload(&mut self, payload: &Frame, _m: bool) -> Result<()> {
                self.0.push(*payload);
                Ok(())
            }
            fn recv_payload(&mut self) -> Result<Frame> {
                Ok([0u8; REPORT_LEN])
            }
            fn sleep_ms(&mut self, _ms: u64) {}
            fn is_dry_run(&self) -> bool {
                false
            }
        }
        let mut cap = Capture(Vec::new());
        let fixed = Lighting {
            effect: 17,
            speed: 3,
            bright: 4,
            rainbow: false,
            option: 0,
            rgb: [16, 255, 96],
        };
        write_light(&mut cap, &fixed).unwrap();
        assert_eq!(cap.0[0][4] & 0x0F, 7);
        assert_eq!(&cap.0[0][5..8], &[16, 255, 96]);

        let rainbow = Lighting {
            rainbow: true,
            rgb: [255, 255, 255],
            ..fixed
        };
        write_light(&mut cap, &rainbow).unwrap();
        assert_eq!(cap.0[1][4] & 0x0F, 8);
        assert_eq!(&cap.0[1][5..8], &[0xFA, 0xFF, 0xFA]);
    }
}
