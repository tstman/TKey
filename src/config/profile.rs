//! Persistent game profiles, per-key performance values, lighting and macro models.

use serde::{Deserialize, Serialize};
use std::fs;

use crate::config::{
    write_json_atomic, AppSettings, DynamicRgbMode, MATRIX_SIZE, Paths,
};

pub const POLL_RATES: [u32; 7] = [8000, 4000, 2000, 1000, 500, 250, 125];

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PlayMode {
    #[default]
    Once,
    Toggle,
    Hold,
}

impl PlayMode {
    pub fn kind(self) -> u8 {
        match self {
            Self::Once => 0,
            Self::Toggle => 1,
            Self::Hold => 2,
        }
    }
    pub fn from_kind(kind: u8) -> Self {
        match kind {
            1 => Self::Toggle,
            2 => Self::Hold,
            _ => Self::Once,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Once => "Play once",
            Self::Toggle => "Toggle on/off",
            Self::Hold => "Loop while held",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Lighting {
    pub effect: u8,
    pub speed: u8,
    pub bright: u8,
    pub rainbow: bool,
    pub option: u8,
    pub rgb: [u8; 3],
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            effect: 1,
            speed: 2,
            bright: 4,
            rainbow: false,
            option: 0,
            rgb: [255, 138, 61],
        }
    }
}

impl Lighting {
    pub fn normalized(&self) -> Self {
        Self {
            effect: self.effect.min(25),
            speed: self.speed.min(4),
            bright: self.bright.min(4),
            rainbow: self.rainbow,
            option: self.option & 0x0F,
            rgb: self.rgb,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectCategory {
    Animation,
    Reactive,
    Custom,
}

impl EffectCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Animation => "Akıcı Animasyon",
            Self::Reactive => "Basış Tepkili",
            Self::Custom => "Özel 67-Tuş / Kapalı",
        }
    }
}

pub fn effect_name(effect: u8) -> &'static str {
    match effect {
        0 => "Kapalı",
        1 => "Sabit Renk",
        2 => "Nefes Alma",
        3 => "Neon Geçiş",
        4 => "Dalga (Wave)",
        5 => "Dalgalanma (Ripple)",
        6 => "Yağmur Damlası",
        7 => "Yılan (Snake)",
        8 => "Basınca Yak",
        9 => "Merkezde Toplanma",
        10 => "Sinüs Dalgası",
        11 => "Kaleydoskop",
        12 => "Satır Dalgası",
        13 => "Per-Key Özel",
        14 => "Lazer Işını",
        15 => "Dairesel Dalga",
        16 => "Göz Alıcı",
        17 => "Dijital Yağmur",
        18 => "Meteor İzi",
        19 => "Basışta Sönümleme",
        20 => "Effect 20",
        21 => "Effect 21",
        22 => "Effect 22",
        23 => "Tren Dizisi",
        24 => "Havai Fişek",
        25 => "Effect 25",
        _ => "Bilinmeyen Efekt",
    }
}

pub fn effect_description_tr(effect: u8) -> &'static str {
    match effect {
        0 => "Tüm klavye LED aydınlatmasını kapatır. Gece kullanımı veya minimum güç tüketimi için idealdir.",
        1 => "Tüm 67 tuşu seçtiğiniz sabit renkte veya gökkuşağı tonlarında kesintisiz ve titreşimsiz yakar.",
        2 => "Tüm tuşların parlaklığı seçili hızda yumuşak bir ritimle yavaşça yükselip sönümlenir.",
        3 => "Bütün klavye yüzeyi spektrum boyunca homojen ve akıcı renk geçişleri yaparak döner.",
        4 => "Renk spektrumu veya seçili renk bandı seçilen yöne (Sağa, Sola, Yukarı, Aşağı) doğru kesintisiz akar.",
        5 => "Bir tuşa bastığınızda o noktadan dışa doğru tüm çevre tuşlara yayılan dairesel ışık halkası üretir.",
        6 => "Klavye üzerinde rastgele noktalarda yağmur damlası gibi anlık parlayıp sönen kıvılcımlar oluşturur.",
        7 => "Satırlar boyunca ilerleyen parlak ışık şeridi zikzak veya gidiş-dönüş hareketiyle klavyeyi turlar.",
        8 => "Sadece bastığınız anda ilgili tuş aydınlanır, parmağınızı kaldırdığınızda tekrar karanlığa döner.",
        9 => "Klavyenin sol ve sağ dış kenarlarından başlayan ışık dalgaları ortada buluşup sönümlenir.",
        10 => "Tuşlar boyunca yukarı-aşağı kıvrılan pürüzsüz sinüs eğrisi formunda akıcı dalga üretir.",
        11 => "Klavye merkezinden dışarıya ya da kenarlardan içe doğru simetrik kaleydoskop renk halkaları açar.",
        12 => "Her tuş satırında yatay eksende kayarak ilerleyen net ve hızlı ışık şeridi dalgaları oluşturur.",
        13 => "Her bir tuş için bağımsız sabit RGB rengi belirleyebileceğiniz donanım hafıza modu (hazır şablonlar veya fırça ile boyanır).",
        14 => "Tuşa bastığınızda o tuşun bulunduğu satır boyunca sağa ve sola doğru parlak lazer ışını fırlatır.",
        15 => "Klavye merkezinin etrafında saat yönünde veya saat yönünün tersine dönen pürüzsüz dairesel ışık tekeri.",
        16 => "Yüksek kontrastlı çok renkli kıvılcımlarla sürekli değişen dinamik ve parlak bir ışık şöleni sunar.",
        17 => "Sütunlar boyunca yukarıdan aşağıya doğru damla kuyruğu bırakarak süzülen dikey Matrix yağmuru.",
        18 => "Satırlar üzerinden kuyruklu yıldız izi gibi hızla geçip arkasını yumuşakça sönümleyen meteor efekti.",
        19 => "Bastığınız tuş tam parlaklıkla yanar ve bıraktıktan sonra yumuşak bir iz bırakarak yavaşça söner.",
        23 => "Klavyenin dış çevresini bir tren vagonu dizisi gibi durmaksızın turlayan sıralı ışık katarı.",
        24 => "Farklı merkezlerden patlayıp saçılan havai fişek kıvılcımları gibi sağa veya sola açılan ışık demeti.",
        _ => "Klavyenin dahili donanım ışık efekti.",
    }
}

pub fn effect_category(effect: u8) -> EffectCategory {
    match effect {
        5 | 8 | 14 | 19 => EffectCategory::Reactive,
        0 | 13 => EffectCategory::Custom,
        _ => EffectCategory::Animation,
    }
}

/// Hardware directional / pattern variants supported by KB900L (`SET_LED` option nibble `0..3`).
pub fn effect_variants(effect: u8) -> &'static [(u8, &'static str)] {
    match effect {
        4 => &[(0, "Sağa →"), (1, "Sola ←"), (2, "Aşağı ↓"), (3, "Yukarı ↑")],
        7 => &[(0, "Zikzak"), (1, "Gidiş-Dönüş")],
        11 => &[(0, "Dışa Doğru"), (1, "İçe Doğru")],
        12 | 24 => &[(0, "Sağa →"), (1, "Sola ←")],
        15 => &[(0, "Saat Tersi ↺"), (1, "Saat Yönü ↻")],
        _ => &[],
    }
}

