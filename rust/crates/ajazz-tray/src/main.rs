//! `ajazz-tray`: experimental tray icon (Windows) or menu bar icon
//! (macOS) for the AJAZZ APEX mouse battery. See the README next to this
//! crate for how to try it.

// A tray program has no console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

#[cfg(any(windows, target_os = "macos"))]
mod shell;

#[cfg(any(windows, target_os = "macos"))]
fn main() {
    shell::run();
}

/// The tray exists only for Windows and macOS so far.
#[cfg(not(any(windows, target_os = "macos")))]
fn main() {
    eprintln!("ajazz-tray exists for Windows and macOS only. On this system use the 'ajazz' tool.");
    std::process::exit(1);
}
