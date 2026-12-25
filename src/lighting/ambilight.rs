//! Screen / Monitor Ambilight Color Sync mapped onto KB900L's 67-key (15x5) matrix.
//!
//! Uses low-CPU 15x5 screen downsampling (GDI `StretchBlt` / DXGI-compatible desktop capture)
//! and automatically pauses when `cs2.exe`, `KnightOnLine.exe`, or Tachyon Mode is active.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::config::profile::GameProfile;
use crate::config::{Keymap, MATRIX_SIZE};

pub fn should_pause_ambilight(
    tachyon_enabled: bool,
    profile: Option<&GameProfile>,
    foreground_exe: &str,
) -> Option<&'static str> {
    if tachyon_enabled {
        return Some("Tachyon Modu aktif");
    }
    let fg = foreground_exe.to_ascii_lowercase();
    if fg.contains("cs2.exe") || fg.contains("knightonline") {
        return Some("Rekabetçi oyun aktif (CS2 / KO)");
    }
    if let Some(p) = profile {
        let name = p.name.to_ascii_lowercase();
        let exe = p.exe.to_ascii_lowercase();
        if name.contains("cs2")
            || name.contains("knight online")
            || exe.contains("cs2.exe")
            || exe.contains("knightonline")
        {
            return Some("CS2 / KO profilinde otomatik duraklatıldı");
        }
    }
    None
}

pub struct AmbilightEngine {
    enabled: Arc<Mutex<bool>>,
    latest: Arc<Mutex<Vec<[u8; 3]>>>,
    stop: Arc<Mutex<bool>>,
}

impl AmbilightEngine {
    pub fn spawn() -> Self {
        let enabled = Arc::new(Mutex::new(false));
        let latest = Arc::new(Mutex::new(vec![[0, 0, 0]; 15 * 5]));
        let stop = Arc::new(Mutex::new(false));

        let en_t = enabled.clone();
        let lat_t = latest.clone();
        let stop_t = stop.clone();

        std::thread::Builder::new()
            .name("tahakey-ambilight".into())
            .spawn(move || {
                loop {
                    if stop_t.lock().map(|g| *g).unwrap_or(true) {
                        break;
                    }
                    let on = en_t.lock().map(|g| *g).unwrap_or(false);
                    if !on {
                        std::thread::sleep(Duration::from_millis(120));
                        continue;
                    }
                    let started = Instant::now();
                    if let Some(grid) = capture_screen_15x5() {
                        if let Ok(mut g) = lat_t.lock() {
                            *g = grid;
                        }
                    }
                    let wait = Duration::from_millis(65).saturating_sub(started.elapsed());
                    if !wait.is_zero() {
                        std::thread::sleep(wait);
                    }
                }
            })
            .ok();

        Self {
            enabled,
            latest,
            stop,
        }
    }

    pub fn set_enabled(&self, on: bool) {
        if let Ok(mut g) = self.enabled.lock() {
            *g = on;
        }
    }

    pub fn sample_colors(&self, keymap: &Keymap, gain: f32) -> Vec<[u8; 3]> {
        let grid = self
            .latest
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| vec![[0, 0, 0]; 15 * 5]);
        map_grid_to_kb900l(&grid, keymap, gain)
    }
}

impl Drop for AmbilightEngine {
    fn drop(&mut self) {
        if let Ok(mut g) = self.stop.lock() {
            *g = true;
        }
    }
}

pub fn map_grid_to_kb900l(grid: &[[u8; 3]], keymap: &Keymap, gain: f32) -> Vec<[u8; 3]> {
    let mut out = vec![[0u8; 3]; MATRIX_SIZE];
    if grid.len() < 75 {
        return out;
    }
    let width = keymap.layout_units_wide.max(1.0);
    let max_row = keymap.rows.saturating_sub(1).max(1) as f32;
    let boost = gain.clamp(0.5, 2.5);

    for key in &keymap.keys {
        let Some(idx) = key.idx else { continue };
        if (idx as usize) >= MATRIX_SIZE {
            continue;
        }
        let u = ((key.x + key.w * 0.5) / width).clamp(0.0, 1.0);
        let v = (key.row as f32 / max_row).clamp(0.0, 1.0);
        let col = ((u * 14.0).round() as usize).min(14);
        let row = ((v * 4.0).round() as usize).min(4);
        let [r, g, b] = grid[row * 15 + col];

        // Subtle saturation & brightness boost for vivid keyboard glow
        let avg = (r as f32 + g as f32 + b as f32) / 3.0;
        let sat = 1.35f32;
        let adj = |c: u8| -> u8 {
            let v = (avg + (c as f32 - avg) * sat) * boost;
            v.round().clamp(0.0, 255.0) as u8
        };
        out[idx as usize] = [adj(r), adj(g), adj(b)];
    }
    out
}

