//! What differs on Linux: the place of the settings file, the desktop
//! tools that open files and show notifications, and starting at
//! sign-in through a file in the user's `autostart` folder.

use super::Message;
use ajazz_tray::bluetooth::{device_from, device_paths, identity, BluetoothDevice};
use ajazz_tray::notice::{notify_send_arguments, Notice};
use ajazz_tray::settings::Settings;
use ajazz_tray::startup::{
    desktop_entry, is_desktop_entry_for, update_start_file, DESKTOP_FILE_NAME,
};
use ajazz_tray::texts::Text;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tao::event_loop::EventLoop;

/// The desktop's tool that opens a file or folder with its usual program.
const OPEN_TOOL: &str = "/usr/bin/xdg-open";

/// The desktop's tool that shows a notification.
const NOTIFY_TOOL: &str = "/usr/bin/notify-send";

/// Nothing to prepare on Linux.
pub(crate) fn prepare(_event_loop: &mut EventLoop<Message>) {}

/// Always `None`: on Linux this program does not take the place of the
/// regular app, so it does not use the choices made there.
pub(crate) fn regular_app_settings() -> Option<Settings> {
    None
}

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

/// Show a web page in the usual browser: an internet address or a file.
pub(crate) fn open_page(address: impl AsRef<OsStr>) {
    start(Command::new(OPEN_TOOL).arg(address));
}

/// The tool that fetches the list of versions (package `curl`). `None`
/// is never given here; without the tool, fetching fails.
pub(crate) fn curl() -> Option<Command> {
    Some(Command::new("/usr/bin/curl"))
}

/// Open a text file in the usual text editor so the user can read,
/// copy or change it. A failure is ignored: the menu still shows where
/// the file is.
pub(crate) fn open_text_file(path: &Path) {
    start(Command::new(OPEN_TOOL).arg(path));
}

/// The system tool that asks other system parts for their values.
const BUS_TOOL: &str = "/usr/bin/busctl";

/// Name of the system's Bluetooth part (BlueZ).
const BLUEZ: &str = "org.bluez";

/// True: BlueZ tells the charge of Bluetooth devices, so the menu has
/// the Bluetooth switch.
pub(crate) const CAN_READ_BLUETOOTH: bool = true;

/// Ask BlueZ a question and return what the tool printed; `None` when
/// the tool is missing or BlueZ gave an error. BlueZ gets at most two
/// seconds for each answer.
fn ask_bluez(question: &[&str]) -> Option<String> {
    let mut tool = Command::new(BUS_TOOL);
    tool.args(["--system", "--timeout=2"]).args(question);
    let answer = tool.output().ok()?;
    let printed = answer.status.success().then_some(answer.stdout)?;
    String::from_utf8(printed).ok()
}

/// The longest time one look at all Bluetooth devices may take. When
/// it is over, the devices not asked yet are left out this time.
const BLUETOOTH_TIME: Duration = Duration::from_secs(5);

/// Name and charge of the device at `path`; `None` when it is not a
/// paired AJAZZ device. The battery is asked for only such a device.
fn bluetooth_device(path: &str) -> Option<BluetoothDevice> {
    let read = |part: &str, values: &[&str]| {
        ask_bluez(&[&["get-property", BLUEZ, path, part], values].concat())
    };
    let known = read("org.bluez.Device1", &["Alias", "Paired", "Connected"])?;
    let known = identity(&known)?;
    // BlueZ gives an error here for a device without a battery level.
    let battery = read("org.bluez.Battery1", &["Percentage"]);
    Some(device_from(known, battery.as_deref()))
}

/// The paired AJAZZ Bluetooth devices with the charge the system
/// keeps. Only reads what the system already has; nothing is sent to
/// a device. Empty when Bluetooth is off or the tool is missing. The
/// number of devices and the whole time are limited, so a long list
/// of devices cannot hold up the battery reading or closing.
pub(crate) fn bluetooth_devices() -> Vec<BluetoothDevice> {
    let started = Instant::now();
    let Some(tree) = ask_bluez(&["--list", "tree", BLUEZ]) else {
        return Vec::new();
    };
    let in_time = |_: &&str| started.elapsed() < BLUETOOTH_TIME;
    let paths = device_paths(&tree).into_iter().take_while(in_time);
    paths.filter_map(bluetooth_device).collect()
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
/// now. Returns false when it could not be done; then nothing was
/// changed.
pub(crate) fn set_starts_at_sign_in(enabled: bool) -> bool {
    let Some(file) = autostart_path() else {
        return false;
    };
    let entry = program_path().and_then(|program| desktop_entry(&program));
    update_start_file(&file, enabled, entry).is_ok()
}
