//! Accurate real-time 67-key live preview renderer for every working KB900L (`3151:502D`)
//! hardware lighting effect (`SET_LED` 0..24 + `Per-Key #13`) plus working 67-key Per-Key presets.

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::config::profile::Lighting;
use crate::config::{DynamicRgbMode, Keymap, MATRIX_SIZE};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LightingJsonTheme {
    pub schema_version: u32,
    pub name: String,
    pub effect: u8,
    pub speed: u8,
    pub bright: u8,
    pub rainbow: bool,
    pub rgb: [u8; 3],
    pub colors: Vec<[u8; 3]>,
    pub rgb_mode: DynamicRgbMode,
}

impl Default for LightingJsonTheme {
    fn default() -> Self {
        Self {
            schema_version: 1,
            name: "KB900L Tema".into(),
            effect: 13,
            speed: 2,
            bright: 4,
            rainbow: false,
            rgb: [250, 204, 21],
            colors: vec![[0, 0, 0]; MATRIX_SIZE],
            rgb_mode: DynamicRgbMode::HardwareEffect,
        }
    }
}

pub fn export_theme_json(path: &std::path::Path, theme: &LightingJsonTheme) -> Result<(), String> {
    crate::config::write_json_atomic(path, theme)
}

pub fn import_theme_json_file(path: &std::path::Path) -> Result<LightingJsonTheme, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("JSON tema dosyası okunamadı ({}): {e}", path.display()))?;
    let mut theme: LightingJsonTheme =
        serde_json::from_str(&raw).map_err(|e| format!("Geçersiz JSON tema dosyası: {e}"))?;
    if theme.colors.len() < MATRIX_SIZE {
        theme.colors.resize(MATRIX_SIZE, [0, 0, 0]);
    } else if theme.colors.len() > MATRIX_SIZE {
        theme.colors.truncate(MATRIX_SIZE);
    }
    theme.effect = theme.effect.min(25);
    theme.bright = theme.bright.min(4);
    theme.speed = theme.speed.min(4);
    Ok(theme)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerKeyPreset {
    FpsWasdPro,
    KnightOnlineArcher,
    KnightOnlinePriest,
    KarusCrimson,
    ElMoradIce,
    CyberpunkGradient,
    WootilityAmber,
    DevProductivity,
    SunsetGlow,
    FullSpectrum,
}

impl PerKeyPreset {
    pub const ALL: [Self; 10] = [
        Self::FpsWasdPro,
        Self::KnightOnlineArcher,
        Self::KnightOnlinePriest,
        Self::KarusCrimson,
        Self::ElMoradIce,
        Self::CyberpunkGradient,
        Self::WootilityAmber,
        Self::DevProductivity,
        Self::SunsetGlow,
        Self::FullSpectrum,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::FpsWasdPro => "FPS WASD Pro",
            Self::KnightOnlineArcher => "KO Archer Bar",
            Self::KnightOnlinePriest => "KO CC Priest",
            Self::KarusCrimson => "Karus Kızıl",
            Self::ElMoradIce => "El Morad Buz",
            Self::CyberpunkGradient => "Cyberpunk Neon",
            Self::WootilityAmber => "Wootility Amber",
            Self::DevProductivity => "Geliştirici / Kod",
            Self::SunsetGlow => "Gün Batımı",
            Self::FullSpectrum => "Spektrum Matris",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::FpsWasdPro => "CS2/FPS için WASD sarı, 1-5 silah sırası camgöbeği, Space/Shift/Ctrl beyaz vurgulu.",
            Self::KnightOnlineArcher => "3-4-7-8 kombo/pot altın sarı, 1-2-9 R/Skill mor, WASD/Z/R camgöbeği, Chat tuşları sönük.",
            Self::KnightOnlinePriest => "1-8 Heal/Cure/Buff buz mavisi, WASD zümrüt yeşili, yanlış basım tuşları kısık.",
            Self::KarusCrimson => "Kızıl zemin üzerinde orta tuşlara doğru kor turuncu ve altın Karus geçişi.",
            Self::ElMoradIce => "Kraliyet mavisi zemin üzerinde buz mavisi ve altın El Morad 67-tuş düzeni.",
            Self::CyberpunkGradient => "Soldan sağa mor → camgöbeği → neon pembe çift eksenli pürüzsüz gradyan.",
            Self::WootilityAmber => "Wootility v5 koyu zemin ruhu: WASD/Enter/Esc/Oklar parlak amber, harfler sıcak kehribar.",
            Self::DevProductivity => "Yazılım & tarayıcı: yön okları + Shift/Ctrl/Alt + Backspace/Del vurgulu.",
            Self::SunsetGlow => "Üstten aşağı sıcak altın sarı → mercan turuncusu → derin yakut kızılı geçişi.",
            Self::FullSpectrum => "67 tuş boyunca soldan sağa tam HSV gökkuşağı spektrumu.",
        }
    }
}