pub fn effect_choices() -> &'static [u8] {
    &[
        4, 15, 17, 18, 11, 10, 12, 7, 23, 24, 9, 6, 16, 2, 3, 1, 5, 14, 19, 8, 13, 0,
    ]
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Performance {
    pub actuation: Vec<u16>,
    pub release: Vec<u16>,
    pub rt_press: Vec<u16>,
    pub rt_lift: Vec<u16>,
    pub dead: Vec<u16>,
    /// Bit 7 = Rapid Trigger; low 7 bits are the firmware key mode.
    pub mode: Vec<u8>,
}

impl Default for Performance {
    fn default() -> Self {
        Self {
            actuation: vec![200; MATRIX_SIZE],
            release: vec![120; MATRIX_SIZE],
            rt_press: vec![50; MATRIX_SIZE],
            rt_lift: vec![50; MATRIX_SIZE],
            dead: vec![30; MATRIX_SIZE],
            mode: vec![0; MATRIX_SIZE],
        }
    }
}

impl Performance {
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
                return Err(format!("{name} has {len} entries, expected {MATRIX_SIZE}"));
            }
        }
        Ok(())
    }

    pub fn rt_on(&self, idx: usize) -> bool {
        self.mode[idx] & 0x80 != 0
    }

    pub fn set_rt(&mut self, idx: usize, on: bool) {
        if on {
            self.mode[idx] |= 0x80;
        } else {
            self.mode[idx] &= 0x7F;
        }
    }

    pub fn summary(&self, key_indices: &[u8]) -> String {
        let mut min = u16::MAX;
        let mut max = 0;
        let mut rt = 0;
        for &i in key_indices {
            let i = i as usize;
            if i >= MATRIX_SIZE {
                continue;
            }
            min = min.min(self.actuation[i]);
            max = max.max(self.actuation[i]);
            if self.rt_on(i) {
                rt += 1;
            }
        }
        let press = if min == u16::MAX {
            "press points unavailable".to_string()
        } else if min == max {
            format!("press at {:.2} mm", min as f32 / 100.0)
        } else {
            format!("press at {:.2}–{:.2} mm", min as f32 / 100.0, max as f32 / 100.0)
        };
        if rt > 0 {
            format!("{press}, Rapid Trigger on {rt} key{}", if rt == 1 { "" } else { "s" })
        } else {
            format!("{press}, no Rapid Trigger")
        }
    }
}

/// Port of x68-control's `safe_release`. Distances are 0.01 mm.
pub fn safe_release(actuation: u16, release: u16, drift: Option<u16>) -> u16 {
    let a = actuation.clamp(10, 340) as i32;
    let r = release as i32;
    if let Some(n) = drift {
        let n = n.min(100) as i32;
        let lo = 40.max(n + 30);
        let gap = 70.max(n + 35);
        if lo <= a - gap {
            if lo <= r && r <= a - gap {
                return r.clamp(0, 350) as u16;
            }
            let midpoint = (((a + n) as f64 / 2.0 / 5.0).round() as i32) * 5;
            return midpoint.clamp(lo, a - gap).clamp(0, 350) as u16;
        }
        // The press point is too shallow for a safe release; return the safest
        // available point (the fixer will move the press point deeper).
        return (a - 20).clamp(1, 350) as u16;
    }
    if r > a - 20 || r < 30.min(a / 2) {
        return (a - 50.min(a / 2)).max(5).clamp(0, 350) as u16;
    }
    r.clamp(1, 350) as u16
}

