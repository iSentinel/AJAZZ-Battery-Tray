//! What differs on macOS: no Dock icon and the place of the settings
//! file. Notifications and starting at sign-in are not there yet.

use super::Message;
use ajazz_tray::notice::Notice;
use std::path::{Path, PathBuf};
use std::process::Command;
use tao::event_loop::EventLoop;
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};

/// Run as a menu bar program: no Dock icon and no main menu.
pub(crate) fn prepare(event_loop: &mut EventLoop<Message>) {
    event_loop.set_activation_policy(ActivationPolicy::Accessory);
}

/// The user's settings folder: `~/Library/Application Support`.
pub(crate) fn settings_folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(home.join("Library").join("Application Support"))
}

/// Show `folder` in Finder.
pub(crate) fn open_folder(folder: &Path) {
    let _ = std::process::Command::new("open").arg(folder).spawn();
}

/// False: this system cannot show notifications yet, so the menu has no
/// notification switches.
pub(crate) const CAN_NOTIFY: bool = false;

/// Notifications are not available on macOS yet: the system shows them
/// only for a packaged app, and this experiment is a single program
/// file. The menu bar icon still changes its color and number.
pub(crate) fn notify(_notice: &Notice) {}

/// Open a text file in the default text editor so the user can read,
/// copy or save it. A failure is ignored: the menu still shows where
/// the file is.
pub(crate) fn open_text_file(path: &Path) {
    // The system's own `open` tool, by its full path.
    let _ = Command::new("/usr/bin/open").arg("-t").arg(path).spawn();
}

/// Starting at sign-in is not available on macOS yet, so the menu shows
/// no such line.
pub(crate) fn starts_at_sign_in() -> Option<bool> {
    None
}

/// Does nothing: see [`starts_at_sign_in`].
pub(crate) fn set_starts_at_sign_in(_enabled: bool) {}
