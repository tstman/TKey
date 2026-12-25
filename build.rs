//! Generates the multi-resolution TKey `.ico` icon (obsidian `#0B0D11` keycap + `#FACC15` amber switch & `TK` monogram)
//! and embeds a native Windows COFF `.rsrc` section into `TKey.exe` without external tools.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") {
        return;
    }

    let sizes = [16usize, 32, 48, 256];
    let mut dibs = Vec::with_capacity(sizes.len());
    for &sz in &sizes {
        let rgba = render_tkey_icon(sz);
        dibs.push((sz, make_dib(&rgba, sz)));
    }

    // Write standalone assets/tkey.ico for tray / desktop shortcuts / verification
    if let Ok(manifest) = env::var("CARGO_MANIFEST_DIR") {
        let assets_dir = PathBuf::from(manifest).join("assets");
        let _ = fs::create_dir_all(&assets_dir);
        let old_ico = assets_dir.join("tahakey.ico");
        if old_ico.exists() {
            let _ = fs::remove_file(&old_ico);
        }
        let ico_path = assets_dir.join("tkey.ico");
        let ico_bytes = build_ico_file(&dibs);
        let _ = fs::write(&ico_path, &ico_bytes);
    }

    // Build native COFF object (.rsrc section) + archive for rust-lld
    if let Ok(out_dir) = env::var("OUT_DIR") {
        let obj = build_rsrc_coff(&dibs);
        let obj_path = PathBuf::from(&out_dir).join("tkey_icon.o");
        fs::write(&obj_path, &obj).expect("failed to write tkey_icon.o");
        println!("cargo:rustc-link-arg={}", obj_path.display());
    }
}

/// Renders an obsidian `#0B0D11` keycap tile with `#FACC15` amber magnetic switch accents & crisp `TK` monogram.
fn render_tkey_icon(sz: usize) -> Vec<[u8; 4]> {
    let mut buf = vec![[0u8; 4]; sz * sz];
    let s = sz as f32;
    let r = s * 0.20;
    let pad = s * 0.05;

    for y in 0..sz {
        for x in 0..sz {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;

            // Signed distance to rounded rectangle
            let cx = px - s * 0.5;
            let cy = py - s * 0.5;
            let half = s * 0.5 - pad - r;
            let qx = cx.abs() - half;
            let qy = cy.abs() - half;
            let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;

            if dist > 0.75 {
                continue;
            }
            let aa = (0.75 - dist).clamp(0.0, 1.0);

            // Obsidian background gradient + subtle border highlight
            let border = dist > -(s * 0.065).max(1.2);
            let mut col = if border {
                [0x2A, 0x31, 0x42, 255]
            } else {
                let t = (py / s).clamp(0.0, 1.0);
                [
                    (11.0 + t * 10.0) as u8,
                    (13.0 + t * 12.0) as u8,
                    (17.0 + t * 16.0) as u8,
                    255,
                ]
            };

            // Inner magnetic switch frame accent bar at top
            let nx = px / s;
            let ny = py / s;
            if (0.20..=0.80).contains(&nx) && (0.16..=0.22).contains(&ny) {
                col = [0xFA, 0xCC, 0x15, 255];
            }
            // Bottom cyan/ice rapid-trigger indicator dot bar
            if (0.34..=0.66).contains(&nx) && (0.80..=0.85).contains(&ny) {
                col = [0x38, 0xBD, 0xF8, 255];
            }

            // Crisp vector "TK" monogram inside [0.20..0.82, 0.30..0.73]
            let in_t_top = (0.20..=0.47).contains(&nx) && (0.31..=0.40).contains(&ny);
            let in_t_stem = (0.29..=0.38).contains(&nx) && (0.31..=0.72).contains(&ny);
            let in_k_stem = (0.53..=0.62).contains(&nx) && (0.31..=0.72).contains(&ny);
            // Upper and lower diagonals of 'K'
            let k_dx = nx - 0.61;
            let k_up = k_dx >= 0.0
                && (0.31..=0.52).contains(&ny)
                && ((ny - 0.51) + k_dx * 1.05).abs() <= 0.068;
            let k_dn = k_dx >= 0.0
                && (0.50..=0.72).contains(&ny)
                && ((ny - 0.51) - k_dx * 1.05).abs() <= 0.068;

            if in_t_top || in_t_stem || in_k_stem || k_up || k_dn {
                col = [0xFA, 0xCC, 0x15, 255]; // #FACC15 Wootility/TKey Amber
            }

            col[3] = (aa * 255.0).round() as u8;
            buf[y * sz + x] = col;
        }
    }
    buf
}