pub fn rt_safe_min(drift: u16) -> u16 {
    let n = drift.min(100) as u32;
    ((n + 15).div_ceil(5) * 5).min(150) as u16
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum RemapAction {
    Key(u8),
    Media(u8),
    Macro { slot: u8, play: PlayMode },
    #[default]
    Disabled,
    Raw([u8; 4]),
}

impl RemapAction {
    pub fn to_four(&self) -> [u8; 4] {
        match *self {
            Self::Key(hid) => [0, 0, hid, 0],
            Self::Media(code) => [3, 0, code, 0],
            Self::Macro { slot, play } => [9, play.kind(), slot.saturating_mul(2), 0],
            Self::Disabled => [0, 0, 0, 0],
            Self::Raw(four) => four,
        }
    }

    pub fn from_four(four: [u8; 4]) -> Self {
        match four[0] {
            0 if four[1] == 0 && four[3] == 0 => {
                if four[2] == 0 {
                    Self::Disabled
                } else {
                    Self::Key(four[2])
                }
            }
            3 => Self::Media(four[2]),
            9 => Self::Macro {
                slot: four[2] / 2,
                play: PlayMode::from_kind(four[1]),
            },
            _ => Self::Raw(four),
        }
    }

    pub fn describe(&self) -> String {
        match *self {
            Self::Key(hid) => format!("Keyboard key (HID {hid})"),
            Self::Media(code) => format!("Media key (usage {code})"),
            Self::Macro { slot, play } => {
                format!("Macro slot {} — {}", slot + 1, play.label())
            }
            Self::Disabled => "No action".into(),
            Self::Raw(four) => format!("Raw action [{}, {}, {}, {}]", four[0], four[1], four[2], four[3]),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct MacroEvent {
    pub hid: u8,
    pub down: bool,
    pub delay_ms: u16,
}

impl Default for MacroEvent {
    fn default() -> Self {
        Self {
            hid: 4,
            down: true,
            delay_ms: 10,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct MacroDef {
    pub name: String,
    pub repeat: u16,
    pub events: Vec<MacroEvent>,
    pub play: PlayMode,
    pub humanize: u8,
    pub enabled: bool,
    /// Hardware slot 0..7, if this macro has been written to the keyboard.
    pub slot: Option<u8>,
    /// Physical HID usage that plays this macro through the software engine.
    pub trigger: Option<u8>,
}

impl Default for MacroDef {
    fn default() -> Self {
        Self {
            name: "Macro".into(),
            repeat: 1,
            events: Vec::new(),
            play: PlayMode::Once,
            humanize: 0,
            enabled: false,
            slot: None,
            trigger: None,
        }
    }
}

impl MacroDef {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("macro name is empty".into());
        }
        if self.repeat == 0 {
            return Err("macro repeat must be at least 1".into());
        }
        if self.humanize > 80 {
            return Err("humanize must be 0–80 %".into());
        }
        if let Some(slot) = self.slot {
            if slot >= 8 {
                return Err("macro slot must be 0–7".into());
            }
        }
        let mut bytes = 2usize;
        for ev in &self.events {
            if ev.hid < 4 || ev.hid > 244 {
                return Err(format!("macro event HID usage {} is out of range 4–244", ev.hid));
            }
            if ev.delay_ms == 0 || ev.delay_ms > 60000 {
                return Err("macro delays must be 1–60000 ms".into());
            }
            bytes += if ev.delay_ms <= 127 { 2 } else { 4 };
        }
        if bytes > 250 {
            return Err(format!(
                "macro needs {bytes} bytes; the keyboard holds 250. Remove steps or shorten delays."
            ));
        }
        Ok(())
    }

    pub fn encoded_len(&self) -> usize {
        2 + self
            .events
            .iter()
            .map(|e| if e.delay_ms <= 127 { 2 } else { 4 })
            .sum::<usize>()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct DksBinding {
    pub key_idx: u8,
    pub half_mm: u16,
    pub half_hid: u8,
    pub full_mm: u16,
    pub full_hid: u8,
}

impl Default for DksBinding {
    fn default() -> Self {
        Self {
            key_idx: 26, // R
            half_mm: 50, // 0.50 mm
            half_hid: 21,
            full_mm: 280, // 2.80 mm
            full_hid: 58, // F1
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ModTapBinding {
    pub key_idx: u8,
    pub threshold_ms: u16,
    pub tap_hid: u8,
    pub hold_hid: u8,
}

impl Default for ModTapBinding {
    fn default() -> Self {
        Self {
            key_idx: 3, // CapsLock
            threshold_ms: 150,
            tap_hid: 41,  // Esc
            hold_hid: 0,  // Fn layer indicator
        }
    }
}

/// Rappy Snappy (depth-based priority between opposing keys — 100% CS2 & FACEIT legal).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RappySnappyConfig {
    pub enabled: bool,
    pub pairs: Vec<(u8, u8)>,
}

impl Default for RappySnappyConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            pairs: vec![(9, 21)], // A & D
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RappyPairState {
    pub key_a: u8,
    pub key_b: u8,
    pub depth_a: u16,
    pub depth_b: u16,
    pub winner: Option<u8>,
}

/// Evaluates all Rappy Snappy pairs against live sensor travel (`0.01 mm`).
/// Whichever key in a pair is physically pressed deeper wins (no null-bind / auto-cancel).
pub fn evaluate_rappy_snappy(
    cfg: &RappySnappyConfig,
    live: &[u16; MATRIX_SIZE],
    perf: &Performance,
) -> Vec<RappyPairState> {
    if !cfg.enabled {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(cfg.pairs.len());
    for &(a, b) in &cfg.pairs {
        let da = live.get(a as usize).copied().unwrap_or(0);
        let db = live.get(b as usize).copied().unwrap_or(0);
        let thr_a = perf.actuation.get(a as usize).copied().unwrap_or(20).min(30);
        let thr_b = perf.actuation.get(b as usize).copied().unwrap_or(20).min(30);
        let active_a = da >= thr_a;
        let active_b = db >= thr_b;
        let winner = match (active_a, active_b) {
            (false, false) => None,
            (true, false) => Some(a),
            (false, true) => Some(b),
            (true, true) => {
                if da >= db {
                    Some(a)
                } else {
                    Some(b)
                }
            }
        };
        out.push(RappyPairState {
            key_a: a,
            key_b: b,
            depth_a: da,
            depth_b: db,
            winner,
        });
    }
    out
}

/// Per-key response curve preset shaping travel sensitivity across 0.10 - 3.50 mm.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum ResponseCurve {
    #[default]
    LinearBalanced,
    AggressiveSpeed,
    AntiFatfinger,
}

impl ResponseCurve {
    pub const ALL: [Self; 3] = [
        Self::AggressiveSpeed,
        Self::LinearBalanced,
        Self::AntiFatfinger,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AggressiveSpeed => "Agresif / Hız",
            Self::LinearBalanced => "Lineer / Dengeli",
            Self::AntiFatfinger => "Yumuşak / Anti-Fatfinger",
        }
    }

    pub fn shape(self, u: f32) -> f32 {
        let u = u.clamp(0.0, 1.0);
        match self {
            Self::AggressiveSpeed => u.powf(0.72),
            Self::LinearBalanced => u,
            Self::AntiFatfinger => u.powf(1.48),
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct KeyCurveSetting {
    /// Resting finger filter (0..=30 -> 0.00 - 0.30 mm).
    pub top_deadzone: u16,
    pub curve: ResponseCurve,
}

impl Default for KeyCurveSetting {
    fn default() -> Self {
        Self {
            top_deadzone: 0,
            curve: ResponseCurve::LinearBalanced,
        }
    }
}

/// Applies Top Deadzone filtering (`0.00 - 0.30 mm`) and response curve shaping.
/// Returns `(shaped_travel_centi_mm, safe_effective_actuation_centi_mm)`.
pub fn apply_curve_and_top_deadzone(
    raw_centi_mm: u16,
    act_centi_mm: u16,
    setting: &KeyCurveSetting,
) -> (u16, u16) {
    let top_dz = setting.top_deadzone.min(30);
    let safe_act = act_centi_mm.max(top_dz.saturating_add(5)).min(350);
    if raw_centi_mm <= top_dz {
        return (0, safe_act);
    }
    let span = (350u16.saturating_sub(top_dz)).max(1) as f32;
    let u = (raw_centi_mm - top_dz) as f32 / span;
    let shaped = (setting.curve.shape(u) * 350.0).round().clamp(0.0, 350.0) as u16;
    (shaped, safe_act)
}

/// One-Shot Layer (OSL) & Layer Lock (`Fn + Shortcut -> lock 1..8 = F1..F8`) settings.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LayerBehavior {
    pub oneshot_fn: bool,
    pub layer_lock_enabled: bool,
    pub lock_shortcut_idx: u8,
}

impl Default for LayerBehavior {
    fn default() -> Self {
        Self {
            oneshot_fn: false,
            layer_lock_enabled: true,
            lock_shortcut_idx: 3, // CapsLock -> Fn + CapsLock
        }
    }
}

/// Persisted state for Tachyon Mode (low-latency scan priority with static RGB).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TachyonState {
    pub enabled: bool,
    pub saved_light: Option<Lighting>,
    pub saved_rgb_mode: Option<DynamicRgbMode>,
}

impl TachyonState {
    /// Captures the active RGB configuration and computes the low-load static LED frame.
    pub fn enable(
        &mut self,
        current_light: &Lighting,
        current_rgb_mode: DynamicRgbMode,
        fallback_rgb: [u8; 3],
    ) -> Option<(Lighting, DynamicRgbMode)> {
        if self.enabled {
            return None;
        }
        self.saved_light = Some(current_light.clone());
        self.saved_rgb_mode = Some(current_rgb_mode);
        self.enabled = true;

        let static_rgb = if current_light.rainbow {
            fallback_rgb
        } else {
            current_light.rgb
        };
        let low_load_light = Lighting {
            effect: 1, // Always on / Static single color
            speed: 0,
            bright: current_light.bright.clamp(1, 2),
            rainbow: false,
            option: 0,
            rgb: static_rgb,
        };
        Some((low_load_light, DynamicRgbMode::HardwareEffect))
    }

    /// Restores the previously captured animated RGB configuration verbatim.
    pub fn disable(&mut self) -> Option<(Lighting, DynamicRgbMode)> {
        if !self.enabled {
            return None;
        }
        self.enabled = false;
        let light = self.saved_light.take()?;
        let mode = self.saved_rgb_mode.take().unwrap_or(DynamicRgbMode::HardwareEffect);
        Some((light, mode))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GameProfile {
    pub name: String,
    /// Executable file name or full path. Empty means this profile is manual-only.
    pub exe: String,
    pub builtin: bool,
    pub is_default: bool,
    pub performance: Performance,
    pub lighting: Option<Lighting>,
    pub rate: Option<u32>,
    pub win_lock: bool,
    /// Write Fn + 1..8 -> F1..F8 onto the keyboard's Fn layer when applied.
    pub fn_f1_f8: bool,
    /// Write Masaüstü Productivity shortcuts (`Fn + WASD/Q/E/M/Space/[/]/BS/P/1..=`) onto `Fn` layer.
    pub fn_productivity: bool,
    /// Enable low-latency scan-priority static RGB (Tachyon Mode) when active.
    pub tachyon_mode: bool,
    /// Rappy Snappy (legal depth-priority opposing pairs).
    pub rappy_snappy: RappySnappyConfig,
    /// One-Shot Layer (OSL) and Fn Lock configuration.
    pub layer_behavior: LayerBehavior,
    /// Per-key Top Deadzone & response curve tuning.
    pub key_curves: std::collections::HashMap<u8, KeyCurveSetting>,
    /// 0.5-second confirmation flash RGB color when cycling profiles via shortcut.
    pub flash_rgb: [u8; 3],
    /// Selective High-Scan focus zone at 4000/8000 Hz.
    pub high_scan_enabled: bool,
    /// Custom focus key indices; empty uses built-in CS2/KO defaults.
    pub high_scan_keys: Vec<u8>,
    /// Adaptive release hysteresis / rebound guard window in milliseconds (0..=8 ms).
    pub rebound_guard_ms: u8,
    pub dks_bindings: Vec<DksBinding>,
    pub mod_tap_bindings: Vec<ModTapBinding>,
    pub notes: String,
}

impl Default for GameProfile {
    fn default() -> Self {
        Self {
            name: "New profile".into(),
            exe: String::new(),
            builtin: false,
            is_default: false,
            performance: Performance::default(),
            lighting: None,
            rate: None,
            win_lock: false,
            fn_f1_f8: false,
            fn_productivity: false,
            tachyon_mode: false,
            rappy_snappy: RappySnappyConfig::default(),
            layer_behavior: LayerBehavior::default(),
            key_curves: std::collections::HashMap::new(),
            flash_rgb: [168, 85, 247],
            high_scan_enabled: false,
            high_scan_keys: Vec::new(),
            rebound_guard_ms: 3,
            dks_bindings: Vec::new(),
            mod_tap_bindings: Vec::new(),
            notes: String::new(),
        }
    }
}

impl GameProfile {
    pub fn validate(&self) -> Result<(), String> {
        let name = self.name.trim();
        if name.is_empty() || name.len() > 64 {
            return Err("profile names must be 1–64 characters".into());
        }
        if self.exe.len() > 260 {
            return Err("executable path is too long".into());
        }
        self.performance.validate()?;
        if let Some(rate) = self.rate {
            if !POLL_RATES.contains(&rate) {
                return Err(format!("unsupported polling rate {rate} Hz"));
            }
        }
        Ok(())
    }

    pub fn matches_exe(&self, exe_path: &str) -> bool {
        let raw = self.exe.trim().to_ascii_lowercase();
        if raw.is_empty() {
            return false;
        }
        let path = exe_path.to_ascii_lowercase();
        let base = path.rsplit(['/', '\\']).next().unwrap_or(&path);
        for token in raw.split([',', ';']) {
            let needle = token.trim();
            if needle.is_empty() {
                continue;
            }
            let needle_base = needle.rsplit(['/', '\\']).next().unwrap_or(needle);
            let hit = if needle_base.contains('.') {
                base == needle_base
            } else {
                base.trim_end_matches(".exe") == needle_base
            };
            if hit {
                return true;
            }
        }
        false
    }

    pub fn from_state(
        name: String,
        exe: String,
        performance: Performance,
        lighting: Lighting,
        rate: Option<u32>,
    ) -> Self {
        Self {
            name,
            exe,
            builtin: false,
            is_default: false,
            performance,
            lighting: Some(lighting),
            rate,
            win_lock: false,
            fn_f1_f8: false,
            fn_productivity: false,
            tachyon_mode: false,
            rappy_snappy: RappySnappyConfig::default(),
            layer_behavior: LayerBehavior::default(),
            key_curves: std::collections::HashMap::new(),
            flash_rgb: [168, 85, 247],
            high_scan_enabled: false,
            high_scan_keys: Vec::new(),
            rebound_guard_ms: 3,
            dks_bindings: Vec::new(),
            mod_tap_bindings: Vec::new(),
            notes: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProfilesFile {
    pub schema_version: u32,
    pub profiles: Vec<GameProfile>,
}

impl Default for ProfilesFile {
    fn default() -> Self {
        Self {
            schema_version: 8,
            profiles: builtin_profiles(),
        }
    }
}

impl ProfilesFile {
    pub fn load(paths: &Paths) -> Result<Self, String> {
        let mut upgraded = false;
        let mut file = if paths.profiles.is_file() {
            let text = fs::read_to_string(&paths.profiles)
                .map_err(|e| format!("{}: {e}", paths.profiles.display()))?;
            let f = serde_json::from_str::<ProfilesFile>(&text)
                .map_err(|e| format!("profiles.json is invalid: {e}"))?;
            if f.schema_version < 8 {
                upgraded = true;
            }
            f
        } else {
            Self::default()
        };
        file.ensure_defaults();
        if upgraded {
            let _ = file.save(paths);
        }
        Ok(file)
    }

    pub fn save(&self, paths: &Paths) -> Result<(), String> {
        write_json_atomic(&paths.profiles, self)
    }

    pub fn ensure_defaults(&mut self) {
        if self.schema_version == 0 {
            self.schema_version = 1;
        }
        if self.profiles.is_empty() {
            self.profiles = builtin_profiles();
            self.schema_version = 4;
        }
        if self.schema_version < 3 {
            let builtin = builtin_profiles();
            let ko_archer = ko_rogue_archer_profile();
            let ko_priest = ko_cc_priest_profile();
            if let Some(pos) = self
                .profiles
                .iter()
                .position(|p| p.exe.eq_ignore_ascii_case("KnightOnLine.exe"))
            {
                let was_default = self.profiles[pos].is_default;
                let mut replacement = ko_archer;
                replacement.is_default = was_default;
                self.profiles[pos] = replacement;
            } else {
                self.profiles.push(ko_archer);
            }
            if !self
                .profiles
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&ko_priest.name))
            {
                self.profiles.push(ko_priest);
            }
            if let Some(cs2) = self
                .profiles
                .iter_mut()
                .find(|p| p.exe.eq_ignore_ascii_case("cs2.exe"))
            {
                if let Some(fresh_cs2) = builtin.iter().find(|b| b.name == "CS2") {
                    cs2.performance = fresh_cs2.performance.clone();
                    cs2.notes = fresh_cs2.notes.clone();
                }
            }
        }
        if self.schema_version < 4 {
            if let Some(desk) = self.profiles.iter_mut().find(|p| p.is_default) {
                desk.fn_productivity = true;
            }
            let dev = dev_work_profile();
            if !self
                .profiles
                .iter()
                .any(|p| p.name.eq_ignore_ascii_case(&dev.name))
            {
                self.profiles.push(dev);
            }
            self.schema_version = 4;
        }
        if self.schema_version < 5 {
            if let Some(cs2) = self
                .profiles
                .iter_mut()
                .find(|p| p.exe.eq_ignore_ascii_case("cs2.exe"))
            {
                cs2.tachyon_mode = true;
            }
            self.schema_version = 5;
        }
        if self.schema_version < 6 {
            for p in &mut self.profiles {
                if p.name.contains("Archer") {
                    p.flash_rgb = [34, 197, 94];
                    p.layer_behavior.oneshot_fn = true;
                } else if p.name.contains("CC Priest") {
                    p.flash_rgb = [56, 189, 248];
                    p.layer_behavior.oneshot_fn = true;
                } else if p.exe.eq_ignore_ascii_case("cs2.exe") {
                    p.flash_rgb = [250, 204, 21];
                    p.rappy_snappy.enabled = true;
                } else {
                    p.flash_rgb = [168, 85, 247];
                }
            }
            self.schema_version = 6;
        }
        if self.schema_version < 7 {
            for p in &mut self.profiles {
                if p.exe.eq_ignore_ascii_case("cs2.exe") || p.name.contains("Archer") {
                    p.high_scan_enabled = true;
                    p.rebound_guard_ms = 3;
                }
            }
            self.schema_version = 7;
        }
        if self.schema_version < 8 {
            // Remove legacy ViGEmBus analog racing profile so TahaKey stays 100% pure hardware.
            self.profiles
                .retain(|p| !p.name.eq_ignore_ascii_case("Forza Horizon 5 (Analog)"));
            self.schema_version = 8;
        }
        if !self.profiles.iter().any(|p| p.is_default) {
            if let Some(first) = self.profiles.first_mut() {
                first.is_default = true;
            }
        }
        let mut defaults = 0;
        for p in &mut self.profiles {
            if p.is_default {
                defaults += 1;
            }
        }
        if defaults > 1 {
            let mut seen = false;
            for p in &mut self.profiles {
                if p.is_default {
                    if seen {
                        p.is_default = false;
                    } else {
                        seen = true;
                    }
                }
            }
        }
    }

    pub fn default_profile(&self) -> Option<&GameProfile> {
        self.profiles.iter().find(|p| p.is_default)
    }

    pub fn find(&self, name: &str) -> Option<&GameProfile> {
        self.profiles
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    pub fn find_mut(&mut self, name: &str) -> Option<&mut GameProfile> {
        self.profiles
            .iter_mut()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    pub fn match_exe(&self, exe_path: &str) -> Option<&GameProfile> {
        self.profiles.iter().find(|p| p.matches_exe(exe_path))
    }

    pub fn names(&self) -> Vec<String> {
        self.profiles.iter().map(|p| p.name.clone()).collect()
    }

    pub fn upsert(&mut self, mut profile: GameProfile) -> Result<(), String> {
        profile.validate()?;
        if let Some(existing) = self.find_mut(&profile.name) {
            let was_default = existing.is_default;
            let was_builtin = existing.builtin;
            profile.is_default = was_default;
            profile.builtin = was_builtin;
            *existing = profile;
        } else {
            if self.find(&profile.name).is_some() {
                return Err("a profile with that name already exists".into());
            }
            self.profiles.push(profile);
        }
        self.ensure_defaults();
        Ok(())
    }

    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        let pos = self
            .profiles
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| "no such profile".to_string())?;
        if self.profiles[pos].is_default {
            return Err("the default profile cannot be deleted".into());
        }
        self.profiles.remove(pos);
        Ok(())
    }

    pub fn apply_settings_default(&mut self, settings: &AppSettings) {
        if let Some(name) = &settings.default_profile {
            let found = self.profiles.iter().any(|p| p.name == *name);
            if found {
                for p in &mut self.profiles {
                    p.is_default = p.name == *name;
                }
            }
        }
    }

    pub fn pin_default(&mut self, name: &str) -> Result<(), String> {
        if !self.profiles.iter().any(|p| p.name == name) {
            return Err("no such profile".into());
        }
        for p in &mut self.profiles {
            p.is_default = p.name == name;
        }
        Ok(())
    }
}

/// KB900L matrix indices for number row `1..8` and their `F1..F8` HID usages.
pub const FN_F1_F8_BINDINGS: [(u8, u8); 8] = [
    (7, 58),  // 1 -> F1
    (13, 59), // 2 -> F2
    (19, 60), // 3 -> F3
    (25, 61), // 4 -> F4
    (31, 62), // 5 -> F5
    (37, 63), // 6 -> F6
    (43, 64), // 7 -> F7
    (49, 65), // 8 -> F8
];

pub fn fn_f1_f8_actions() -> Vec<(u8, [u8; 4])> {
    FN_F1_F8_BINDINGS
        .iter()
        .map(|&(idx, hid)| (idx, RemapAction::Key(hid).to_four()))
        .collect()
}

/// Optional one-click right navigation column preset: Del/PgUp/PgDn -> F1..F3.
pub fn del_pgup_pgdn_f1_f3_actions() -> Vec<(u8, [u8; 4])> {
    [(86u8, 58u8), (87, 59), (88, 60)]
        .iter()
        .map(|&(idx, hid)| (idx, RemapAction::Key(hid).to_four()))
        .collect()
}

/// Complete Desktop Productivity `Fn` layer map for 65% KB900L hardware flash:
/// - `Fn + 1..=` -> `F1..F12`
/// - `Fn + W/A/S/D` -> `Up/Left/Down/Right`
/// - `Fn + Q/E/M` -> `Vol-/Vol+/Mute`
/// - `Fn + Space/[/]` -> `Play-Pause/Prev/Next`
/// - `Fn + Backspace` -> `Delete`, `Fn + P` -> `PrintScreen`
pub fn productivity_fn_actions() -> Vec<(u8, [u8; 4])> {
    let mut list = vec![
        (7u8, RemapAction::Key(58)),   // 1 -> F1
        (13u8, RemapAction::Key(59)),  // 2 -> F2
        (19u8, RemapAction::Key(60)),  // 3 -> F3
        (25u8, RemapAction::Key(61)),  // 4 -> F4
        (31u8, RemapAction::Key(62)),  // 5 -> F5
        (37u8, RemapAction::Key(63)),  // 6 -> F6
        (43u8, RemapAction::Key(64)),  // 7 -> F7
        (49u8, RemapAction::Key(65)),  // 8 -> F8
        (55u8, RemapAction::Key(66)),  // 9 -> F9
        (61u8, RemapAction::Key(67)),  // 0 -> F10
        (67u8, RemapAction::Key(68)),  // - -> F11
        (73u8, RemapAction::Key(69)),  // = -> F12
        (14u8, RemapAction::Key(82)),  // W -> Up
        (9u8, RemapAction::Key(80)),   // A -> Left
        (15u8, RemapAction::Key(81)),  // S -> Down
        (21u8, RemapAction::Key(79)),  // D -> Right
        (8u8, RemapAction::Media(234)),  // Q -> Vol-
        (20u8, RemapAction::Media(233)), // E -> Vol+
        (52u8, RemapAction::Media(226)), // M -> Mute
        (41u8, RemapAction::Media(205)), // Space -> Play/Pause
        (68u8, RemapAction::Media(182)), // [ -> Prev Track
        (74u8, RemapAction::Media(181)), // ] -> Next Track
        (79u8, RemapAction::Key(76)),    // Backspace -> Delete
        (62u8, RemapAction::Key(70)),    // P -> PrintScreen
    ];
    list.drain(..)
        .map(|(idx, act)| (idx, act.to_four()))
        .collect()
}

/// Built-in Development & Work Productivity profile (`Code.exe`, `WindowsTerminal.exe`, `chrome.exe`, `explorer.exe`).
pub fn dev_work_profile() -> GameProfile {
    let mut work = GameProfile {
        name: "Geliştirme / Çalışma Modu".into(),
        exe: "Code.exe,WindowsTerminal.exe,chrome.exe,explorer.exe,Antigravity.exe".into(),
        builtin: true,
        is_default: false,
        performance: Performance::default(),
        lighting: None,
        rate: Some(1000),
        win_lock: false,
        fn_f1_f8: false,
        fn_productivity: true,
        tachyon_mode: false,
        rappy_snappy: RappySnappyConfig::default(),
        layer_behavior: LayerBehavior::default(),
        key_curves: std::collections::HashMap::new(),
        flash_rgb: [168, 85, 247],
        high_scan_enabled: false,
        high_scan_keys: Vec::new(),
        rebound_guard_ms: 0,
        dks_bindings: Vec::new(),
        mod_tap_bindings: Vec::new(),
        notes: "1000 Hz · 1.40 mm dengeli yazım · Fn+WASD oklar, Fn+Q/E ses, Fn+Space medya, Fn+1..= F1..F12".into(),
    };
    work.performance.actuation = vec![140; MATRIX_SIZE];
    work.performance.release = vec![70; MATRIX_SIZE];
    work
}

/// Built-in Knight Online — Archer profile calibrated for KB900L 67-key matrix.
pub fn ko_rogue_archer_profile() -> GameProfile {
    let mut knight = GameProfile {
        name: "Knight Online — Archer".into(),
        exe: "KnightOnLine.exe".into(),
        builtin: true,
        is_default: false,
        performance: Performance::default(),
        lighting: None,
        rate: Some(1000),
        win_lock: true,
        fn_f1_f8: true,
        fn_productivity: false,
        tachyon_mode: false,
        rappy_snappy: RappySnappyConfig {
            enabled: false,
            pairs: vec![(19, 25), (9, 21)], // KO 3/4 & A/D
        },
        layer_behavior: LayerBehavior {
            oneshot_fn: true,
            layer_lock_enabled: true,
            lock_shortcut_idx: 3,
        },
        key_curves: {
            let mut m = std::collections::HashMap::new();
            for idx in [19u8, 25, 43, 49] {
                m.insert(
                    idx,
                    KeyCurveSetting {
                        top_deadzone: 5,
                        curve: ResponseCurve::AggressiveSpeed,
                    },
                );
            }
            for idx in [81u8, 1, 2, 39, 3, 17] {
                m.insert(
                    idx,
                    KeyCurveSetting {
                        top_deadzone: 25,
                        curve: ResponseCurve::AntiFatfinger,
                    },
                );
            }
            m
        },
        flash_rgb: [34, 197, 94],
        high_scan_enabled: true,
        high_scan_keys: Vec::new(),
        rebound_guard_ms: 3,
        dks_bindings: vec![DksBinding::default()],
        mod_tap_bindings: vec![ModTapBinding::default()],
        notes: "1000 Hz · Win-Key kilitli · SOCD kapalı · 3/4/7/8 0.25mm+RT · Fn+1..8 -> F1..F8".into(),
    };
    // Group 6: Remaining keys -> 1.20 mm actuation, Rapid Trigger off
    knight.performance.actuation = vec![120; MATRIX_SIZE];
    knight.performance.release = vec![50; MATRIX_SIZE];
    knight.performance.rt_press = vec![0; MATRIX_SIZE];
    knight.performance.rt_lift = vec![0; MATRIX_SIZE];
    knight.performance.mode = vec![0; MATRIX_SIZE];

    // Group 1: Combo & Emergency Survival (3, 4, 7, 8 -> 19, 25, 43, 49)
    // 0.25 mm actuation + Continuous Rapid Trigger (0.20 / 0.20 mm)
    for idx in [19usize, 25, 43, 49] {
        knight.performance.actuation[idx] = 25;
        knight.performance.release[idx] = 5;
        knight.performance.rt_press[idx] = 20;
        knight.performance.rt_lift[idx] = 20;
        knight.performance.mode[idx] = 0x80;
    }

    // Group 2: Main Skill & Mana (1, 2, 9 -> 7, 13, 55)
    // 0.50 mm actuation + Rapid Trigger (0.35 / 0.35 mm)
    for idx in [7usize, 13, 55] {
        knight.performance.actuation[idx] = 50;
        knight.performance.release[idx] = 25;
        knight.performance.rt_press[idx] = 35;
        knight.performance.rt_lift[idx] = 35;
        knight.performance.mode[idx] = 0x80;
    }

    // Group 3: Mobility & Target (5, 6, Z, R -> 31, 37, 16, 26)
    // 0.40 mm actuation + Rapid Trigger (0.30 / 0.30 mm)
    for idx in [31usize, 37, 16, 26] {
        knight.performance.actuation[idx] = 40;
        knight.performance.release[idx] = 20;
        knight.performance.rt_press[idx] = 30;
        knight.performance.rt_lift[idx] = 30;
        knight.performance.mode[idx] = 0x80;
    }

    // Group 4: Movement & Slide (W, A, S, D -> 14, 9, 15, 21)
    // 0.40 mm actuation + Rapid Trigger (0.25 / 0.25 mm)
    for idx in [14usize, 9, 15, 21] {
        knight.performance.actuation[idx] = 40;
        knight.performance.release[idx] = 20;
        knight.performance.rt_press[idx] = 25;
        knight.performance.rt_lift[idx] = 25;
        knight.performance.mode[idx] = 0x80;
    }

    // Group 5: Accidental press protection (Enter=81, Esc=1, Tab=2, H=39, Caps=3, WinL=17)
    // 2.00 mm actuation, Rapid Trigger off
    for idx in [81usize, 1, 2, 39, 3, 17] {
        knight.performance.actuation[idx] = 200;
        knight.performance.release[idx] = 100;
        knight.performance.rt_press[idx] = 0;
        knight.performance.rt_lift[idx] = 0;
        knight.performance.mode[idx] = 0;
    }

    knight
}

/// Built-in Knight Online — CC Priest alt profile (1–8 & Fn+1..8 Heal/Cure/Buff 0.30 mm RT).
pub fn ko_cc_priest_profile() -> GameProfile {
    let mut priest = GameProfile {
        name: "Knight Online — CC Priest".into(),
        exe: String::new(), // Alt profile selectable manually / via Ctrl+K (keeps KnightOnLine.exe mapped to Archer unless edited)
        builtin: true,
        is_default: false,
        performance: Performance::default(),
        lighting: None,
        rate: Some(1000),
        win_lock: true,
        fn_f1_f8: true,
        fn_productivity: false,
        tachyon_mode: false,
        rappy_snappy: RappySnappyConfig::default(),
        layer_behavior: LayerBehavior {
            oneshot_fn: true,
            layer_lock_enabled: true,
            lock_shortcut_idx: 3,
        },
        key_curves: std::collections::HashMap::new(),
        flash_rgb: [56, 189, 248],
        high_scan_enabled: false,
        high_scan_keys: Vec::new(),
        rebound_guard_ms: 3,
        dks_bindings: Vec::new(),
        mod_tap_bindings: vec![ModTapBinding::default()],
        notes: "1000 Hz · 1–8 & Fn+1..8 Heal/Cure/Buff 0.30 mm RT · Chat koruma aktif".into(),
    };
    priest.performance.actuation = vec![120; MATRIX_SIZE];
    priest.performance.release = vec![50; MATRIX_SIZE];
    priest.performance.rt_press = vec![0; MATRIX_SIZE];
    priest.performance.rt_lift = vec![0; MATRIX_SIZE];
    priest.performance.mode = vec![0; MATRIX_SIZE];

    // 1..8 (Heal, Cure, Buff, AC, Parasite, Torment) + WASD rapid trigger 0.30 mm
    for idx in [7usize, 13, 19, 25, 31, 37, 43, 49, 14, 9, 15, 21] {
        priest.performance.actuation[idx] = 35;
        priest.performance.release[idx] = 10;
        priest.performance.rt_press[idx] = 30;
        priest.performance.rt_lift[idx] = 30;
        priest.performance.mode[idx] = 0x80;
    }

    // Accidental press guard (Enter, Esc, Tab, H, Caps, Win L)
    for idx in [81usize, 1, 2, 39, 3, 17] {
        priest.performance.actuation[idx] = 200;
        priest.performance.release[idx] = 100;
        priest.performance.rt_press[idx] = 0;
        priest.performance.rt_lift[idx] = 0;
        priest.performance.mode[idx] = 0;
    }
    priest
}

pub fn builtin_profiles() -> Vec<GameProfile> {
    let mut desktop = GameProfile {
        name: "Masaüstü / Varsayılan".into(),
        exe: String::new(),
        builtin: true,
        is_default: true,
        performance: Performance::default(),
        lighting: None,
        rate: Some(1000),
        win_lock: false,
        fn_f1_f8: false,
        fn_productivity: true,
        tachyon_mode: false,
        rappy_snappy: RappySnappyConfig::default(),
        layer_behavior: LayerBehavior::default(),
        key_curves: std::collections::HashMap::new(),
        flash_rgb: [168, 85, 247],
        high_scan_enabled: false,
        high_scan_keys: Vec::new(),
        rebound_guard_ms: 0,
        dks_bindings: Vec::new(),
        mod_tap_bindings: Vec::new(),
        notes: "1000 Hz · 1.50 mm actuation · Rapid Trigger kapalı · Productivity Fn katmanı".into(),
    };
    desktop.performance.actuation = vec![150; MATRIX_SIZE];
    desktop.performance.release = vec![75; MATRIX_SIZE];

    let mut cs2 = GameProfile {
        name: "CS2".into(),
        exe: "cs2.exe".into(),
        builtin: true,
        is_default: false,
        performance: desktop.performance.clone(),
        lighting: None,
        rate: Some(8000),
        win_lock: true,
        fn_f1_f8: false,
        fn_productivity: false,
        tachyon_mode: true,
        rappy_snappy: RappySnappyConfig {
            enabled: true,
            pairs: vec![(9, 21)], // A & D (100% legal depth priority)
        },
        layer_behavior: LayerBehavior::default(),
        key_curves: {
            let mut m = std::collections::HashMap::new();
            for idx in [14u8, 9, 15, 21] {
                m.insert(
                    idx,
                    KeyCurveSetting {
                        top_deadzone: 10,
                        curve: ResponseCurve::AggressiveSpeed,
                    },
                );
            }
            m
        },
        flash_rgb: [250, 204, 21],
        high_scan_enabled: true,
        high_scan_keys: Vec::new(),
        rebound_guard_ms: 3,
        dks_bindings: Vec::new(),
        mod_tap_bindings: Vec::new(),
        notes: "8000 Hz · Tachyon Açık · Rappy Snappy (A/D) · WASD 0.20mm+RT · SOCD kapalı (FACEIT/Valve)".into(),
    };
    cs2.performance.actuation = vec![100; MATRIX_SIZE];
    cs2.performance.release = vec![80; MATRIX_SIZE];
    for idx in [14usize, 9, 15, 21] {
        cs2.performance.actuation[idx] = 20;
        cs2.performance.release[idx] = 10;
        cs2.performance.rt_press[idx] = 15;
        cs2.performance.rt_lift[idx] = 15;
        cs2.performance.mode[idx] = 0x80; // RT on, SOCD off
    }

    let knight = ko_rogue_archer_profile();
    let priest = ko_cc_priest_profile();
    let work = dev_work_profile();

    vec![desktop, work, cs2, knight, priest]
}

pub fn load_profiles(paths: &Paths, settings: &mut AppSettings) -> Result<ProfilesFile, String> {
    let mut profiles = ProfilesFile::load(paths)?;
    if settings.default_profile.is_none() {
        if let Some(p) = profiles.default_profile() {
            settings.default_profile = Some(p.name.clone());
        }
    }
    profiles.apply_settings_default(settings);
    if !paths.profiles.is_file() {
        profiles.save(paths)?;
    }
    Ok(profiles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_release_keeps_valid_value() {
        assert_eq!(safe_release(200, 150, None), 150);
    }

    #[test]
    fn safe_release_repairs_release_at_press_depth() {
        let fixed = safe_release(200, 199, None);
        assert!(fixed < 180);
        assert!(fixed >= 5);
    }

    #[test]
    fn safe_release_uses_drift() {
        let fixed = safe_release(200, 50, Some(40));
        assert!(fixed >= 70);
        assert!(fixed <= 130);
        assert!(fixed < 200);
    }

    #[test]
    fn macro_validation_enforces_250_bytes() {
        let mut def = MacroDef::default();
        def.events = (0..130)
            .map(|i| MacroEvent {
                hid: 4 + (i % 20) as u8,
                down: i % 2 == 0,
                delay_ms: 1,
            })
            .collect();
        assert!(def.validate().is_err());
        def.events.truncate(100);
        assert!(def.validate().is_ok());
    }

    #[test]
    fn remap_roundtrip() {
        for action in [
            RemapAction::Key(4),
            RemapAction::Media(233),
            RemapAction::Macro {
                slot: 3,
                play: PlayMode::Hold,
            },
            RemapAction::Disabled,
        ] {
            let four = action.to_four();
            let back = RemapAction::from_four(four);
            assert_eq!(back.to_four(), four);
        }
    }

    #[test]
    fn profiles_have_one_default() {
        let mut file = ProfilesFile::default();
        file.ensure_defaults();
        assert_eq!(
            file.profiles.iter().filter(|p| p.is_default).count(),
            1
        );
        assert!(file.default_profile().is_some());
    }

    #[test]
    fn builtin_game_profiles_match_requirements() {
        let file = ProfilesFile::default();
        let def = file.default_profile().unwrap();
        assert_eq!(def.rate, Some(1000));
        assert_eq!(def.performance.actuation[9], 150);
        assert!(!def.performance.rt_on(9));

        let cs2 = file.match_exe("C:\\Games\\cs2.exe").unwrap();
        assert_eq!(cs2.rate, Some(8000));
        for idx in [14usize, 9, 15, 21] {
            assert_eq!(cs2.performance.actuation[idx], 20);
            assert!(cs2.performance.rt_on(idx));
            assert_eq!(cs2.performance.mode[idx] & 0x7F, 0); // SOCD off
        }

        let ko = file.match_exe("KnightOnLine.exe").unwrap();
        assert_eq!(ko.name, "Knight Online — Archer");
        assert_eq!(ko.rate, Some(1000));
        assert!(ko.win_lock);
        assert!(ko.fn_f1_f8);
        assert_eq!(fn_f1_f8_actions().len(), 8);
        assert_eq!(del_pgup_pgdn_f1_f3_actions().len(), 3);
        let priest = file.find("Knight Online — CC Priest").unwrap();
        assert_eq!(priest.rate, Some(1000));
        assert_eq!(priest.performance.rt_press[7], 30);
        assert!(priest.performance.rt_on(7));
        // Group 1 (3,4,7,8 -> 19,25,43,49): 0.25 mm + RT 0.20/0.20 + Continuous RT (rel 0.05 mm)
        for idx in [19usize, 25, 43, 49] {
            assert_eq!(ko.performance.actuation[idx], 25);
            assert_eq!(ko.performance.rt_press[idx], 20);
            assert_eq!(ko.performance.rt_lift[idx], 20);
            assert_eq!(ko.performance.release[idx], 5);
            assert!(ko.performance.rt_on(idx));
            assert_eq!(ko.performance.mode[idx] & 0x7F, 0);
        }
        // Group 2 (1,2,9 -> 7,13,55): 0.50 mm + RT 0.35/0.35
        for idx in [7usize, 13, 55] {
            assert_eq!(ko.performance.actuation[idx], 50);
            assert_eq!(ko.performance.rt_press[idx], 35);
            assert_eq!(ko.performance.rt_lift[idx], 35);
            assert!(ko.performance.rt_on(idx));
        }
        // Group 3 (5,6,Z,R -> 31,37,16,26): 0.40 mm + RT 0.30/0.30
        for idx in [31usize, 37, 16, 26] {
            assert_eq!(ko.performance.actuation[idx], 40);
            assert_eq!(ko.performance.rt_press[idx], 30);
            assert_eq!(ko.performance.rt_lift[idx], 30);
            assert!(ko.performance.rt_on(idx));
        }
        // Group 4 (W,A,S,D -> 14,9,15,21): 0.40 mm + RT 0.25/0.25
        for idx in [14usize, 9, 15, 21] {
            assert_eq!(ko.performance.actuation[idx], 40);
            assert_eq!(ko.performance.rt_press[idx], 25);
            assert_eq!(ko.performance.rt_lift[idx], 25);
            assert!(ko.performance.rt_on(idx));
        }
        // Group 5 (Enter=81, Esc=1, Tab=2, H=39, Caps=3, WinL=17): 2.00 mm + RT off
        for idx in [81usize, 1, 2, 39, 3, 17] {
            assert_eq!(ko.performance.actuation[idx], 200);
            assert!(!ko.performance.rt_on(idx));
        }
        // Group 6 (e.g. Space=41): 1.20 mm + RT off
        assert_eq!(ko.performance.actuation[41], 120);
        assert!(!ko.performance.rt_on(41));
    }

    #[test]
    fn exe_matching_ignores_case_and_path() {
        let mut profile = GameProfile::default();
        profile.exe = "VALORANT-Win64-Shipping.exe".into();
        assert!(profile.matches_exe(r"C:\Games\VALORANT\live\VALORANT-Win64-Shipping.exe"));
        assert!(!profile.matches_exe(r"C:\Games\Other\other.exe"));

        let file = ProfilesFile::default();
        let dev = file.match_exe(r"C:\Program Files\Microsoft VS Code\Code.exe").unwrap();
        assert_eq!(dev.name, "Geliştirme / Çalışma Modu");
        assert!(dev.fn_productivity);
        assert!(file.match_exe("chrome.exe").is_some());
        assert!(file.match_exe("WindowsTerminal.exe").is_some());
        assert!(file.match_exe("explorer.exe").is_some());
        let prod_acts = productivity_fn_actions();
        assert_eq!(prod_acts.len(), 24);
    }

    #[test]
    fn tachyon_mode_saves_and_restores_previous_lighting_and_mode() {
        let file = ProfilesFile::default();
        let cs2 = file.match_exe("cs2.exe").unwrap();
        assert!(cs2.tachyon_mode);
        let ko = file.match_exe("KnightOnLine.exe").unwrap();
        assert!(!ko.tachyon_mode);
        let def = file.default_profile().unwrap();
        assert!(!def.tachyon_mode);

        let original_light = Lighting {
            effect: 4, // Wave
            speed: 4,
            bright: 4,
            rainbow: true,
            option: 1,
            rgb: [56, 189, 248],
        };
        let original_mode = DynamicRgbMode::WasapiVisualizer;

        let mut tachyon = TachyonState::default();
        let (static_light, static_mode) = tachyon
            .enable(&original_light, original_mode, [0xA8, 0x55, 0xF7])
            .expect("enabling tachyon should return static lighting");
        assert!(tachyon.enabled);
        assert_eq!(static_light.effect, 1); // Static
        assert!(!static_light.rainbow);
        assert_eq!(static_light.speed, 0);
        assert_eq!(static_mode, DynamicRgbMode::HardwareEffect);

        let (restored_light, restored_mode) = tachyon
            .disable()
            .expect("disabling tachyon should restore original state");
        assert!(!tachyon.enabled);
        assert_eq!(restored_light, original_light);
        assert_eq!(restored_mode, original_mode);
    }

    #[test]
    fn tachyon_pauses_and_restores_dynamic_effect_mode() {
        let mut tachyon = TachyonState::default();
        let light = Lighting::default();
        let (_, paused_mode) = tachyon
            .enable(&light, DynamicRgbMode::WasapiVisualizer, [0xA8, 0x55, 0xF7])
            .unwrap();
        assert_eq!(paused_mode, DynamicRgbMode::HardwareEffect);
        assert!(tachyon.enabled);

        let (_, resumed_mode) = tachyon.disable().unwrap();
        assert!(!tachyon.enabled);
        assert_eq!(resumed_mode, DynamicRgbMode::WasapiVisualizer);
    }

    #[test]
    fn rappy_snappy_prioritizes_deeper_key_without_null_bind() {
        let perf = Performance::default();
        let cfg = RappySnappyConfig {
            enabled: true,
            pairs: vec![(9, 21)], // A and D
        };
        let mut live = [0u16; MATRIX_SIZE];
        live[9] = 180;
        live[21] = 95;
        let res = evaluate_rappy_snappy(&cfg, &live, &perf);
        assert_eq!(res[0].winner, Some(9));

        live[21] = 240;
        let res2 = evaluate_rappy_snappy(&cfg, &live, &perf);
        assert_eq!(res2[0].winner, Some(21));
    }

    #[test]
    fn top_deadzone_and_response_curve_filter_and_shape() {
        let aggressive = KeyCurveSetting {
            top_deadzone: 15,
            curve: ResponseCurve::AggressiveSpeed,
        };
        let soft = KeyCurveSetting {
            top_deadzone: 25,
            curve: ResponseCurve::AntiFatfinger,
        };
        // Resting weight under 0.15 mm must read as 0
        assert_eq!(apply_curve_and_top_deadzone(12, 20, &aggressive).0, 0);
        // Safe actuation is never shallower than top_deadzone + 5
        assert_eq!(apply_curve_and_top_deadzone(100, 10, &soft).1, 30);
        let (v_fast, _) = apply_curve_and_top_deadzone(120, 40, &aggressive);
        let (v_slow, _) = apply_curve_and_top_deadzone(120, 40, &soft);
        assert!(v_fast > v_slow);
    }

    #[test]
    fn schema_upgrade_drops_legacy_racing_analog_profile() {
        let legacy = GameProfile {
            name: "Forza Horizon 5 (Analog)".into(),
            exe: "ForzaHorizon5.exe".into(),
            ..Default::default()
        };
        let mut file = ProfilesFile {
            schema_version: 7,
            profiles: vec![ko_rogue_archer_profile(), legacy],
        };
        file.ensure_defaults();
        assert_eq!(file.schema_version, 8);
        assert!(file
            .profiles
            .iter()
            .all(|p| !p.name.contains("Forza")));
    }
}
