//! Dependency-free PKZIP archive exporter/importer & factory reset for `TahaKey_Data/`.
//! Produces standard Stored (`method = 0`) ZIP files with CRC32 verification compatible with
//! Windows Explorer, 7-Zip, and standard unzip tools.

use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{AppSettings, Paths};
use crate::config::profile::ProfilesFile;

pub fn export_data_zip(paths: &Paths, dest_zip: &Path) -> Result<usize, String> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    collect_files(&paths.data, "data", &mut files)?;
    collect_files(&paths.backups, "backups", &mut files)?;

    if files.is_empty() {
        return Err("Yedeklenecek yapılandırma dosyası bulunamadı.".into());
    }

    let archive = build_zip(&files);
    if let Some(parent) = dest_zip.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Hedef klasör oluşturulamadı: {e}"))?;
        }
    }
    fs::write(dest_zip, archive)
        .map_err(|e| format!("ZIP dosyası yazılamadı ({}): {e}", dest_zip.display()))?;
    Ok(files.len())
}

pub fn restore_data_zip(paths: &Paths, src_zip: &Path) -> Result<usize, String> {
    let raw = fs::read(src_zip)
        .map_err(|e| format!("ZIP dosyası okunamadı ({}): {e}", src_zip.display()))?;
    let entries = parse_zip(&raw)?;
    if entries.is_empty() {
        return Err("ZIP arşivi boş veya geçerli dosya içermiyor.".into());
    }
    paths.ensure()?;

    let mut restored = 0usize;
    for (rel_path, content) in entries {
        let safe_rel = sanitize_zip_rel(&rel_path)?;
        let target: PathBuf = if let Some(rest) = safe_rel.strip_prefix("data/") {
            paths.data.join(rest)
        } else if let Some(rest) = safe_rel.strip_prefix("backups/") {
            paths.backups.join(rest)
        } else {
            continue;
        };
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Klasör oluşturulamadı ({}): {e}", parent.display()))?;
        }
        fs::write(&target, &content)
            .map_err(|e| format!("Dosya geri yüklenemedi ({}): {e}", target.display()))?;
        restored += 1;
    }
    Ok(restored)
}

/// Resets user settings, profiles, and calibrated keymap override to clean factory defaults
/// while preserving initial hardware safety backups in `backups/`.
pub fn factory_reset_data(paths: &Paths) -> Result<(AppSettings, ProfilesFile), String> {
    paths.ensure()?;
    for f in [
        &paths.settings,
        &paths.data.join("config.json"),
        &paths.profiles,
        &paths.keymap_override,
    ] {
        if f.is_file() {
            let _ = fs::remove_file(f);
        }
    }
    let settings = AppSettings::default();
    let profiles = ProfilesFile::default();
    settings.save(paths)?;
    profiles.save(paths)?;
    Ok((settings, profiles))
}

fn collect_files(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    let entries = fs::read_dir(dir)
        .map_err(|e| format!("Klasör okunamadı ({}): {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if prefix == "data" && name == "logs" {
            continue;
        }
        let rel = format!("{prefix}/{name}");
        if path.is_dir() {
            collect_files(&path, &rel, out)?;
        } else if path.is_file() {
            if let Ok(bytes) = fs::read(&path) {
                out.push((rel, bytes));
            }
        }
    }
    Ok(())
}

fn sanitize_zip_rel(p: &str) -> Result<String, String> {
    let norm = p.replace('\\', "/");
    if norm.starts_with('/') || norm.contains(':') || norm.split('/').any(|c| c == "..") {
        return Err(format!("Güvenlik hatası: geçersiz ZIP dosya yolu ({p})"));
    }
    Ok(norm)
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

fn build_zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();

    for (name, data) in files {
        let local_off = out.len() as u32;
        let name_b = name.as_bytes();
        let crc = crc32(data);
        let len = data.len() as u32;

        // Local file header (30B + name)
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 filename flag
        out.extend_from_slice(&0u16.to_le_bytes()); // method = Store (0)
        out.extend_from_slice(&0u16.to_le_bytes()); // time
        out.extend_from_slice(&0x5421u16.to_le_bytes()); // date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_b);
        out.extend_from_slice(data);

        // Central directory header (46B + name)
        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0x0800u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0x5421u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&local_off.to_le_bytes());
        central.extend_from_slice(name_b);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);

    // End of Central Directory (22B)
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn parse_zip(buf: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos + 4 <= buf.len() {
        let sig = u32::from_le_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]);
        if sig != 0x0403_4B50 {
            break;
        }
        if pos + 30 > buf.len() {
            return Err("Bozuk ZIP başlığı.".into());
        }
        let method = u16::from_le_bytes([buf[pos + 8], buf[pos + 9]]);
        let expected_crc = u32::from_le_bytes([buf[pos + 14], buf[pos + 15], buf[pos + 16], buf[pos + 17]]);
        let comp_sz = u32::from_le_bytes([buf[pos + 18], buf[pos + 19], buf[pos + 20], buf[pos + 21]]) as usize;
        let name_len = u16::from_le_bytes([buf[pos + 26], buf[pos + 27]]) as usize;
        let extra_len = u16::from_le_bytes([buf[pos + 28], buf[pos + 29]]) as usize;
        let name_start = pos + 30;
        let data_start = name_start + name_len + extra_len;
        let data_end = data_start.saturating_add(comp_sz);
        if data_end > buf.len() {
            return Err("ZIP arşivi kesilmiş.".into());
        }
        if method != 0 {
            return Err(format!("Desteklenmeyen ZIP sıkıştırma yöntemi ({method})."));
        }
        let name = String::from_utf8_lossy(&buf[name_start..name_start + name_len]).into_owned();
        let data = buf[data_start..data_end].to_vec();
        if crc32(&data) != expected_crc {
            return Err(format!("ZIP içi dosya bozuk (CRC hatası): {name}"));
        }
        if !name.ends_with('/') {
            out.push((name, data));
        }
        pos = data_end;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_build_and_parse_roundtrip_verifies_crc() {
        let files = vec![
            ("data/settings.json".into(), br#"{"guide_mode":true}"#.to_vec()),
            ("data/profiles.json".into(), br#"{"profiles":[]}"#.to_vec()),
        ];
        let z = build_zip(&files);
        let parsed = parse_zip(&z).unwrap();
        assert_eq!(parsed, files);

        // Corrupt a payload byte -> CRC mismatch must error cleanly
        let mut bad = z.clone();
        bad[50] ^= 0xFF;
        assert!(parse_zip(&bad).is_err());
    }
}