pub fn build_per_key_preset(preset: PerKeyPreset, keymap: &Keymap) -> Vec<[u8; 3]> {
    let mut out = vec![[0u8; 3]; MATRIX_SIZE];
    let max_x = keymap.layout_units_wide.max(1.0);
    let max_r = keymap.rows.saturating_sub(1).max(1) as f32;

    for key in &keymap.keys {
        let Some(idx) = key.idx else { continue };
        let i = idx as usize;
        if i >= MATRIX_SIZE {
            continue;
        }
        let nx = (key.x / max_x).clamp(0.0, 1.0);
        let ny = (key.row as f32 / max_r).clamp(0.0, 1.0);

        out[i] = match preset {
            PerKeyPreset::FpsWasdPro => {
                if matches!(idx, 14 | 9 | 15 | 21) {
                    [250, 204, 21] // WASD
                } else if matches!(idx, 7 | 13 | 19 | 25 | 31) {
                    [56, 189, 248] // 1..5
                } else if matches!(idx, 4 | 5 | 41 | 20 | 26) {
                    [243, 244, 246] // Shift, Ctrl, Space, E, R
                } else {
                    [24, 34, 52]
                }
            }
            PerKeyPreset::KnightOnlineArcher => {
                if matches!(idx, 19 | 25 | 43 | 49) {
                    [250, 204, 21] // 3,4,7,8 Combo & Pot
                } else if matches!(idx, 7 | 13 | 55) {
                    [168, 85, 247] // 1,2,9 R/Skill/MP
                } else if matches!(idx, 31 | 37 | 16 | 26 | 14 | 9 | 15 | 21) {
                    [56, 189, 248] // 5,6,Z,R + WASD
                } else if matches!(idx, 1 | 2 | 3 | 17 | 39 | 81) {
                    [80, 22, 22] // Esc/Tab/Caps/Win/H/Enter anti-fatfinger warning dim
                } else {
                    [20, 28, 42]
                }
            }
            PerKeyPreset::KnightOnlinePriest => {
                if matches!(idx, 7 | 13 | 19 | 25 | 31 | 37 | 43 | 49) {
                    [56, 189, 248] // 1..8 Heal/Cure/Buff
                } else if matches!(idx, 14 | 9 | 15 | 21) {
                    [34, 197, 94] // WASD
                } else if matches!(idx, 20 | 26 | 16) {
                    [250, 204, 21] // E, R, Z target
                } else {
                    [22, 28, 44]
                }
            }
            PerKeyPreset::KarusCrimson => {
                let d = ((nx - 0.5).abs() * 1.4).clamp(0.0, 1.0);
                lerp_rgb([250, 175, 25], [160, 16, 26], d)
            }
            PerKeyPreset::ElMoradIce => {
                let t = (nx * 0.65 + ny * 0.35).clamp(0.0, 1.0);
                lerp3([56, 189, 248], [250, 204, 21], [24, 58, 128], t)
            }
            PerKeyPreset::CyberpunkGradient => {
                let t = (nx * 0.75 + ny * 0.25).clamp(0.0, 1.0);
                lerp3([168, 85, 247], [56, 189, 248], [236, 72, 153], t)
            }
            PerKeyPreset::WootilityAmber => {
                if matches!(idx, 1 | 14 | 9 | 15 | 21 | 81 | 77 | 82 | 83 | 89 | 41) {
                    [250, 204, 21]
                } else {
                    [92, 66, 12]
                }
            }
            PerKeyPreset::DevProductivity => {
                if matches!(idx, 77 | 82 | 83 | 89 | 85 | 86 | 87 | 88) {
                    [34, 197, 94] // Nav & Arrows
                } else if matches!(idx, 4 | 5 | 23 | 76 | 79 | 81 | 71) {
                    [56, 189, 248] // Modifiers / BS / Enter / Fn
                } else {
                    [28, 36, 48]
                }
            }
            PerKeyPreset::SunsetGlow => {
                lerp3([250, 204, 21], [249, 115, 22], [159, 18, 57], ny)
            }
            PerKeyPreset::FullSpectrum => hsv_to_rgb((nx * 320.0 + ny * 28.0) % 360.0, 0.92, 1.0),
        };
    }
    out
}

