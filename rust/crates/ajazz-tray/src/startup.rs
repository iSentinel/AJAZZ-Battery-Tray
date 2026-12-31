//! Rules for starting the tray together with the system: the "Start
//! with Windows" entry and the macOS start-up file.
//!
//! Windows starts every command listed under the user's `Run` registry
//! key at sign-in. Reading and writing the registry happens in the
//! Windows part of the program; the plain rules live here so they can be
//! tested anywhere.

use crate::report_file::replace_report;
use std::io::{Error, ErrorKind};
use std::path::Path;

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

/// True for a program macOS runs from a temporary copy. It does so with
/// a downloaded app that was not moved to another folder yet. The copy
/// is gone later, so it is no use as a start-up entry.
pub fn is_temporary_copy(program_path: &str) -> bool {
    program_path.contains("/AppTranslocation/")
}

/// File name of the Linux start-up file. It lives in the user's folder
/// `~/.config/autostart`; the desktop starts every program described
/// there when the user signs in.
pub const DESKTOP_FILE_NAME: &str = "ajazz-tray-rust.desktop";

/// The program path written the way a `.desktop` file wants a command:
/// in quotes, with the characters that have a meaning there marked.
/// `None` for a path with a control character (a line break would add
/// lines to the file).
fn desktop_command(program_path: &str) -> Option<String> {
    if program_path.chars().any(char::is_control) {
        return None;
    }
    let mut command = String::from("\"");
    for letter in program_path.chars() {
        match letter {
            // A backslash is doubled once for the quotes and once more
            // for the file format.
            '\\' => command.push_str(r"\\\\"),
            '"' | '`' | '$' => {
                command.push_str(r"\\");
                command.push(letter);
            }
            // "%" starts a field code such as "%f"; "%%" is a plain one.
            '%' => command.push_str("%%"),
            _ => command.push(letter),
        }
    }
    command.push('"');
    Some(command)
}

/// The content of the Linux start-up file that starts the program file
/// at `program_path` once at sign-in, or `None` when the path cannot be
/// written into such a file safely.
pub fn desktop_entry(program_path: &str) -> Option<String> {
    let command = desktop_command(program_path)?;
    Some(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=AJAZZ Battery Tray (Rust experiment)\n\
         Exec={command}\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
    ))
}

/// True when the stored start-up file starts exactly this program file.
pub fn is_desktop_entry_for(stored: &str, program_path: &str) -> bool {
    desktop_entry(program_path).is_some_and(|entry| stored == entry)
}

/// Write or remove a start-up file (macOS and Linux).
///
/// With `enabled`, `content` takes the place of the file at `file` in
/// one step: it is written in full to a new file next to it first, so
/// an existing file or link at that place is never opened, emptied or
/// followed. Without content (the program path cannot be written
/// safely) nothing is changed and an error is returned: a failed
/// "turn on" never removes an entry that is there.
///
/// Without `enabled` only the file itself is removed; a file that is
/// not there counts as done.
pub fn update_start_file(
    file: &Path,
    enabled: bool,
    content: Option<String>,
) -> std::io::Result<()> {
    if !enabled {
        return match std::fs::remove_file(file) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            other => other,
        };
    }
    let no_content = "the program path cannot be written into a start-up file";
    let content = content.ok_or_else(|| Error::new(ErrorKind::InvalidInput, no_content))?;
    replace_report(file, content.as_bytes())
}
