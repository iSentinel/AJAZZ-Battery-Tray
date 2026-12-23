//! What differs on macOS: no Dock icon and the place of the settings
//! file. Starting at sign-in uses a start-up file in the user's
//! `LaunchAgents` folder. Notifications are not there yet.

use super::Message;
use ajazz_tray::notice::Notice;
use ajazz_tray::startup::{agent_file_name, agent_plist, is_agent_for};
use ajazz_tray::texts::Text;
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

/// The menu text of the start-up switch on this system.
pub(crate) const START_TEXT: Text = Text::StartAtSignIn;

/// The start-up file of this program:
/// `~/Library/LaunchAgents/io.github.isentinel.ajazz-tray-rust.plist`.
fn agent_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    let agents = home.join("Library").join("LaunchAgents");
    Some(agents.join(agent_file_name()))
}

/// Full path of this program file, as text.
fn program_path() -> Option<String> {
    let path = std::env::current_exe().ok()?;
    path.to_str().map(str::to_owned)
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
/// now. A failure is ignored; the menu then keeps showing the real
/// state.
pub(crate) fn set_starts_at_sign_in(enabled: bool) {
    let Some(agent) = agent_path() else {
        return;
    };
    match (enabled, program_path()) {
        (true, Some(program)) => {
            if let Some(folder) = agent.parent() {
                let _ = std::fs::create_dir_all(folder);
            }
            let _ = std::fs::write(&agent, agent_plist(&program));
        }
        _ => {
            let _ = std::fs::remove_file(&agent);
        }
    }
}