fn make_dib(rgba: &[[u8; 4]], sz: usize) -> Vec<u8> {
    let and_row_bytes = sz.div_ceil(32) * 4;
    let and_bytes = and_row_bytes * sz;
    let xor_bytes = sz * sz * 4;

    let mut out = Vec::with_capacity(40 + xor_bytes + and_bytes);
    // BITMAPINFOHEADER (40 bytes)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(sz as i32).to_le_bytes());
    out.extend_from_slice(&((sz * 2) as i32).to_le_bytes()); // height * 2 (XOR + AND)
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // 32 bpp BGRA
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&((xor_bytes + and_bytes) as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    // Bottom-up BGRA rows
    for y in (0..sz).rev() {
        for x in 0..sz {
            let [r, g, b, a] = rgba[y * sz + x];
            out.extend_from_slice(&[b, g, r, a]);
        }
    }
    // AND mask (0 = use per-pixel alpha channel)
    out.resize(out.len() + and_bytes, 0);
    out
}

fn build_ico_file(dibs: &[(usize, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = ICO
    out.extend_from_slice(&(dibs.len() as u16).to_le_bytes());

    let mut offset = 6 + dibs.len() * 16;
    for (sz, dib) in dibs {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        out.push(dim);
        out.push(dim);
        out.push(0); // color count
        out.push(0); // reserved
        out.extend_from_slice(&1u16.to_le_bytes()); // planes
        out.extend_from_slice(&32u16.to_le_bytes()); // bpp
        out.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += dib.len();
    }
    for (_, dib) in dibs {
        out.extend_from_slice(dib);
    }
    out
}

/// Builds a valid Win64 AMD64 COFF object containing `.rsrc` (`RT_ICON=3` & `RT_GROUP_ICON=14`)
/// with `IMAGE_REL_AMD64_ADDR32NB` relocations so `rust-lld` merges the icon natively into PE `.rsrc`.
fn build_rsrc_coff(dibs: &[(usize, Vec<u8>)]) -> Vec<u8> {
    let n = dibs.len();
    let mut rsrc = Vec::new();
    let mut reloc_offsets = Vec::new();

    let push_dir = |buf: &mut Vec<u8>, id_count: u16| {
        buf.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
        buf.extend_from_slice(&0u32.to_le_bytes()); // TimeDateStamp
        buf.extend_from_slice(&0u16.to_le_bytes()); // MajorVersion
        buf.extend_from_slice(&0u16.to_le_bytes()); // MinorVersion
        buf.extend_from_slice(&0u16.to_le_bytes()); // NumberOfNamedEntries
        buf.extend_from_slice(&id_count.to_le_bytes()); // NumberOfIdEntries
    };

    // Layout:
    // Root Dir (16 + 2*8 = 32): types RT_ICON (3) and RT_GROUP_ICON (14)
    let root_off = 0u32;
    let type_icon_dir_off = 32u32; // RT_ICON dir: 16 + n*8
    let type_grp_dir_off = type_icon_dir_off + 16 + (n as u32) * 8; // RT_GROUP_ICON dir: 16 + 1*8 = 24
    let lang_dirs_off = type_grp_dir_off + 24; // (n + 1) lang dirs, each 24 bytes
    let data_entries_off = lang_dirs_off + ((n as u32) + 1) * 24; // (n + 1) * 16 bytes
    let payloads_off = data_entries_off + ((n as u32) + 1) * 16;

    // 1. Root dir
    push_dir(&mut rsrc, 2);
    rsrc.extend_from_slice(&3u32.to_le_bytes()); // RT_ICON = 3
    rsrc.extend_from_slice(&(0x8000_0000 | type_icon_dir_off).to_le_bytes());
    rsrc.extend_from_slice(&14u32.to_le_bytes()); // RT_GROUP_ICON = 14
    rsrc.extend_from_slice(&(0x8000_0000 | type_grp_dir_off).to_le_bytes());
    let _ = root_off;

    // 2. RT_ICON name/id dir (IDs 1..=n)
    push_dir(&mut rsrc, n as u16);
    for i in 0..n {
        let lang_dir = lang_dirs_off + (i as u32) * 24;
        rsrc.extend_from_slice(&((i + 1) as u32).to_le_bytes());
        rsrc.extend_from_slice(&(0x8000_0000 | lang_dir).to_le_bytes());
    }

    // 3. RT_GROUP_ICON name/id dir (ID 1)
    push_dir(&mut rsrc, 1);
    let grp_lang_dir = lang_dirs_off + (n as u32) * 24;
    rsrc.extend_from_slice(&1u32.to_le_bytes());
    rsrc.extend_from_slice(&(0x8000_0000 | grp_lang_dir).to_le_bytes());

    // 4. Language dirs (0x0409 / neutral 0x0000) -> data entries
    for i in 0..=n {
        push_dir(&mut rsrc, 1);
        let de_off = data_entries_off + (i as u32) * 16;
        rsrc.extend_from_slice(&0x0409u32.to_le_bytes());
        rsrc.extend_from_slice(&de_off.to_le_bytes());
    }

    // Build GRPICONDIR payload
    let mut grp_payload = Vec::with_capacity(6 + n * 14);
    grp_payload.extend_from_slice(&0u16.to_le_bytes());
    grp_payload.extend_from_slice(&1u16.to_le_bytes());
    grp_payload.extend_from_slice(&(n as u16).to_le_bytes());
    for (i, (sz, dib)) in dibs.iter().enumerate() {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        grp_payload.push(dim);
        grp_payload.push(dim);
        grp_payload.push(0);
        grp_payload.push(0);
        grp_payload.extend_from_slice(&1u16.to_le_bytes());
        grp_payload.extend_from_slice(&32u16.to_le_bytes());
        grp_payload.extend_from_slice(&(dib.len() as u32).to_le_bytes());
        grp_payload.extend_from_slice(&((i + 1) as u16).to_le_bytes());
    }

    // 5. Data entries + accumulate payloads
    let mut cur_payload_off = payloads_off;
    for (_, dib) in dibs {
        let off_field = rsrc.len() as u32;
        reloc_offsets.push(off_field);
        rsrc.extend_from_slice(&cur_payload_off.to_le_bytes()); // OffsetToData (relocated!)
        rsrc.extend_from_slice(&(dib.len() as u32).to_le_bytes()); // Size
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // CodePage
        rsrc.extend_from_slice(&0u32.to_le_bytes()); // Reserved
        cur_payload_off += ((dib.len() as u32) + 3) & !3;
    }
    // Group icon data entry
    let grp_off_field = rsrc.len() as u32;
    reloc_offsets.push(grp_off_field);
    rsrc.extend_from_slice(&cur_payload_off.to_le_bytes());
    rsrc.extend_from_slice(&(grp_payload.len() as u32).to_le_bytes());
    rsrc.extend_from_slice(&0u32.to_le_bytes());
    rsrc.extend_from_slice(&0u32.to_le_bytes());

    assert_eq!(rsrc.len() as u32, payloads_off);

    // 6. Write padded payloads
    for (_, dib) in dibs {
        rsrc.extend_from_slice(dib);
        while rsrc.len() % 4 != 0 {
            rsrc.push(0);
        }
    }
    rsrc.extend_from_slice(&grp_payload);
    while rsrc.len() % 4 != 0 {
        rsrc.push(0);
    }

    // Encode COFF file:
    // 20B file header + 40B section header + rsrc bytes + relocs (10B each) + 1 symbol (18B) + 4B string table
    let sec_data_off = 20u32 + 40u32;
    let reloc_off = sec_data_off + rsrc.len() as u32;
    let symtab_off = reloc_off + (reloc_offsets.len() as u32) * 10;

    let mut coff = Vec::with_capacity(symtab_off as usize + 22);
    // File header
    coff.extend_from_slice(&0x8664u16.to_le_bytes()); // IMAGE_FILE_MACHINE_AMD64
    coff.extend_from_slice(&1u16.to_le_bytes()); // NumberOfSections
    coff.extend_from_slice(&0u32.to_le_bytes());
    coff.extend_from_slice(&symtab_off.to_le_bytes());
    coff.extend_from_slice(&1u32.to_le_bytes()); // NumberOfSymbols
    coff.extend_from_slice(&0u16.to_le_bytes()); // SizeOfOptionalHeader
    coff.extend_from_slice(&0u16.to_le_bytes()); // Characteristics

    // Section header ".rsrc\0\0\0"
    coff.extend_from_slice(b".rsrc\0\0\0");
    coff.extend_from_slice(&0u32.to_le_bytes()); // VirtualSize (0 in obj)
    coff.extend_from_slice(&0u32.to_le_bytes()); // VirtualAddress
    coff.extend_from_slice(&(rsrc.len() as u32).to_le_bytes()); // SizeOfRawData
    coff.extend_from_slice(&sec_data_off.to_le_bytes());
    coff.extend_from_slice(&reloc_off.to_le_bytes());
    coff.extend_from_slice(&0u32.to_le_bytes()); // PointerToLinenumbers
    coff.extend_from_slice(&(reloc_offsets.len() as u16).to_le_bytes());
    coff.extend_from_slice(&0u16.to_le_bytes()); // NumberOfLinenumbers
    // IMAGE_SCN_CNT_INITIALIZED_DATA (0x40) | IMAGE_SCN_MEM_READ (0x40000000)
    coff.extend_from_slice(&0x4000_0040u32.to_le_bytes());

    coff.extend_from_slice(&rsrc);

    // Relocations: IMAGE_REL_AMD64_ADDR32NB = 0x0003 pointing to symbol 0
    for r_va in reloc_offsets {
        coff.extend_from_slice(&r_va.to_le_bytes());
        coff.extend_from_slice(&0u32.to_le_bytes()); // SymbolTableIndex = 0
        coff.extend_from_slice(&0x0003u16.to_le_bytes()); // ADDR32NB
    }

    // Symbol 0: ".rsrc\0\0\0" at Section 1, Value 0, Static (3)
    coff.extend_from_slice(b".rsrc\0\0\0");
    coff.extend_from_slice(&0u32.to_le_bytes()); // Value
    coff.extend_from_slice(&1i16.to_le_bytes()); // SectionNumber = 1
    coff.extend_from_slice(&0u16.to_le_bytes()); // Type
    coff.push(3u8); // IMAGE_SYM_CLASS_STATIC
    coff.push(0u8); // NumberOfAuxSymbols

    // Empty string table (4 bytes = total size 4)
    coff.extend_from_slice(&4u32.to_le_bytes());
    coff
}
