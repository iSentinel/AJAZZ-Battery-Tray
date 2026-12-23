//! Rules for starting the tray together with the system: the "Start
//! with Windows" entry and the macOS start-up file.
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

/// Name of this program on macOS, used as the name of its start-up
/// file. It differs from the name of the Swift menu bar app, so the two
/// never overwrite each other.
pub const AGENT_LABEL: &str = "io.github.isentinel.ajazz-tray-rust";

/// File name of the macOS start-up file. It lives in the user's folder
/// `~/Library/LaunchAgents`; macOS starts every program described
/// there when the user signs in.
pub fn agent_file_name() -> String {
    format!("{AGENT_LABEL}.plist")
}

/// `text` with the characters that have a meaning in XML replaced.
fn xml_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The content of the macOS start-up file that starts the program file
/// at `program_path` once at sign-in.
pub fn agent_plist(program_path: &str) -> String {
    let path = xml_text(program_path);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{AGENT_LABEL}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{path}</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#
    )
}

/// True when the stored start-up file starts exactly this program file.
/// macOS paths can differ in letter case, so the comparison is exact.
pub fn is_agent_for(stored: &str, program_path: &str) -> bool {
    stored == agent_plist(program_path)
}