#[cfg(windows)]
fn capture_screen_15x5() -> Option<Vec<[u8; 3]>> {
    use std::ffi::c_void;
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: *mut c_void) -> *mut c_void;
        fn ReleaseDC(hwnd: *mut c_void, hdc: *mut c_void) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: *mut c_void) -> *mut c_void;
        fn CreateCompatibleBitmap(hdc: *mut c_void, cx: i32, cy: i32) -> *mut c_void;
        fn SelectObject(hdc: *mut c_void, h: *mut c_void) -> *mut c_void;
        fn SetStretchBltMode(hdc: *mut c_void, mode: i32) -> i32;
        fn StretchBlt(
            hdc_dest: *mut c_void,
            x_dest: i32,
            y_dest: i32,
            w_dest: i32,
            h_dest: i32,
            hdc_src: *mut c_void,
            x_src: i32,
            y_src: i32,
            w_src: i32,
            h_src: i32,
            rop: u32,
        ) -> i32;
        fn GetDIBits(
            hdc: *mut c_void,
            hbm: *mut c_void,
            start: u32,
            c_lines: u32,
            lpv_bits: *mut c_void,
            lpbmi: *mut BitmapInfoHeader,
            usage: u32,
        ) -> i32;
        fn DeleteObject(ho: *mut c_void) -> i32;
        fn DeleteDC(hdc: *mut c_void) -> i32;
    }

    const SRCCOPY: u32 = 0x00CC_0020;
    const HALFTONE: i32 = 4;

    unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        if sw <= 0 || sh <= 0 {
            return None;
        }
        let hdc_screen = GetDC(std::ptr::null_mut());
        if hdc_screen.is_null() {
            return None;
        }
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        if hdc_mem.is_null() {
            ReleaseDC(std::ptr::null_mut(), hdc_screen);
            return None;
        }
        let hbm = CreateCompatibleBitmap(hdc_screen, 15, 5);
        if hbm.is_null() {
            DeleteDC(hdc_mem);
            ReleaseDC(std::ptr::null_mut(), hdc_screen);
            return None;
        }
        let old = SelectObject(hdc_mem, hbm);
        SetStretchBltMode(hdc_mem, HALFTONE);
        let ok = StretchBlt(hdc_mem, 0, 0, 15, 5, hdc_screen, 0, 0, sw, sh, SRCCOPY) != 0;

        let mut bmi = BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: 15,
            bi_height: -5,
            bi_planes: 1,
            bi_bit_count: 32,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels_per_meter: 0,
            bi_y_pels_per_meter: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        };
        let mut pixels = vec![0u8; 15 * 5 * 4];
        let scan = if ok {
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                5,
                pixels.as_mut_ptr() as *mut c_void,
                &mut bmi,
                0,
            )
        } else {
            0
        };

        SelectObject(hdc_mem, old);
        DeleteObject(hbm);
        DeleteDC(hdc_mem);
        ReleaseDC(std::ptr::null_mut(), hdc_screen);

        if scan == 0 {
            return None;
        }
        let mut out = Vec::with_capacity(75);
        for chunk in pixels.chunks_exact(4) {
            out.push([chunk[2], chunk[1], chunk[0]]);
        }
        Some(out)
    }
}

#[cfg(not(windows))]
fn capture_screen_15x5() -> Option<Vec<[u8; 3]>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::profile::builtin_profiles;

    #[test]
    fn ambilight_maps_grid_to_67_keys_and_pauses_in_cs2_or_tachyon() {
        let km: Keymap = serde_json::from_str(include_str!("../../assets/keymap_kb900l.json")).unwrap();
        let grid = vec![[50, 120, 220]; 75];
        let mapped = map_grid_to_kb900l(&grid, &km, 1.0);
        assert_eq!(mapped.len(), MATRIX_SIZE);
        assert_ne!(mapped[1], [0, 0, 0]);
        assert_eq!(mapped[0], [0, 0, 0]); // Ghost slot untouched

        let profiles = builtin_profiles();
        let cs2 = profiles.iter().find(|p| p.name == "CS2").unwrap();
        let ko = profiles.iter().find(|p| p.name.contains("Archer")).unwrap();
        assert!(should_pause_ambilight(true, None, "explorer.exe").is_some());
        assert!(should_pause_ambilight(false, Some(cs2), "cs2.exe").is_some());
        assert!(should_pause_ambilight(false, Some(ko), "KnightOnLine.exe").is_some());
        assert!(should_pause_ambilight(false, None, "rdr2.exe").is_none());
    }
}
