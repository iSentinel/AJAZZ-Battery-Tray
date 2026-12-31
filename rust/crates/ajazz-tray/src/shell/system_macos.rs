//! What differs on macOS: no Dock icon and the place of the settings
//! file. Starting at sign-in uses a start-up file in the user's
//! `LaunchAgents` folder, and notifications go through the system's
//! `osascript` tool.

use super::Message;
use ajazz_tray::bluetooth::BluetoothDevice;
use ajazz_tray::notice::{osascript_arguments, Notice};
use ajazz_tray::regular_app::take_over;
use ajazz_tray::settings::Settings;
use ajazz_tray::startup::{
    agent_file_name, agent_plist, is_agent_for, is_temporary_copy, update_start_file,
};
use ajazz_tray::texts::Text;
use std::ffi::OsStr;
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

/// The names under which macOS keeps the choices of the regular app and
/// of its edition for High Sierra.
const REGULAR_APPS: [&str; 2] = [
    "com.isentinel.ajazzbatterytray",
    "com.isentinel.ajazzbatterytray.highsierra",
];

/// One stored choice of another app, read with the system's own
/// `defaults` tool.
fn stored_choice(app: &str, name: &str) -> Option<String> {
    let mut tool = Command::new("/usr/bin/defaults");
    let answer = tool.args(["read", app, name]).output().ok()?;
    let text = String::from_utf8(answer.stdout).ok()?;
    answer.status.success().then(|| text.trim().to_owned())
}

/// The choices made in the regular app, if it was used here.
pub(crate) fn regular_app_settings() -> Option<Settings> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let folder = home.join("Library").join("Preferences");
    let used = |app: &&str| folder.join(format!("{app}.plist")).exists();
    let app = REGULAR_APPS.into_iter().find(used)?;
    Some(take_over(|name| stored_choice(app, name)))
}

/// Show `folder` in Finder.
pub(crate) fn open_folder(folder: &Path) {
    let _ = std::process::Command::new("open").arg(folder).spawn();
}

/// Show a web page in the usual browser: an internet address or a file.
pub(crate) fn open_page(address: impl AsRef<OsStr>) {
    let _ = Command::new("/usr/bin/open").arg(address).spawn();
}

/// The tool that fetches the list of versions; part of macOS.
pub(crate) fn curl() -> Option<Command> {
    Some(Command::new("/usr/bin/curl"))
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

/// Show a notification through the system's own `osascript` tool,
/// which works for a single program file and for an app without a
/// certificate. macOS shows it under the name "Script Editor". A failure is
/// ignored: the menu bar icon still changes its color and number.
pub(crate) fn notify(notice: &Notice) {
    let mut tool = std::process::Command::new("/usr/bin/osascript");
    if let Ok(mut started) = tool.args(osascript_arguments(notice)).spawn() {
        // Wait for the tool to end in the background, so no finished
        // helper process is left behind.
        std::thread::spawn(move || started.wait());
    }
}

/// Open a text file in the default text editor so the user can read,
/// copy or save it. A failure is ignored: the menu still shows where
/// the file is.
pub(crate) fn open_text_file(path: &Path) {
    // The system's own `open` tool, by its full path.
    let _ = Command::new("/usr/bin/open").arg("-t").arg(path).spawn();
}

/// The menu text of the start-up switch on this system.
pub(crate) const START_TEXT: Text = Text::StartAtSignIn;

/// The start-up file of this program:
/// `~/Library/LaunchAgents/io.github.isentinel.ajazz-tray-rust.plist`.
fn agent_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let agents = home.join("Library").join("LaunchAgents");
    Some(agents.join(agent_file_name()))
}

/// Full path of this program file, as text. `None` when macOS runs a
/// temporary copy of the app.
fn program_path() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    let path = path.to_str()?;
    (!is_temporary_copy(path)).then(|| path.to_owned())
}

/// Whether macOS is set to start this very program file at sign-in.
/// Always `Some`: macOS has this switch.
pub(crate) fn starts_at_sign_in() -> Option<bool> {
    let read = || {
        let stored = std::fs::read_to_string(agent_path()?).ok()?;
        Some(is_agent_for(&stored, &program_path()?))
    };
    Some(read().unwrap_or(false))
}

/// Write or remove this program's start-up file for the current user.
/// It takes effect at the next sign-in; nothing is started or stopped
/// now. Returns false when it could not be done; then nothing was
/// changed.
pub(crate) fn set_starts_at_sign_in(enabled: bool) -> bool {
    let Some(agent) = agent_path() else {
        return false;
    };
    let plist = program_path().map(|program| agent_plist(&program));
    update_start_file(&agent, enabled, plist).is_ok()
}
