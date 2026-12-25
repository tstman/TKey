//! Compact single-line shareable profile codec (`KB900L:<compressed_base64>`)
//! using dependency-free LZSS compression + CRC32 integrity verification + URL-safe Base64.

use serde::{Deserialize, Serialize};

use crate::config::profile::GameProfile;

const PREFIX: &str = "KB900L:";
const MAGIC: [u8; 2] = *b"K9";
const MAX_DECOMPRESSED_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ShareEnvelope {
    v: u8,
    profile: GameProfile,
}

pub fn encode_profile_share_code(profile: &GameProfile) -> Result<String, String> {
    let mut clean = profile.clone();
    clean.builtin = false;
    clean.is_default = false;
    let env = ShareEnvelope {
        v: 1,
        profile: clean,
    };
    let json = serde_json::to_vec(&env)
        .map_err(|e| format!("Profil JSON olarak kodlanamadı: {e}"))?;
    let crc = crc32(&json);
    let compressed = lzss_compress(&json);

    let mut packet = Vec::with_capacity(10 + compressed.len());
    packet.extend_from_slice(&MAGIC);
    packet.extend_from_slice(&crc.to_le_bytes());
    packet.extend_from_slice(&(json.len() as u32).to_le_bytes());
    packet.extend_from_slice(&compressed);

    Ok(format!("{PREFIX}{}", base64url_encode(&packet)))
}

pub fn decode_profile_share_code(code: &str) -> Result<GameProfile, String> {
    let trimmed = code.trim();
    let payload_b64 = trimmed
        .strip_prefix(PREFIX)
        .or_else(|| trimmed.strip_prefix("kb900l:"))
        .ok_or_else(|| "Geçersiz paylaşım kodu: 'KB900L:' öneki bulunamadı.".to_string())?;

    let packet = base64url_decode(payload_b64)?;
    if packet.len() < 11 || packet[0..2] != MAGIC {
        return Err("Geçersiz paylaşım kodu başlığı veya eksik veri.".into());
    }
    let expected_crc = u32::from_le_bytes([packet[2], packet[3], packet[4], packet[5]]);
    let orig_len = u32::from_le_bytes([packet[6], packet[7], packet[8], packet[9]]) as usize;
    if orig_len == 0 || orig_len > MAX_DECOMPRESSED_BYTES {
        return Err("Paylaşım kodundaki profil boyutu geçersiz.".into());
    }

    let decompressed = lzss_decompress(&packet[10..], orig_len)?;
    if crc32(&decompressed) != expected_crc {
        return Err("Paylaşım kodu bozulmuş (CRC32 bütünlük doğrulaması başarısız).".into());
    }

    let mut env: ShareEnvelope = serde_json::from_slice(&decompressed)
        .map_err(|e| format!("Paylaşım kodu profili çözülemedi: {e}"))?;
    if env.v == 0 || env.v > 2 {
        return Err(format!("Desteklenmeyen paylaşım kodu sürümü: v{}", env.v));
    }
    env.profile.builtin = false;
    env.profile.is_default = false;
    env.profile.validate()?;
    Ok(env.profile)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// Simple flagged LZSS (8-bit control byte: bit=1 -> 2B backreference `(dist:12, len:4)` where len=3..18; bit=0 -> literal).
fn lzss_compress(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        let flag_pos = out.len();
        out.push(0u8);
        let mut flags = 0u8;
        for bit in 0..8 {
            if i >= input.len() {
                break;
            }
            let win_start = i.saturating_sub(4095);
            let mut best_dist = 0usize;
            let mut best_len = 0usize;
            let max_len = (input.len() - i).min(18);
            if max_len >= 3 {
                let b0 = input[i];
                let b1 = input[i + 1];
                let b2 = input[i + 2];
                for j in (win_start..i).rev() {
                    if input[j] == b0 && input[j + 1] == b1 && input[j + 2] == b2 {
                        let mut mlen = 3usize;
                        while mlen < max_len && input[j + mlen] == input[i + mlen] {
                            mlen += 1;
                        }
                        if mlen > best_len {
                            best_len = mlen;
                            best_dist = i - j;
                            if best_len == 18 {
                                break;
                            }
                        }
                    }
                }
            }
            if best_len >= 3 && best_dist >= 1 {
                flags |= 1 << bit;
                let encoded = (((best_dist - 1) as u16) << 4) | ((best_len - 3) as u16);
                out.extend_from_slice(&encoded.to_le_bytes());
                i += best_len;
            } else {
                out.push(input[i]);
                i += 1;
            }
        }
        out[flag_pos] = flags;
    }
    out
}

