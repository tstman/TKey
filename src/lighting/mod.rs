//! Hardware lighting preview, JSON theme serializer and screen Ambilight helpers.

pub mod ambilight;
pub mod hw_preview;

#[cfg(windows)]
use std::ffi::c_void;
use std::path::PathBuf;

/// Native Windows Open File dialog (`GetOpenFileNameW` from `comdlg32.dll`) loaded dynamically.
/// Keeps `OFN_NOCHANGEDIR` set so working directories remain untouched.
#[cfg(windows)]
pub fn pick_open_file(title: &str, filter_pairs: &[(&str, &str)]) -> Result<Option<PathBuf>, String> {
    call_file_dialog(false, title, filter_pairs, None, None)
}

/// Native Windows Save File dialog (`GetSaveFileNameW` from `comdlg32.dll`) loaded dynamically.
#[cfg(windows)]
pub fn pick_save_file(
    title: &str,
    filter_pairs: &[(&str, &str)],
    default_name: Option<&str>,
    default_ext: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    call_file_dialog(true, title, filter_pairs, default_name, default_ext)
}

#[cfg(not(windows))]
pub fn pick_open_file(_title: &str, _filter_pairs: &[(&str, &str)]) -> Result<Option<PathBuf>, String> {
    Err("Dosya seçici yalnızca Windows'ta desteklenmektedir.".into())
}

#[cfg(not(windows))]
pub fn pick_save_file(
    _title: &str,
    _filter_pairs: &[(&str, &str)],
    _default_name: Option<&str>,
    _default_ext: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    Err("Dosya seçici yalnızca Windows'ta desteklenmektedir.".into())
}

#[cfg(windows)]
#[repr(C)]
struct OpenFileNameW {
    l_struct_size: u32,
    hwnd_owner: *mut c_void,
    h_instance: *mut c_void,
    lpstr_filter: *const u16,
    lpstr_custom_filter: *mut u16,
    n_max_cust_filter: u32,
    n_filter_index: u32,
    lpstr_file: *mut u16,
    n_max_file: u32,
    lpstr_file_title: *mut u16,
    n_max_file_title: u32,
    lpstr_initial_dir: *const u16,
    lpstr_title: *const u16,
    flags: u32,
    n_file_offset: u16,
    n_file_extension: u16,
    lpstr_def_ext: *const u16,
    l_cust_data: usize,
    lpfn_hook: *const c_void,
    lp_template_name: *const u16,
    pv_reserved: *mut c_void,
    dw_reserved: u32,
    flags_ex: u32,
}

#[cfg(windows)]
unsafe extern "system" {
    fn LoadLibraryA(lp_lib_file_name: *const u8) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *const c_void;
    fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
}

#[cfg(windows)]
fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn build_filter(pairs: &[(&str, &str)]) -> Vec<u16> {
    let mut w = Vec::new();
    for (desc, pat) in pairs {
        w.extend(desc.encode_utf16());
        w.push(0);
        w.extend(pat.encode_utf16());
        w.push(0);
    }
    w.push(0);
    w
}

#[cfg(windows)]
fn call_file_dialog(
    save: bool,
    title: &str,
    filter_pairs: &[(&str, &str)],
    default_name: Option<&str>,
    default_ext: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    let mut file_buf = vec![0u16; 1024];
    if let Some(name) = default_name {
        let encoded: Vec<u16> = name.encode_utf16().collect();
        let copy_len = encoded.len().min(file_buf.len() - 1);
        file_buf[..copy_len].copy_from_slice(&encoded[..copy_len]);
    }
    let filter_w = build_filter(filter_pairs);
    let title_w = to_wide_nul(title);
    let def_ext_w = default_ext.map(to_wide_nul);

    unsafe {
        let hmod = LoadLibraryA(c"comdlg32.dll".as_ptr().cast());
        if hmod.is_null() {
            return Err("comdlg32.dll yüklenemedi.".into());
        }
        let proc_name = if save {
            c"GetSaveFileNameW"
        } else {
            c"GetOpenFileNameW"
        };
        let proc = GetProcAddress(hmod, proc_name.as_ptr().cast());
        if proc.is_null() {
            FreeLibrary(hmod);
            return Err("Windows dosya seçici API'si bulunamadı.".into());
        }
        type DialogFn = unsafe extern "system" fn(*mut OpenFileNameW) -> i32;
        let func: DialogFn = std::mem::transmute(proc);

        const OFN_OVERWRITEPROMPT: u32 = 0x0000_0002;
        const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
        const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
        const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;

        let mut ofn = OpenFileNameW {
            l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
            hwnd_owner: std::ptr::null_mut(),
            h_instance: std::ptr::null_mut(),
            lpstr_filter: filter_w.as_ptr(),
            lpstr_custom_filter: std::ptr::null_mut(),
            n_max_cust_filter: 0,
            n_filter_index: 1,
            lpstr_file: file_buf.as_mut_ptr(),
            n_max_file: file_buf.len() as u32,
            lpstr_file_title: std::ptr::null_mut(),
            n_max_file_title: 0,
            lpstr_initial_dir: std::ptr::null(),
            lpstr_title: title_w.as_ptr(),
            flags: if save {
                OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
            } else {
                OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR
            },
            n_file_offset: 0,
            n_file_extension: 0,
            lpstr_def_ext: def_ext_w
                .as_ref()
                .map(|v| v.as_ptr())
                .unwrap_or(std::ptr::null()),
            l_cust_data: 0,
            lpfn_hook: std::ptr::null(),
            lp_template_name: std::ptr::null(),
            pv_reserved: std::ptr::null_mut(),
            dw_reserved: 0,
            flags_ex: 0,
        };

        let ok = func(&mut ofn);
        FreeLibrary(hmod);
        if ok != 0 {
            let nul = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            let selected = String::from_utf16_lossy(&file_buf[..nul]);
            Ok(Some(PathBuf::from(selected)))
        } else {
            Ok(None)
        }
    }
}

#[cfg(all(test, windows, target_pointer_width = "64"))]
#[test]
fn open_file_name_struct_size_matches_win64_abi() {
    assert_eq!(std::mem::size_of::<OpenFileNameW>(), 152);
}