/// Computes a smooth real-time 67-key preview frame into an existing buffer so
/// 30 FPS lighting animation makes zero heap allocations per frame.
#[cfg(test)]
pub fn render_hardware_preview(
    keymap: &Keymap,
    light: &Lighting,
    per_key_colors: &[[u8; 3]],
    reactive_levels: &[f32],
    ripples: &[(f32, f32, Instant)],
    time_secs: f32,
    brightness_pct: u8,
) -> Vec<[u8; 3]> {
    let mut out = vec![[0u8; 3]; MATRIX_SIZE];
    render_hardware_preview_into(
        keymap,
        light,
        per_key_colors,
        reactive_levels,
        ripples,
        time_secs,
        brightness_pct,
        &mut out,
    );
    out
}

#[allow(clippy::too_many_arguments)]
pub fn render_hardware_preview_into(
    keymap: &Keymap,
    light: &Lighting,
    per_key_colors: &[[u8; 3]],
    reactive_levels: &[f32],
    ripples: &[(f32, f32, Instant)],
    time_secs: f32,
    brightness_pct: u8,
    out: &mut Vec<[u8; 3]>,
) {
    out.resize(MATRIX_SIZE, [0u8; 3]);
    out.fill([0u8; 3]);
    let br = if light.effect == 0 || brightness_pct == 0 || light.bright == 0 {
        0.0
    } else if light.effect == 13 {
        brightness_pct.min(100) as f32 / 100.0
    } else {
        (light.bright.min(4) as f32 / 4.0) * (brightness_pct.min(100) as f32 / 100.0)
    };
    if br <= 0.001 {
        return;
    }

    let speed_mult = 0.55 + (light.speed.min(4) as f32) * 0.55;
    let t = time_secs * speed_mult;
    let width = keymap.layout_units_wide.max(1.0);
    let max_row = keymap.rows.saturating_sub(1).max(1) as f32;
    let cx = width * 0.5;
    let cy = max_row * 0.5;
    let base_rgb = light.rgb;
    let (_, base_sat, _) = rgb_to_hsv(base_rgb);
    let fixed_sat = base_sat.max(0.75);

    for (order_pos, key) in keymap.keys.iter().enumerate() {
        let Some(idx) = key.idx else { continue };
        let i = idx as usize;
        if i >= MATRIX_SIZE {
            continue;
        }

        let nx = (key.x / width).clamp(0.0, 1.0);
        let ny = (key.row as f32 / max_row).clamp(0.0, 1.0);

        let pick_col = |hue_deg: f32, level: f32| -> [u8; 3] {
            let lv = level.clamp(0.0, 1.0);
            if light.rainbow {
                hsv_to_rgb(hue_deg.rem_euclid(360.0), 0.92, lv)
            } else {
                [
                    (base_rgb[0] as f32 * lv).round() as u8,
                    (base_rgb[1] as f32 * lv).round() as u8,
                    (base_rgb[2] as f32 * lv).round() as u8,
                ]
            }
        };

        let raw = match light.effect {
            0 => [0, 0, 0],
            13 => per_key_colors.get(i).copied().unwrap_or([250, 204, 21]),
            1 => {
                // Always on (rainbow shows full static spectrum, fixed shows uniform RGB)
                pick_col(nx * 300.0 + ny * 35.0, 1.0)
            }
            2 => {
                // Breathing
                let pulse = 0.12 + 0.88 * (0.5 + 0.5 * (t * 2.1).sin());
                pick_col(t * 28.0 + nx * 90.0, pulse)
            }
            3 => {
                // Neon full-board smooth spectrum shift
                let hue = (t * 70.0) % 360.0;
                hsv_to_rgb(hue, if light.rainbow { 0.95 } else { fixed_sat }, 0.96)
            }
            4 => {
                // Wave with 4 directions (0=Right, 1=Left, 2=Down, 3=Up)
                let phase = match light.option & 3 {
                    1 => nx * 360.0 + t * 150.0,       // Left
                    2 => ny * 360.0 - t * 150.0,       // Down
                    3 => ny * 360.0 + t * 150.0,       // Up
                    _ => nx * 360.0 - t * 150.0,       // Right
                };
                if light.rainbow {
                    hsv_to_rgb(phase, 0.95, 1.0)
                } else {
                    let wave_lvl = 0.18 + 0.82 * (0.5 + 0.5 * (phase.to_radians()).sin());
                    pick_col(0.0, wave_lvl)
                }
            }
            5 => {
                // Ripple (keypress ring waves + subtle ambient fallback from active ripples)
                let mut amp = reactive_levels.get(i).copied().unwrap_or(0.0) * 0.5;
                let mut best_age = 0.0_f32;
                for &(rx, ry, rt) in ripples {
                    let age = rt.elapsed().as_secs_f32();
                    let wave_r = age * (7.5 + speed_mult * 3.5);
                    let dist = ((key.x - rx).powi(2) + (key.row as f32 - ry).powi(2)).sqrt();
                    if (dist - wave_r).abs() < 1.55 {
                        let a = (1.0 - age * 0.95).clamp(0.0, 1.0);
                        if a > amp {
                            amp = a;
                            best_age = age;
                        }
                    }
                }
                if amp <= 0.02 {
                    // Keep faint idle ring preview so user sees active ripple even before pressing
                    let idle_r = (t * 3.2) % 10.0;
                    let dist = ((key.x - cx).powi(2) + (key.row as f32 - cy).powi(2)).sqrt();
                    let ring = (1.0 - ((dist - idle_r).abs() / 1.8)).clamp(0.0, 1.0);
                    pick_col(dist * 32.0 + t * 80.0, 0.06 + 0.45 * ring)
                } else {
                    pick_col(best_age * 240.0 + nx * 120.0, amp)
                }
            }
            6 => {
                // Raindrop (random sparkling points across keys)
                let seed = (i as f32 * 13.73 + (t * 2.2).floor() * 7.31).sin() * 43758.545;
                let frac = seed.fract().abs();
                let sub = (t * 2.2).fract();
                let spark = if frac > 0.76 { (1.0 - sub).powf(1.4) } else { 0.08 };
                pick_col(frac * 360.0 + t * 50.0, spark)
            }
            7 => {
                // Snake (0=Zigzag, 1=Return)
                let head = if (light.option & 1) == 1 {
                    let p = (t * 0.35) % 2.0;
                    if p <= 1.0 { p } else { 2.0 - p }
                } else {
                    (t * 0.45).fract()
                };
                let pos = if (light.option & 1) == 0 && key.row % 2 == 1 {
                    order_pos as f32 / 67.0
                } else {
                    (key.row as f32 * 15.0 + if key.row % 2 == 1 { 14.0 - key.x } else { key.x }) / 75.0
                };
                let mut dist = (pos - head).abs();
                if dist > 0.5 && (light.option & 1) == 0 {
                    dist = 1.0 - dist;
                }
                let lvl = (1.0 - dist * 5.2).clamp(0.08, 1.0);
                pick_col(pos * 300.0 + t * 90.0, lvl)
            }
            8 | 19 => {
                // Light on press (8) / Fade on press (19)
                let r_lvl = reactive_levels.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
                let idle = 0.06;
                let lvl = if light.effect == 8 {
                    if r_lvl > 0.4 { 1.0 } else { idle }
                } else {
                    idle + 0.94 * r_lvl
                };
                pick_col(nx * 240.0 + t * 60.0, lvl)
            }
            9 => {
                // Converge (sides meet in center)
                let dist_center = ((nx - 0.5).abs() * 2.0).clamp(0.0, 1.0);
                let front = 1.0 - (t * 0.75).fract();
                let band = (1.0 - (dist_center - front).abs() * 3.8).clamp(0.10, 1.0);
                pick_col(dist_center * 220.0 + t * 110.0, band)
            }
            10 => {
                // Sine wave
                let wave_y = 0.5 + 0.42 * (nx * std::f32::consts::TAU - t * 3.2).sin();
                let band = (1.0 - (ny - wave_y).abs() * 2.6).clamp(0.12, 1.0);
                pick_col(nx * 260.0 - t * 90.0, band)
            }
            11 => {
                // Kaleidoscope (0=Outward, 1=Inward)
                let dist = ((key.x - cx).powi(2) + (key.row as f32 - cy).powi(2)).sqrt() / 8.0;
                let sign = if (light.option & 1) == 1 { 1.0 } else { -1.0 };
                let phase = dist * 340.0 + sign * t * 160.0;
                if light.rainbow {
                    hsv_to_rgb(phase, 0.95, 1.0)
                } else {
                    let lv = 0.16 + 0.84 * (0.5 + 0.5 * phase.to_radians().sin());
                    pick_col(0.0, lv)
                }
            }
            12 => {
                // Line wave (0=Right, 1=Left)
                let dir = if (light.option & 1) == 1 { 1.0 } else { -1.0 };
                let front = (nx + dir * (t * 0.65)).rem_euclid(1.0);
                let lvl = (1.0 - (front - 0.5).abs() * 4.2).clamp(0.12, 1.0);
                pick_col(nx * 240.0 + ny * 60.0 + t * 90.0, lvl)
            }
            14 => {
                // Laser (horizontal row beams triggered on keypress, plus subtle row scan idle)
                let mut beam = reactive_levels.get(i).copied().unwrap_or(0.0) * 0.6;
                for &(rx, ry, rt) in ripples {
                    let age = rt.elapsed().as_secs_f32();
                    if (key.row as f32 - ry).abs() < 0.6 {
                        let d = (key.x - rx).abs();
                        let front = age * (14.0 + speed_mult * 6.0);
                        if (d - front).abs() < 2.2 {
                            beam = beam.max((1.0 - age * 1.1).clamp(0.0, 1.0));
                        }
                    }
                }
                if beam <= 0.05 {
                    let active_row = ((t * 1.6) as usize) % 5;
                    let lv = if key.row as usize == active_row {
                        0.45 * (1.0 - ((nx - (t * 1.6).fract()).abs() * 2.5)).clamp(0.15, 1.0)
                    } else {
                        0.06
                    };
                    pick_col(key.row as f32 * 55.0 + t * 80.0, lv)
                } else {
                    pick_col(key.row as f32 * 60.0 + nx * 160.0, beam)
                }
            }
            15 => {
                // Circle wave (0=CCW, 1=CW)
                let dir = if (light.option & 1) == 1 { -1.0 } else { 1.0 };
                let angle = (key.row as f32 - cy).atan2(key.x - cx).to_degrees();
                let phase = angle + dir * t * 145.0;
                if light.rainbow {
                    hsv_to_rgb(phase, 0.95, 1.0)
                } else {
                    let lv = 0.16 + 0.84 * (0.5 + 0.5 * phase.to_radians().sin());
                    pick_col(0.0, lv)
                }
            }
            16 => {
                // Dazzling (multi-hue shimmering facets)
                let hue = ((nx * 210.0) + (ny * 170.0) + (t * 180.0) + ((i as f32 * 37.0).sin() * 45.0)).rem_euclid(360.0);
                let shimmer = 0.45 + 0.55 * (t * 5.0 + i as f32 * 1.3).sin().abs();
                pick_col(hue, shimmer)
            }
            17 => {
                // Rain down (columns top-to-bottom drops)
                let col_seed = ((key.x * 3.17).sin() * 19.7).fract().abs();
                let drop_y = (t * (0.55 + col_seed * 0.45) + col_seed * 2.3).fract();
                let dy = (drop_y - ny).rem_euclid(1.0);
                let trail = if dy < 0.42 { (1.0 - dy / 0.42).powf(2.0) } else { 0.06 };
                pick_col(nx * 180.0 + t * 40.0, trail)
            }
            18 => {
                // Meteor (fast streaks with glowing tail)
                let row_off = (key.row as f32 * 0.27).fract();
                let head = (t * 0.85 + row_off).fract();
                let dx = (head - nx).rem_euclid(1.0);
                let tail = if dx < 0.35 { (1.0 - dx / 0.35).powf(2.1) } else { 0.05 };
                pick_col(nx * 240.0 + t * 100.0, tail)
            }
            23 => {
                // Train (perimeter loop)
                let perim = perimeter_t(nx, ny);
                let head = (t * 0.45).fract();
                let mut d = (perim - head).abs();
                if d > 0.5 {
                    d = 1.0 - d;
                }
                let on_edge = nx < 0.09 || nx > 0.89 || ny < 0.12 || ny > 0.88;
                let lvl = if on_edge {
                    (1.0 - d * 5.0).clamp(0.10, 1.0)
                } else {
                    0.06
                };
                pick_col(perim * 360.0 + t * 90.0, lvl)
            }
            24 => {
                // Fireworks (0=Right, 1=Left bursts)
                let dir = if (light.option & 1) == 1 { -1.0 } else { 1.0 };
                let bx = (0.5 + 0.32 * (t * 0.8 * dir).cos()).clamp(0.15, 0.85);
                let by = 0.5 + 0.28 * (t * 1.1).sin();
                let d = ((nx - bx).powi(2) + (ny - by).powi(2)).sqrt();
                let burst = (t * 1.35).fract();
                let ring = (1.0 - ((d - burst * 0.65).abs() * 7.0)).clamp(0.08, 1.0);
                pick_col(d * 300.0 + t * 140.0, ring)
            }
            _ => pick_col(nx * 240.0, 0.7),
        };

        out[i] = [
            (raw[0] as f32 * br).round().clamp(0.0, 255.0) as u8,
            (raw[1] as f32 * br).round().clamp(0.0, 255.0) as u8,
            (raw[2] as f32 * br).round().clamp(0.0, 255.0) as u8,
        ];
    }
}

