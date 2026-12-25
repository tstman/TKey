//! KB900L Control — offline GUI and CLI for the Havit Gamenote KB900L.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod audio;
#[cfg(test)]
mod audit;
mod cli;
mod config;
mod hid;
mod idle_rgb;
mod lighting;
mod macro_engine;
mod perf_pro;
mod ui;

fn attach_parent_console_if_cli() {
    #[cfg(windows)]
    if std::env::args_os().len() > 1 {
        unsafe {
            use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

fn main() {
    attach_parent_console_if_cli();

    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        tracing_subscriber::EnvFilter::new("info,kb900l=debug,kb900l_ctl=debug")
    });
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true)
        .with_writer(std::io::stderr)
        .try_init();

    let code = cli::run();
    if code != 0 {
        tracing::debug!(target: "kb900l", "exit code {code}");
        std::process::exit(code);
    }
}
