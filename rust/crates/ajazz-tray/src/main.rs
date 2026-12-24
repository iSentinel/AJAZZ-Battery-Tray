//! `ajazz-tray`: experimental tray icon (Windows, Linux) or menu bar
//! icon (macOS) for the AJAZZ APEX mouse battery. See the README next to this
//! crate for how to try it.

// A tray program has no console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
mod shell;

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
fn main() {
    // The tray starts this program a second time to show its window.
    if std::env::args().nth(1).as_deref() == Some(shell::WINDOW_ARGUMENT) {
        std::process::exit(i32::from(!shell::run_window()));
    }
    shell::run();
}

/// The tray exists only for Windows, macOS and Linux so far.
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
fn main() {
    eprintln!(
        "ajazz-tray exists for Windows, macOS and Linux only. On this system use the 'ajazz' tool."
    );
    std::process::exit(1);
}
