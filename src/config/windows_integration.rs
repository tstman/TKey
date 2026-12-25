//! Windows startup registration (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`)
//! and one-click Desktop `.lnk` shortcut creation.

use std::path::PathBuf;

#[cfg(windows)]
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
#[cfg(windows)]
const VALUE_NAME: &str = "TKey";
#[cfg(windows)]
const LEGACY_VALUE_NAME: &str = "TahaKey";

#[cfg(windows)]
mod win_reg {
    use std::ffi::c_void;

    #[allow(clippy::upper_case_acronyms)]
    pub type HKEY = isize;
    pub const HKEY_CURRENT_USER: HKEY = -2147483647; // 0x80000001u32 as i32 as isize
    pub const KEY_READ: u32 = 0x20019;
    pub const KEY_SET_VALUE: u32 = 0x0002;
    pub const REG_SZ: u32 = 1;
    pub const ERROR_SUCCESS: i32 = 0;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        pub fn RegOpenKeyExW(
            hKey: HKEY,
            lpSubKey: *const u16,
            ulOptions: u32,
            samDesired: u32,
            phkResult: *mut HKEY,
        ) -> i32;
        pub fn RegQueryValueExW(
            hKey: HKEY,
            lpValueName: *const u16,
            lpReserved: *mut u32,
            lpType: *mut u32,
            lpData: *mut u8,
            lpcbData: *mut u32,
        ) -> i32;
        pub fn RegSetValueExW(
            hKey: HKEY,
            lpValueName: *const u16,
            Reserved: u32,
            dwType: u32,
            lpData: *const u8,
            cbData: u32,
        ) -> i32;
        pub fn RegDeleteValueW(hKey: HKEY, lpValueName: *const u16) -> i32;
        pub fn RegCloseKey(hKey: HKEY) -> i32;
    }

    pub fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    pub type _Unused = c_void;
}

#[cfg(windows)]
pub fn is_autostart_enabled() -> bool {
    use win_reg::*;
    let subkey = to_wide(RUN_SUBKEY);
    let val = to_wide(VALUE_NAME);
    let mut hkey: HKEY = 0;
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != ERROR_SUCCESS
        {
            return false;
        }
        let mut size = 0u32;
        let rc = RegQueryValueExW(
            hkey,
            val.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut size,
        );
        RegCloseKey(hkey);
        rc == ERROR_SUCCESS && size > 0
    }
}

#[cfg(windows)]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    use win_reg::*;
    let subkey = to_wide(RUN_SUBKEY);
    let val = to_wide(VALUE_NAME);
    let mut hkey: HKEY = 0;
    unsafe {
        let rc = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_READ | KEY_SET_VALUE,
            &mut hkey,
        );
        if rc != ERROR_SUCCESS {
            return Err(format!("Kayıt defteri açılamadı (Win32 hata: {rc})"));
        }
        // Clean up any legacy TahaKey startup entry on update or removal
        let _ = RegDeleteValueW(hkey, to_wide(LEGACY_VALUE_NAME).as_ptr());
        let res = if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Uygulama yolu bulunamadı: {e}"))?;
            let cmd = format!("\"{}\" --minimized", exe.display());
            let wide = to_wide(&cmd);
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            RegSetValueExW(
                hkey,
                val.as_ptr(),
                0,
                REG_SZ,
                bytes.as_ptr(),
                bytes.len() as u32,
            )
        } else {
            let del = RegDeleteValueW(hkey, val.as_ptr());
            if del == 2 { ERROR_SUCCESS } else { del } // ERROR_FILE_NOT_FOUND == 2 is fine
        };
        RegCloseKey(hkey);
        if res == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("Başlangıç kaydı güncellenemedi (Win32 hata: {res})"))
        }
    }
}

#[cfg(windows)]
pub fn create_desktop_shortcut() -> Result<PathBuf, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let exe = std::env::current_exe()
        .map_err(|e| format!("Uygulama yolu okunamadı: {e}"))?;
    let user_profile = std::env::var_os("USERPROFILE")
        .ok_or_else(|| "USERPROFILE ortam değişkeni bulunamadı.".to_string())?;
    let desktop = PathBuf::from(user_profile).join("Desktop");
    let link_path = desktop.join("TKey.lnk");

    let esc = |p: &std::path::Path| p.to_string_lossy().replace('\'', "''");
    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.Description = 'TKey — Havit Gamenote KB900L Saf Donanım Kontrol Merkezi'; \
         $s.Save()",
        esc(&link_path),
        esc(&exe),
        exe.parent().map(esc).unwrap_or_default()
    );

    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Kısayol oluşturulamadı: {e}"))?;

    if out.status.success() && link_path.exists() {
        Ok(link_path)
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        Err(format!("Masaüstü kısayolu oluşturulamadı: {}", stderr.trim()))
    }
}

#[cfg(not(windows))]
pub fn is_autostart_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool) -> Result<(), String> {
    Err("Yalnızca Windows'ta desteklenir.".into())
}

#[cfg(not(windows))]
pub fn create_desktop_shortcut() -> Result<PathBuf, String> {
    Err("Yalnızca Windows'ta desteklenir.".into())
}