fn lzss_decompress(input: &[u8], expected_len: usize) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(expected_len);
    let mut pos = 0usize;
    while pos < input.len() && out.len() < expected_len {
        let flags = input[pos];
        pos += 1;
        for bit in 0..8 {
            if out.len() >= expected_len || pos >= input.len() {
                break;
            }
            if (flags & (1 << bit)) != 0 {
                if pos + 2 > input.len() {
                    return Err("Paylaşım kodu sıkıştırma akışı kesilmiş.".into());
                }
                let raw = u16::from_le_bytes([input[pos], input[pos + 1]]);
                pos += 2;
                let dist = ((raw >> 4) as usize) + 1;
                let len = ((raw & 0x0F) as usize) + 3;
                if dist > out.len() {
                    return Err("Paylaşım kodu sıkıştırma referansı geçersiz.".into());
                }
                for _ in 0..len {
                    if out.len() >= expected_len {
                        break;
                    }
                    let b = out[out.len() - dist];
                    out.push(b);
                }
            } else {
                out.push(input[pos]);
                pos += 1;
            }
        }
    }
    if out.len() != expected_len {
        return Err("Paylaşım kodu açılan boyutu beklenenden farklı.".into());
    }
    Ok(out)
}

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity((data.len() * 4).div_ceil(3));
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i] as u32;
        let b1 = if i + 1 < data.len() { data[i + 1] as u32 } else { 0 };
        let b2 = if i + 2 < data.len() { data[i + 2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        if i + 1 < data.len() {
            out.push(B64_ALPHABET[((n >> 6) & 0x3F) as usize] as char);
        }
        if i + 2 < data.len() {
            out.push(B64_ALPHABET[(n & 0x3F) as usize] as char);
        }
        i += 3;
    }
    out
}

fn base64url_decode(s: &str) -> Result<Vec<u8>, String> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace() && *c != '=').collect();
    if clean.is_empty() {
        return Err("Paylaşım kodu boş.".into());
    }
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let mut acc = 0u32;
    let mut bits = 0u8;
    for ch in clean.bytes() {
        let val = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a' + 26,
            b'0'..=b'9' => ch - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return Err("Paylaşım kodunda geçersiz Base64 karakteri var.".into()),
        };
        acc = (acc << 6) | (val as u32);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::profile::{ko_rogue_archer_profile, KeyCurveSetting, ResponseCurve};

    #[test]
    fn profile_share_code_roundtrip_and_compression_ratio() {
        let mut prof = ko_rogue_archer_profile();
        prof.rappy_snappy.enabled = true;
        prof.key_curves.insert(
            9,
            KeyCurveSetting {
                top_deadzone: 10,
                curve: ResponseCurve::AggressiveSpeed,
            },
        );
        let raw_json = serde_json::to_vec(&prof).unwrap();
        let code = encode_profile_share_code(&prof).unwrap();
        assert!(code.starts_with("KB900L:"));
        // LZSS compression over repetitive 126-element tables significantly shrinks payload
        assert!(
            code.len() < raw_json.len(),
            "encoded len {} should be smaller than raw JSON {}",
            code.len(),
            raw_json.len()
        );

        let decoded = decode_profile_share_code(&code).unwrap();
        assert_eq!(decoded.name, prof.name);
        assert_eq!(decoded.rate, prof.rate);
        assert_eq!(decoded.performance.actuation[19], 25);
        assert!(decoded.rappy_snappy.enabled);
        assert_eq!(
            decoded.key_curves.get(&9).unwrap().curve,
            ResponseCurve::AggressiveSpeed
        );
    }

    #[test]
    fn share_code_rejects_corrupt_checksum_and_prefix() {
        assert!(decode_profile_share_code("INVALID:abc").is_err());
        let prof = ko_rogue_archer_profile();
        let mut code = encode_profile_share_code(&prof).unwrap();
        // Flip the last character to corrupt CRC / stream
        let last = code.pop().unwrap();
        code.push(if last == 'A' { 'B' } else { 'A' });
        assert!(decode_profile_share_code(&code).is_err());
    }
}
