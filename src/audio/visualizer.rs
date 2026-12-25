//! Passive Windows WASAPI Loopback spectrum analyzer (`0%` CPU idle sleep on silence).
//!
//! Captures only the default audio render endpoint mix (loopback) without hooks or
//! interacting with any game process, computing 15 logarithmic frequency bands (`20 Hz - 16 kHz`)
//! mapped onto the 15-column KB900L 65% matrix.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

use crate::config::{Keymap, MATRIX_SIZE};

pub const NUM_BANDS: usize = 15;

/// Log-spaced center frequencies (Hz) across the 15 keyboard columns (bass -> mid -> treble).
pub const BAND_FREQS_HZ: [f32; NUM_BANDS] = [
    45.0, 75.0, 120.0, 190.0, 290.0, 440.0, 660.0, 980.0, 1450.0, 2150.0, 3200.0, 4700.0, 6800.0,
    9800.0, 14000.0,
];

#[derive(Clone, Debug)]
pub struct AudioFrame {
    pub bands: [f32; NUM_BANDS],
    pub silent: bool,
}

impl Default for AudioFrame {
    fn default() -> Self {
        Self {
            bands: [0.0; NUM_BANDS],
            silent: true,
        }
    }
}

pub struct AudioVisualizer {
    rx: Receiver<AudioFrame>,
    enabled: Arc<AtomicBool>,
    pub latest: AudioFrame,
    pub available: bool,
}

impl AudioVisualizer {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::sync_channel::<AudioFrame>(2);
        let enabled = Arc::new(AtomicBool::new(false));
        let enabled_bg = Arc::clone(&enabled);

        std::thread::Builder::new()
            .name("kb900l-wasapi".into())
            .spawn(move || wasapi_loop(enabled_bg, tx))
            .ok();

        Self {
            rx,
            enabled,
            latest: AudioFrame::default(),
            available: cfg!(windows),
        }
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
    }

    pub fn poll(&mut self) -> &AudioFrame {
        while let Ok(frame) = self.rx.try_recv() {
            self.latest = frame;
        }
        &self.latest
    }
}

/// Map `[f32; 15]` spectrum levels onto 67-key KB900L matrix using bottom->top peak gradient.
pub fn render_spectrum_colors(
    keymap: &Keymap,
    bands: &[f32; NUM_BANDS],
    bottom_rgb: [u8; 3],
    top_rgb: [u8; 3],
    gain: f32,
    idle_dim_pct: u8,
) -> Vec<[u8; 3]> {
    let mut out = vec![[0u8; 3]; MATRIX_SIZE];
    let dim = (idle_dim_pct as f32 / 100.0).clamp(0.0, 0.8);
    let max_rows = 5.0_f32;

    for key in &keymap.keys {
        let Some(idx) = key.idx else { continue };
        let i = idx as usize;
        if i >= MATRIX_SIZE {
            continue;
        }
        let col = ((key.x / 15.0) * ((NUM_BANDS - 1) as f32))
            .round()
            .clamp(0.0, (NUM_BANDS - 1) as f32) as usize;
        let energy = (bands[col] * gain).clamp(0.0, 1.0);

        // Row 4 is bottom (`h_from_bottom = 0..1`), row 0 is top (`h_from_bottom = 0.8..1.0`)
        let inv_row = (4u8.saturating_sub(key.row.min(4))) as f32;
        let low = inv_row / max_rows;
        let high = (inv_row + 1.0) / max_rows;
        let fill = ((energy - low) / (high - low)).clamp(0.0, 1.0);
        let grad_t = ((inv_row + 0.5) / max_rows).clamp(0.0, 1.0);

        let bar_col = [
            lerp_u8(bottom_rgb[0], top_rgb[0], grad_t),
            lerp_u8(bottom_rgb[1], top_rgb[1], grad_t),
            lerp_u8(bottom_rgb[2], top_rgb[2], grad_t),
        ];

        let lit = dim + (1.0 - dim) * fill;
        // If bar has zero energy in this cell, keep soft idle glow `bottom_rgb * dim`
        let base_c = if fill > 0.02 { bar_col } else { bottom_rgb };
        let mult = if fill > 0.02 { lit } else { dim };
        out[i] = [
            (base_c[0] as f32 * mult).round().clamp(0.0, 255.0) as u8,
            (base_c[1] as f32 * mult).round().clamp(0.0, 255.0) as u8,
            (base_c[2] as f32 * mult).round().clamp(0.0, 255.0) as u8,
        ];
    }
    out
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round().clamp(0.0, 255.0) as u8
}

