//! Passive read-only HID++ 2.0 battery monitor for Logitech Lightspeed
//! receiver (`VID 0x046D`, `PID 0xC54D` — e.g. Superlight 2 DEX).
//!
//! Performs zero configuration writes and never blocks the UI thread.

use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use hidapi::HidApi;

pub const LOGITECH_VID: u16 = 0x046D;
pub const LIGHTSPEED_DEX_PID: u16 = 0xC54D;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DexBatteryStatus {
    pub percent: u8,
    pub charging: bool,
    pub device_name: String,
    pub at: Instant,
}

pub struct PeripheralMonitor {
    rx: Receiver<Option<DexBatteryStatus>>,
    latest: Option<DexBatteryStatus>,
}

impl PeripheralMonitor {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::sync_channel::<Option<DexBatteryStatus>>(2);
        std::thread::Builder::new()
            .name("kb900l-dex-batt".into())
            .spawn(move || loop {
                let status = query_logitech_dex_battery();
                let _ = tx.try_send(status);
                std::thread::sleep(Duration::from_secs(25));
            })
            .ok();
        Self { rx, latest: None }
    }

    pub fn poll(&mut self) -> Option<&DexBatteryStatus> {
        while let Ok(item) = self.rx.try_recv() {
            self.latest = item;
        }
        self.latest.as_ref()
    }
}

/// Read-only HID++ 2.0 short/long report probe on vendor usage page `0xFF00`.
pub fn query_logitech_dex_battery() -> Option<DexBatteryStatus> {
    let api = HidApi::new().ok()?;
    let candidates: Vec<_> = api
        .device_list()
        .filter(|d| {
            d.vendor_id() == LOGITECH_VID
                && d.product_id() == LIGHTSPEED_DEX_PID
                && d.usage_page() >= 0xFF00
        })
        .collect();

    if candidates.is_empty() {
        return None;
    }

    for info in candidates {
        let Ok(dev) = api.open_path(info.path()) else {
            continue;
        };
        let _ = dev.set_blocking_mode(false);
        for dev_idx in [0x01u8, 0x02, 0xFF] {
            // 1) Resolve Unified Battery (0x1004) or Battery Level Status (0x1000) via IRoot (0x0000 fn 0)
            for feat_id in [0x1004u16, 0x1000u16] {
                let mut q_root = [0u8; 7];
                q_root[0] = 0x10;
                q_root[1] = dev_idx;
                q_root[2] = 0x00;
                q_root[3] = 0x0A; // getFeature(featureID) + sw_id 0x0A
                q_root[4] = (feat_id >> 8) as u8;
                q_root[5] = (feat_id & 0xFF) as u8;
                if dev.write(&q_root).is_err() {
                    continue;
                }
                let Some(resp) = read_hidpp_reply(&dev, dev_idx, 0x00) else {
                    continue;
                };
                let feat_idx = resp[4];
                if feat_idx == 0 {
                    continue;
                }

                // 2) Query battery status: 0x1004 fn 1 (get_status) or 0x1000 fn 0
                let func = if feat_id == 0x1004 { 0x1A } else { 0x0A };
                let mut q_batt = [0u8; 7];
                q_batt[0] = 0x10;
                q_batt[1] = dev_idx;
                q_batt[2] = feat_idx;
                q_batt[3] = func;
                if dev.write(&q_batt).is_err() {
                    continue;
                }
                let Some(bres) = read_hidpp_reply(&dev, dev_idx, feat_idx) else {
                    continue;
                };
                if feat_id == 0x1004 {
                    let pct = bres[4].min(100);
                    let charging = matches!(bres[6], 1..=4);
                    if pct > 0 || bres[5] > 0 {
                        return Some(DexBatteryStatus {
                            percent: pct,
                            charging,
                            device_name: "Superlight 2 DEX".into(),
                            at: Instant::now(),
                        });
                    }
                } else {
                    let pct = bres[4].min(100);
                    let charging = bres[6] != 0;
                    if pct > 0 {
                        return Some(DexBatteryStatus {
                            percent: pct,
                            charging,
                            device_name: "Superlight 2 DEX".into(),
                            at: Instant::now(),
                        });
                    }
                }
            }
        }
    }
    None
}

fn read_hidpp_reply(dev: &hidapi::HidDevice, dev_idx: u8, feat_idx: u8) -> Option<[u8; 20]> {
    let deadline = Instant::now() + Duration::from_millis(80);
    let mut buf = [0u8; 20];
    while Instant::now() < deadline {
        if let Ok(n) = dev.read_timeout(&mut buf, 15) {
            if n >= 7 && (buf[0] == 0x10 || buf[0] == 0x11) && buf[1] == dev_idx && buf[2] == feat_idx {
                return Some(buf);
            }
        }
    }
    None
}
