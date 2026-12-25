//! System tray icon and menu with immediate Win32 wake-up even while hidden (`Visible(false)`).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};

use tray_icon::menu::{
    CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem,
};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Hide,
    Auto(bool),
    Quit,
}

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static EGUI_CTX: OnceLock<egui::Context> = OnceLock::new();
static PENDING_ACTIONS: OnceLock<Mutex<VecDeque<TrayAction>>> = OnceLock::new();
static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static SHOW_REQUESTED: AtomicBool = AtomicBool::new(false);
static AUTO_STATE: AtomicBool = AtomicBool::new(false);

fn queue() -> &'static Mutex<VecDeque<TrayAction>> {
    PENDING_ACTIONS.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn push_action(act: TrayAction) {
    if let Ok(mut q) = queue().lock() {
        q.push_back(act);
    }
}

pub fn is_quit_requested() -> bool {
    QUIT_REQUESTED.load(Ordering::Acquire)
}

pub fn take_show_requested() -> bool {
    SHOW_REQUESTED.swap(false, Ordering::AcqRel)
}

/// Captures the main eframe `HWND` (matching the exact app window title) and `egui::Context`
/// so tray clicks can restore or exit immediately even when `eframe::App::update` is paused.
pub fn register_window_context(ctx: &egui::Context) {
    let _ = EGUI_CTX.set(ctx.clone());
    if MAIN_HWND.load(Ordering::Acquire) == 0 {
        capture_main_hwnd();
    }
}

#[cfg(windows)]
fn capture_main_hwnd() -> isize {
    use windows::core::BOOL;
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId,
    };

    struct SearchState {
        pid: u32,
        best: isize,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = &mut *(lparam.0 as *mut SearchState);
        let mut win_pid: u32 = 0;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut win_pid));
        if win_pid == state.pid {
            let mut buf = [0u16; 256];
            let len = GetWindowTextW(hwnd, &mut buf);
            if len > 0 {
                let title = String::from_utf16_lossy(&buf[..len as usize]);
                if title.contains("KB900L Saf Donanım Kontrol") {
                    state.best = hwnd.0 as isize;
                    return BOOL(0);
                }
            }
        }
        BOOL(1)
    }

    unsafe {
        let mut state = SearchState {
            pid: GetCurrentProcessId(),
            best: 0,
        };
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut state as *mut SearchState as isize));
        if state.best != 0 {
            MAIN_HWND.store(state.best, Ordering::Release);
        }
        state.best
    }
}

#[cfg(not(windows))]
fn capture_main_hwnd() -> isize {
    0
}

#[cfg(windows)]
pub fn force_show_main_window() {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        IsWindow, SetForegroundWindow, SetWindowPos, ShowWindow, HWND_NOTOPMOST, HWND_TOPMOST,
        SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE, SW_SHOW,
    };
    SHOW_REQUESTED.store(true, Ordering::Release);
    let mut raw = MAIN_HWND.load(Ordering::Acquire);
    unsafe {
        if raw == 0 || !IsWindow(Some(HWND(raw as *mut core::ffi::c_void))).as_bool() {
            raw = capture_main_hwnd();
        }
        if raw != 0 {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_NOTOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            let _ = SetForegroundWindow(hwnd);
        }
    }
    if let Some(ctx) = EGUI_CTX.get() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }
}

#[cfg(not(windows))]
pub fn force_show_main_window() {
    if let Some(ctx) = EGUI_CTX.get() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }
}

#[cfg(windows)]
fn trigger_close_from_tray() {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{IsWindow, PostMessageW, WM_CLOSE};

    QUIT_REQUESTED.store(true, Ordering::Release);
    if let Some(ctx) = EGUI_CTX.get() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        ctx.request_repaint();
    }
    let mut raw = MAIN_HWND.load(Ordering::Acquire);
    unsafe {
        if raw == 0 || !IsWindow(Some(HWND(raw as *mut core::ffi::c_void))).as_bool() {
            raw = capture_main_hwnd();
        }
        if raw != 0 {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
    // Graceful close: eframe runs App::on_exit, which restores Tachyon RGB and
    // flushes profile/settings state. No forced process::exit (that skipped
    // hardware restore and could corrupt profile writes).
}

#[cfg(not(windows))]
fn trigger_close_from_tray() {
    QUIT_REQUESTED.store(true, Ordering::Release);
    if let Some(ctx) = EGUI_CTX.get() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        ctx.request_repaint();
    }
}

