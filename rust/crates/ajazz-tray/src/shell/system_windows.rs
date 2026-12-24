//! What differs on Windows: notifications, the start-up entry in the
//! registry and the place of the settings file.

use super::Message;
use ajazz_tray::bluetooth::BluetoothDevice;
use ajazz_tray::notice::Notice;
use ajazz_tray::startup::{command_for, is_command_for, ENTRY_NAME, RUN_KEY};
use ajazz_tray::texts::Text;
use std::io::ErrorKind;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tao::event_loop::EventLoop;
use tauri_winrt_notification::Toast;
use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

/// Nothing to prepare on Windows before the window system loop starts.
pub(crate) fn prepare(_event_loop: &mut EventLoop<Message>) {}

/// The user's settings folder: `%APPDATA%`.
pub(crate) fn settings_folder() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

/// Show `folder` in Explorer.
pub(crate) fn open_folder(folder: &Path) {
    let _ = std::process::Command::new("explorer").arg(folder).spawn();
}

/// Show a web page in the usual browser.
pub(crate) fn open_page(address: &str) {
    if let Some(windows) = std::env::var_os("SystemRoot").map(PathBuf::from) {
        let explorer = windows.join("explorer.exe");
        let _ = Command::new(explorer).arg(address).spawn();
    }
}

/// Tells Windows to open no console window for a started tool.
const NO_WINDOW: u32 = 0x0800_0000;

/// The tool that fetches the list of versions; part of Windows 10 and
/// newer. It is started by its full path, so a program with the same
/// name elsewhere can never be started instead.
pub(crate) fn curl() -> Option<Command> {
    let windows = std::env::var_os("SystemRoot").map(PathBuf::from)?;
    let mut curl = Command::new(windows.join("System32").join("curl.exe"));
    curl.creation_flags(NO_WINDOW);
    Some(curl)
}

/// False: this program cannot yet ask this system for the charge of
/// Bluetooth devices, so the menu has no switch for it.
pub(crate) const CAN_READ_BLUETOOTH: bool = false;

/// No Bluetooth devices are read on this system yet.
pub(crate) fn bluetooth_devices() -> Vec<BluetoothDevice> {
    Vec::new()
}

/// True: this system can show notifications, so the menu has the
/// notification switches.
pub(crate) const CAN_NOTIFY: bool = true;

/// Show a Windows notification. The program has no installer yet, so the
/// notification is sent under the identity of Windows PowerShell, which
/// every Windows has; that name appears as the sender. A failure is
/// ignored: the icon still shows the state.
pub(crate) fn notify(notice: &Notice) {
    let toast = Toast::new(Toast::POWERSHELL_APP_ID)
        .title(&notice.title)
        .text1(&notice.body);
    let _ = toast.show();
}

/// Open a text file in Notepad so the user can read, copy or save it.
/// Notepad is started by its full path inside the Windows folder, so a
/// program with the same name elsewhere can never be started instead.
/// A failure is ignored: the menu still shows where the file is.
pub(crate) fn open_text_file(path: &Path) {
    let Some(windows) = std::env::var_os("SystemRoot").map(PathBuf::from) else {
        return;
    };
    let notepad = windows.join("System32").join("notepad.exe");
    let _ = Command::new(notepad).arg(path).spawn();
}

/// Full path of this program file, as text.
fn program_path() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    path.to_str().map(str::to_owned)
}

/// The menu text of the start-up switch on this system.
pub(crate) const START_TEXT: Text = Text::StartWithWindows;

/// Whether Windows is set to start this very program file at sign-in.
/// Always `Some`: Windows has this switch.
pub(crate) fn starts_at_sign_in() -> Option<bool> {
    let read = || {
        let run = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN_KEY, KEY_READ)
            .ok()?;
        let stored: String = run.get_value(ENTRY_NAME).ok()?;
        Some(is_command_for(&stored, &program_path()?))
    };
    Some(read().unwrap_or(false))
}

/// Add or remove this program's start-up entry for the current user.
/// Needs no administrator rights. Returns false when it could not be
/// done. A failed "turn on" never removes an entry that is there.
pub(crate) fn set_starts_at_sign_in(enabled: bool) -> bool {
    let flags = KEY_READ | KEY_WRITE;
    let Ok(run) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(RUN_KEY, flags) else {
        return false;
    };
    match (enabled, program_path()) {
        (true, Some(path)) => run.set_value(ENTRY_NAME, &command_for(&path)).is_ok(),
        (true, None) => false,
        (false, _) => match run.delete_value(ENTRY_NAME) {
            // No entry: already off.
            Err(error) if error.kind() == ErrorKind::NotFound => true,
            other => other.is_ok(),
        },
    }
}
