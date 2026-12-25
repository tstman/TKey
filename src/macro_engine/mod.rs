//! Passive foreground-window watcher for automatic hardware profile switching.
//!
//! Contains zero Win32 input hooks (`SetWindowsHookExW`) and zero synthetic
//! input injection (`SendInput`).

pub mod event_timer;
pub mod window_watcher;

pub use event_timer::{current_tr_time, EventScheduler, UpcomingEvent};
pub use window_watcher::WindowWatcher;