/// Compute 15 logarithmic frequency band amplitudes (`0.0..=1.0`) from mono PCM samples.
pub fn analyze_spectrum(samples: &[f32], sample_rate: f32) -> ([f32; NUM_BANDS], bool) {
    let n = samples.len();
    if n < 32 || sample_rate <= 0.0 {
        return ([0.0; NUM_BANDS], true);
    }

    let mut rms_acc = 0.0_f32;
    for &s in samples {
        rms_acc += s * s;
    }
    let rms = (rms_acc / n as f32).sqrt();
    if rms < 0.0004 {
        return ([0.0; NUM_BANDS], true);
    }

    let mut bands = [0.0_f32; NUM_BANDS];
    let nf = n as f32;
    for (bi, &freq) in BAND_FREQS_HZ.iter().enumerate() {
        let clamped_f = freq.min(sample_rate * 0.45);
        let omega = 2.0 * std::f32::consts::PI * clamped_f / sample_rate;
        let coeff = 2.0 * omega.cos();
        let mut s_prev = 0.0_f32;
        let mut s_prev2 = 0.0_f32;
        for (k, &x) in samples.iter().enumerate() {
            // Hann window prevents spectral leakage
            let w = 0.5 * (1.0 - (2.0 * std::f32::consts::PI * k as f32 / (nf - 1.0)).cos());
            let s = x * w + coeff * s_prev - s_prev2;
            s_prev2 = s_prev;
            s_prev = s;
        }
        let power = (s_prev2 * s_prev2 + s_prev * s_prev - coeff * s_prev * s_prev2).max(0.0);
        let mag = (power.sqrt() / (nf * 0.25)).min(2.0);
        // Logarithmic perceptual compression + slight high-frequency presence tilt
        let tilt = 1.0 + (bi as f32 / (NUM_BANDS as f32)) * 1.4;
        bands[bi] = ((mag * tilt * 3.5).ln_1p() / 2.2).clamp(0.0, 1.0);
    }
    (bands, false)
}