pub struct Tray {
    _icon: TrayIcon,
    _auto_item: CheckMenuItem,
}

impl Tray {
    pub fn new(auto_enabled: bool) -> Result<Self, String> {
        let menu = Menu::new();
        let show = MenuItem::with_id("show", "TahaKey'i Aç (Göster)", true, None);
        let hide = MenuItem::with_id("hide", "Tepsiye Gizle", true, None);
        let auto = CheckMenuItem::with_id(
            "auto",
            "Otomatik Oyun Profilleri",
            true,
            auto_enabled,
            None,
        );
        let quit = MenuItem::with_id("quit", "Çıkış (Exit)", true, None);
        menu.append(&show).map_err(|e| e.to_string())?;
        menu.append(&hide).map_err(|e| e.to_string())?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        menu.append(&auto).map_err(|e| e.to_string())?;
        menu.append(&PredefinedMenuItem::separator())
            .map_err(|e| e.to_string())?;
        menu.append(&quit).map_err(|e| e.to_string())?;

        AUTO_STATE.store(auto_enabled, Ordering::Release);
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            match event.id.as_ref() {
                "show" => {
                    push_action(TrayAction::Show);
                    force_show_main_window();
                }
                "hide" => {
                    push_action(TrayAction::Hide);
                    if let Some(ctx) = EGUI_CTX.get() {
                        ctx.request_repaint();
                    }
                }
                "auto" => {
                    let prev = AUTO_STATE.load(Ordering::Acquire);
                    let next = !prev;
                    AUTO_STATE.store(next, Ordering::Release);
                    push_action(TrayAction::Auto(next));
                    if let Some(ctx) = EGUI_CTX.get() {
                        ctx.request_repaint();
                    }
                }
                "quit" => {
                    push_action(TrayAction::Quit);
                    trigger_close_from_tray();
                }
                _ => {}
            }
        }));

        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            }
            | TrayIconEvent::DoubleClick { .. } => {
                push_action(TrayAction::Show);
                force_show_main_window();
            }
            _ => {}
        }));

        let icon = make_icon().ok();
        let mut builder = TrayIconBuilder::new()
            .with_tooltip("TahaKey — KB900L")
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false);
        if let Some(icon) = icon {
            builder = builder.with_icon(icon);
        }
        let tray = builder.build().map_err(|e| e.to_string())?;
        Ok(Self {
            _icon: tray,
            _auto_item: auto,
        })
    }

    pub fn poll(&self) -> Option<TrayAction> {
        if let Ok(mut q) = queue().lock() {
            q.pop_front()
        } else {
            None
        }
    }

    pub fn set_tooltip(&self, tip: &str) {
        let _ = self._icon.set_tooltip(Some(tip));
    }
}

/// Generates a crisp 32x32 TahaKey obsidian + amber `TK` glyph in memory.
fn make_icon() -> Result<Icon, String> {
    let mut rgba = vec![0u8; 32 * 32 * 4];
    for y in 0..32usize {
        for x in 0..32usize {
            let i = (y * 32 + x) * 4;
            let nx = x as f32 / 31.0;
            let ny = y as f32 / 31.0;
            let edge = x == 0 || y == 0 || x == 31 || y == 31;
            let top_bar = (0.18..=0.82).contains(&nx) && (0.14..=0.22).contains(&ny);
            let t_top = (0.18..=0.46).contains(&nx) && (0.31..=0.40).contains(&ny);
            let t_stem = (0.28..=0.36).contains(&nx) && (0.31..=0.75).contains(&ny);
            let k_stem = (0.52..=0.61).contains(&nx) && (0.31..=0.75).contains(&ny);
            let k_dx = nx - 0.60;
            let k_up = k_dx >= 0.0 && (0.31..=0.53).contains(&ny) && ((ny - 0.52) + k_dx * 1.05).abs() <= 0.08;
            let k_dn = k_dx >= 0.0 && (0.51..=0.75).contains(&ny) && ((ny - 0.52) - k_dx * 1.05).abs() <= 0.08;
            let (r, g, b) = if top_bar || t_top || t_stem || k_stem || k_up || k_dn {
                (0xFA, 0xCC, 0x15)
            } else if edge {
                (0x2A, 0x31, 0x42)
            } else {
                (0x0B, 0x0D, 0x11)
            };
            rgba[i] = r;
            rgba[i + 1] = g;
            rgba[i + 2] = b;
            rgba[i + 3] = 255;
        }
    }
    Icon::from_rgba(rgba, 32, 32).map_err(|e| e.to_string())
}