fn perimeter_t(nx: f32, ny: f32) -> f32 {
    if ny <= 0.15 {
        nx * 0.25
    } else if nx >= 0.85 {
        0.25 + ny * 0.25
    } else if ny >= 0.85 {
        0.5 + (1.0 - nx) * 0.25
    } else {
        0.75 + (1.0 - ny) * 0.25
    }
}

fn lerp_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

fn lerp3(a: [u8; 3], b: [u8; 3], c: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        lerp_rgb(a, b, t * 2.0)
    } else {
        lerp_rgb(b, c, (t - 0.5) * 2.0)
    }
}

fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = rgb[0] as f32 / 255.0;
    let g = rgb[1] as f32 / 255.0;
    let b = rgb[2] as f32 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d < 1e-5 {
        0.0
    } else if (max - r).abs() < 1e-5 {
        60.0 * (((g - b) / d) % 6.0)
    } else if (max - g).abs() < 1e-5 {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max < 1e-5 { 0.0 } else { d / max };
    (h.rem_euclid(360.0), s, max)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let c = v * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match hp as u8 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::profile::effect_choices;

    fn test_keymap() -> Keymap {
        serde_json::from_str(include_str!("../../assets/keymap_kb900l.json")).unwrap()
    }

    #[test]
    fn all_22_hardware_effects_and_presets_preserve_ghost_slots() {
        let km = test_keymap();
        let per_key = build_per_key_preset(PerKeyPreset::FpsWasdPro, &km);
        assert_eq!(per_key[0], [0, 0, 0]);
        assert_eq!(per_key[14], [250, 204, 21]); // W

        for preset in PerKeyPreset::ALL {
            let p = build_per_key_preset(preset, &km);
            assert_eq!(p.len(), MATRIX_SIZE);
            assert_eq!(p[0], [0, 0, 0], "ghost slot touched in {:?}", preset);
        }

        let reactive = vec![0.0_f32; MATRIX_SIZE];
        for &eff in effect_choices() {
            let light = Lighting {
                effect: eff,
                speed: 3,
                bright: 4,
                rainbow: eff != 1,
                option: 1,
                rgb: [56, 189, 248],
            };
            let frame = render_hardware_preview(&km, &light, &per_key, &reactive, &[], 1.25, 100);
            assert_eq!(frame.len(), MATRIX_SIZE);
            assert_eq!(frame[0], [0, 0, 0], "ghost slot touched on effect {eff}");
        }
    }
}
