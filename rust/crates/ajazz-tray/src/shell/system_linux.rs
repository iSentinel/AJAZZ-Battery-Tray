//! What differs on Linux: the place of the settings file, the desktop
//! tools that open files and show notifications, and starting at
//! sign-in through a file in the user's `autostart` folder.

use super::Message;
use ajazz_tray::notice::{notify_send_arguments, Notice};
use ajazz_tray::startup::{desktop_entry, is_desktop_entry_for, DESKTOP_FILE_NAME};
use ajazz_tray::texts::Text;
use std::path::{Path, PathBuf};
use std::process::Command;
use tao::event_loop::EventLoop;

/// The desktop's tool that opens a file or folder with its usual program.
const OPEN_TOOL: &str = "/usr/bin/xdg-open";

/// The desktop's tool that shows a notification.
const NOTIFY_TOOL: &str = "/usr/bin/notify-send";

/// Nothing to prepare on Linux.
pub(crate) fn prepare(_event_loop: &mut EventLoop<Message>) {}

/// The user's settings folder: `$XDG_CONFIG_HOME` when it is set to a
/// full path, otherwise `~/.config`.
pub(crate) fn settings_folder() -> Option<PathBuf> {
    let chosen = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    if let Some(folder) = chosen.filter(|folder| folder.is_absolute()) {
        return Some(folder);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(home.join(".config"))
}

/// Start a desktop tool and wait for its end in the background, so no
/// finished helper process is left behind. A failure is ignored.
fn start(tool: &mut Command) {
    if let Ok(mut started) = tool.spawn() {
        std::thread::spawn(move || started.wait());
    }
}

/// Show `folder` in the file manager.
pub(crate) fn open_folder(folder: &Path) {
    start(Command::new(OPEN_TOOL).arg(folder));
}

/// Open a text file in the usual text editor so the user can read,
/// copy or change it. A failure is ignored: the menu still shows where
/// the file is.
pub(crate) fn open_text_file(path: &Path) {
    start(Command::new(OPEN_TOOL).arg(path));
}

/// True: desktops show notifications, so the menu has the
/// notification switches.
pub(crate) const CAN_NOTIFY: bool = true;

/// Show a notification through the desktop's own `notify-send` tool
/// (package `libnotify-bin` on Debian and Ubuntu). A failure is
/// ignored: the tray icon still changes its color and number.
pub(crate) fn notify(notice: &Notice) {
    start(Command::new(NOTIFY_TOOL).args(notify_send_arguments(notice)));
}

/// The menu text of the start-up switch on this system.
pub(crate) const START_TEXT: Text = Text::StartAtSignIn;

/// The start-up file of this program:
/// `autostart/ajazz-tray-rust.desktop` in the settings folder.
fn autostart_path() -> Option<PathBuf> {
    Some(settings_folder()?.join("autostart").join(DESKTOP_FILE_NAME))
}

/// Full path of this program file, as text.
fn program_path() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    path.to_str().map(str::to_owned)
}

/// Whether the desktop is set to start this very program file at
/// sign-in. Always `Some`: Linux desktops have this switch.
pub(crate) fn starts_at_sign_in() -> Option<bool> {
    let read = || {
        let stored = std::fs::read_to_string(autostart_path()?).ok()?;
        Some(is_desktop_entry_for(&stored, &program_path()?))
    };
    Some(read().unwrap_or(false))
}

/// Write or remove this program's start-up file for the current user.
/// It takes effect at the next sign-in; nothing is started or stopped
/// now. A failure is ignored; the menu then keeps showing the real
/// state.
pub(crate) fn set_starts_at_sign_in(enabled: bool) {
    let Some(file) = autostart_path() else {
        return;
    };
    let entry = program_path().and_then(|program| desktop_entry(&program));
    match (enabled, entry) {
        (true, Some(entry)) => {
            if let Some(folder) = file.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(&file, entry);
        }
        _ => {
            let _ = std::fs::remove_file(&file);
        }
    }
}
