//! Foreground-program watcher for automatic game profiles.
//!
//! Polls every ~300 ms and debounces changes for two consecutive polls (about
//! 600 ms) so alt-tabbing does not thrash the keyboard with writes.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct ForegroundInfo {
    pub exe: String,
    pub exe_name: String,
    pub title: String,
    pub at: Instant,
}

pub struct WindowWatcher {
    rx: Receiver<ForegroundInfo>,
    stop: Arc<AtomicBool>,
}

impl WindowWatcher {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<ForegroundInfo>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        std::thread::Builder::new()
            .name("kb900l-foreground".into())
            .spawn(move || watch_loop(tx, stop_thread))
            .expect("could not start foreground watcher");
        Self { rx, stop }
    }

    pub fn poll(&self) -> Option<ForegroundInfo> {
        let mut latest = None;
        while let Ok(info) = self.rx.try_recv() {
            latest = Some(info);
        }
        latest
    }
}

impl Drop for WindowWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn watch_loop(tx: Sender<ForegroundInfo>, stop: Arc<AtomicBool>) {
    let own_pid = std::process::id();
    let own_name = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "TahaKey.exe".to_string());
    let mut candidate = String::new();
    let mut candidate_name = String::new();
    let mut candidate_title = String::new();
    let mut candidate_count = 0u32;
    let mut last_sent = String::new();
    let mut first = true;
    // Opening a process handle every 300 ms is needless noise for EDR/anti-cheat
    // tooling: the image path of a PID never changes, so it is cached.
    let mut exe_cache: Option<(u32, String)> = None;

    while !stop.load(Ordering::Relaxed) {
        let (exe, exe_name, title) = foreground_process(own_pid, &mut exe_cache);
        if exe == candidate {
            candidate_count = candidate_count.saturating_add(1);
        } else {
            candidate = exe;
            candidate_name = exe_name;
            candidate_title = title;
            candidate_count = 1;
        }
        // Ignore our own window entirely: configuring the app should not end the
        // active game profile. Compare against the real executable name instead
        // of a hard-coded development binary name.
        let own = !candidate_name.is_empty() && candidate_name.eq_ignore_ascii_case(&own_name);
        if !own && !candidate_name.is_empty() && candidate_count >= 2 && (first || candidate != last_sent) {
            first = false;
            last_sent = candidate.clone();
            let _ = tx.send(ForegroundInfo {
                exe: candidate.clone(),
                exe_name: candidate_name.clone(),
                title: candidate_title.clone(),
                at: Instant::now(),
            });
        }
        for _ in 0..6 {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Marker reported when the foreground window belongs to a process whose image
/// path cannot be read (protected / anti-cheat guarded). Consumers must treat it
/// as "unknown, assume competitive" rather than as a harmless application.
pub const UNREADABLE_FOREGROUND: &str = "<protected-process>";

fn foreground_process(
    own_pid: u32,
    exe_cache: &mut Option<(u32, String)>,
) -> (String, String, String) {
    #[cfg(windows)]
    unsafe {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
        };

        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return (String::new(), String::new(), String::new());
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == own_pid {
            return (String::new(), String::new(), String::new());
        }
        let mut title_buf = [0u16; 512];
        let title_len = GetWindowTextW(hwnd, &mut title_buf).max(0) as usize;
        let title = String::from_utf16_lossy(&title_buf[..title_len.min(title_buf.len())]);

        let mut exe = match exe_cache {
            Some((cached_pid, cached_exe)) if *cached_pid == pid => cached_exe.clone(),
            _ => String::new(),
        };
        if exe.is_empty() {
            if let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut buf = [0u16; 1024];
                let mut size = buf.len() as u32;
                if QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_WIN32,
                    PWSTR(buf.as_mut_ptr()),
                    &mut size,
                )
                .is_ok()
                {
                    exe = String::from_utf16_lossy(&buf[..size as usize]);
                }
                let _ = CloseHandle(handle);
            }
            if exe.is_empty() {
                // Fail closed: an unreadable foreground process is reported as such
                // instead of being silently dropped (which left a stale exe behind).
                *exe_cache = None;
                return (
                    UNREADABLE_FOREGROUND.to_string(),
                    UNREADABLE_FOREGROUND.to_string(),
                    title,
                );
            }
            *exe_cache = Some((pid, exe.clone()));
        }
        let exe_name = exe
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(&exe)
            .to_string();
        return (exe, exe_name, title);
    }
    #[allow(unreachable_code)]
    {
        let _ = (own_pid, exe_cache);
        (String::new(), String::new(), String::new())
    }
}
