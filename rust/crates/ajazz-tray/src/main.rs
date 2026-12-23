//! `ajazz-tray`: experimental Windows tray icon for the AJAZZ APEX mouse
//! battery. See the README next to this crate for how to try it.

// A tray program has no console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

#[cfg(windows)]
mod shell;

#[cfg(windows)]
fn main() {
    shell::run();
}

/// The tray exists only for Windows so far.
#[cfg(not(windows))]
fn main() {
    eprintln!("ajazz-tray is an experiment for Windows only. On this system use the 'ajazz' tool.");
    std::process::exit(1);
}