#[cfg(windows)]
fn wasapi_loop(enabled: Arc<AtomicBool>, tx: mpsc::SyncSender<AudioFrame>) {
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_MULTITHREADED,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let mut smooth = [0.0_f32; NUM_BANDS];
    let mut ring: Vec<f32> = Vec::with_capacity(512);

    loop {
        if !enabled.load(Ordering::Relaxed) {
            smooth = [0.0; NUM_BANDS];
            let _ = tx.try_send(AudioFrame::default());
            std::thread::sleep(Duration::from_millis(160));
            continue;
        }

        unsafe {
            let Ok(enumerator): Result<IMMDeviceEnumerator, _> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
            else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eConsole) else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let Ok(client): Result<IAudioClient, _> = device.Activate(CLSCTX_ALL, None) else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let Ok(fmt_ptr) = client.GetMixFormat() else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let fmt: WAVEFORMATEX = *fmt_ptr;
            let sample_rate = fmt.nSamplesPerSec as f32;
            let channels = (fmt.nChannels as usize).max(1);
            let bits = fmt.wBitsPerSample;
            let is_float = fmt.wFormatTag == 3 || (fmt.wFormatTag == 0xFFFE && bits == 32);

            let init_res = client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                400_000, // 40 ms buffer
                0,
                fmt_ptr,
                None,
            );
            CoTaskMemFree(Some(fmt_ptr as *const _));
            if init_res.is_err() {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
            let Ok(capture): Result<IAudioCaptureClient, _> = client.GetService() else {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            if client.Start().is_err() {
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }

            let mut silence_ticks = 0u32;
            while enabled.load(Ordering::Relaxed) {
                let mut got_audio = false;
                loop {
                    let Ok(pkt_len) = capture.GetNextPacketSize() else {
                        break;
                    };
                    if pkt_len == 0 {
                        break;
                    }
                    let mut data_ptr = std::ptr::null_mut();
                    let mut num_frames = 0u32;
                    let mut flags = 0u32;
                    if capture
                        .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                        .is_err()
                    {
                        break;
                    }
                    let silent_flag = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0;
                    if !silent_flag && !data_ptr.is_null() && num_frames > 0 {
                        if is_float {
                            let slice = std::slice::from_raw_parts(
                                data_ptr as *const f32,
                                num_frames as usize * channels,
                            );
                            for frame in slice.chunks_exact(channels) {
                                let mono = frame.iter().sum::<f32>() / channels as f32;
                                ring.push(mono);
                            }
                            got_audio = true;
                        } else if bits == 16 {
                            let slice = std::slice::from_raw_parts(
                                data_ptr as *const i16,
                                num_frames as usize * channels,
                            );
                            for frame in slice.chunks_exact(channels) {
                                let mono = frame.iter().map(|&v| v as f32 / 32768.0).sum::<f32>()
                                    / channels as f32;
                                ring.push(mono);
                            }
                            got_audio = true;
                        }
                    }
                    let _ = capture.ReleaseBuffer(num_frames);
                }

                if ring.len() > 256 {
                    let drop_n = ring.len() - 256;
                    ring.drain(..drop_n);
                }

                if ring.len() >= 128 && got_audio {
                    let (raw_bands, silent) = analyze_spectrum(&ring, sample_rate);
                    if silent {
                        silence_ticks += 1;
                        for v in &mut smooth {
                            *v *= 0.65;
                        }
                    } else {
                        silence_ticks = 0;
                        for i in 0..NUM_BANDS {
                            let alpha = if raw_bands[i] > smooth[i] { 0.65 } else { 0.28 };
                            smooth[i] += (raw_bands[i] - smooth[i]) * alpha;
                        }
                    }
                    let _ = tx.try_send(AudioFrame {
                        bands: smooth,
                        silent: silent && smooth.iter().all(|&v| v < 0.02),
                    });
                } else {
                    silence_ticks += 1;
                    if silence_ticks > 3 {
                        for v in &mut smooth {
                            *v *= 0.60;
                        }
                        if smooth.iter().all(|&v| v < 0.01) {
                            smooth = [0.0; NUM_BANDS];
                            let _ = tx.try_send(AudioFrame::default());
                        }
                    }
                }

                // Auto idle sleep when audio is silent -> near 0% CPU
                if silence_ticks >= 10 {
                    std::thread::sleep(Duration::from_millis(80));
                } else {
                    std::thread::sleep(Duration::from_millis(28));
                }
            }
            let _ = client.Stop();
        }
    }

    #[allow(unreachable_code)]
    unsafe {
        CoUninitialize();
    }
}

#[cfg(not(windows))]
fn wasapi_loop(enabled: Arc<AtomicBool>, tx: mpsc::SyncSender<AudioFrame>) {
    loop {
        if !enabled.load(Ordering::Relaxed) {
            let _ = tx.try_send(AudioFrame::default());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrum_separates_bass_and_treble() {
        let sr = 48_000.0;
        let bass_pcm: Vec<f32> = (0..256)
            .map(|i| (2.0 * std::f32::consts::PI * 90.0 * (i as f32) / sr).sin() * 0.6)
            .collect();
        let (bass_bands, silent_b) = analyze_spectrum(&bass_pcm, sr);
        assert!(!silent_b);
        let bass_peak = bass_bands[0..4].iter().copied().fold(0.0_f32, f32::max);
        let treble_peak = bass_bands[11..15].iter().copied().fold(0.0_f32, f32::max);
        assert!(bass_peak > treble_peak + 0.15);

        let treble_pcm: Vec<f32> = (0..256)
            .map(|i| (2.0 * std::f32::consts::PI * 10_000.0 * (i as f32) / sr).sin() * 0.6)
            .collect();
        let (treble_bands, silent_t) = analyze_spectrum(&treble_pcm, sr);
        assert!(!silent_t);
        let treble_hi = treble_bands[12..15].iter().copied().fold(0.0_f32, f32::max);
        let treble_lo = treble_bands[0..3].iter().copied().fold(0.0_f32, f32::max);
        assert!(treble_hi > treble_lo + 0.15);

        let silence = vec![0.0_f32; 256];
        let (_, is_silent) = analyze_spectrum(&silence, sr);
        assert!(is_silent);
    }
}
