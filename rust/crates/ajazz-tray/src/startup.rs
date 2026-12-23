//! Rules for the "Start with Windows" entry.
//!
//! Windows starts every command listed under the user's `Run` registry
//! key at sign-in. Reading and writing the registry happens in the
//! Windows part of the program; the plain rules live here so they can be
//! tested anywhere.

/// Registry key (under the current user) that lists start-up commands.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Name of this program's entry. It differs from the C# tray app's
/// entry (`AJAZZBatteryTray`), so the two never overwrite each other.
pub const ENTRY_NAME: &str = "AJAZZBatteryTrayRust";

/// The start-up command for a program file: its path in quotes, so a
/// path with spaces still works.
pub fn command_for(program_path: &str) -> String {
    format!("\"{program_path}\"")
}

/// True when the stored command starts exactly this program file.
/// Windows paths ignore letter case, so the comparison does too.
pub fn is_command_for(stored: &str, program_path: &str) -> bool {
    stored.to_lowercase() == command_for(program_path).to_lowercase()
}
