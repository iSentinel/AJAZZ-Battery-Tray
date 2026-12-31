//! What differs on Windows: notifications, the start-up entry in the
//! registry and the place of the settings file.

use super::{regular_app_folder, Message};
use ajazz_tray::bluetooth::{known_device, merged, BluetoothDevice};
use ajazz_tray::notice::Notice;
use ajazz_tray::regular_app::from_windows_file;
use ajazz_tray::settings::Settings;
use ajazz_tray::startup::{command_for, is_command_for, ENTRY_NAME, RUN_KEY};
use ajazz_tray::texts::Text;
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;
use tao::event_loop::EventLoop;
use tauri_winrt_notification::Toast;
use windows::core::{Interface, RuntimeType, HSTRING};
use windows::Devices::Bluetooth::{BluetoothDevice as ClassicDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::{
    DeviceInformation, DeviceInformationCollection, DeviceInformationKind,
};
use windows::Foundation::IReference;
use windows_collections::IIterable;
use windows_future::IAsyncOperation;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE};
use winreg::RegKey;

/// Nothing to prepare on Windows before the window system loop starts.
pub(crate) fn prepare(_event_loop: &mut EventLoop<Message>) {}

/// The user's settings folder: `%APPDATA%`.
pub(crate) fn settings_folder() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

/// The choices made in the regular Windows app, if it was used here.
pub(crate) fn regular_app_settings() -> Option<Settings> {
    let file = regular_app_folder()?.join("settings.json");
    from_windows_file(&std::fs::read_to_string(file).ok()?)
}

/// Show `folder` in Explorer.
pub(crate) fn open_folder(folder: &Path) {
    let _ = std::process::Command::new("explorer").arg(folder).spawn();
}

/// Show a web page in the usual browser: an internet address or a file.
pub(crate) fn open_page(address: impl AsRef<OsStr>) {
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

/// True: Windows keeps the charge of paired Bluetooth devices, so the
/// menu has the Bluetooth switch.
pub(crate) const CAN_READ_BLUETOOTH: bool = true;

/// The value Windows keeps for the charge of a paired device.
const BATTERY_KEY: &str = "System.Devices.BatteryLife";

/// The value that tells whether a paired device is connected now.
const CONNECTED_KEY: &str = "System.Devices.Aep.IsConnected";

/// The Bluetooth address of a paired device. Used only to see that two
/// entries are the same device; never shown or stored.
const ADDRESS_KEY: &str = "System.Devices.Aep.DeviceAddress";

/// The longest wait for the list of Bluetooth devices.
const BLUETOOTH_WAIT: Duration = Duration::from_secs(8);

/// True while a question about Bluetooth devices is still running, so
/// a slow answer never piles up more questions behind it.
static BLUETOOTH_BUSY: AtomicBool = AtomicBool::new(false);

/// One extra value of a listed device; `None` when Windows has none.
fn extra<T: RuntimeType + 'static>(item: &DeviceInformation, key: &str) -> Option<T> {
    let values = item.Properties().ok()?;
    let found = values.Lookup(&HSTRING::from(key)).ok()?;
    found.cast::<IReference<T>>().ok()?.Value().ok()
}

/// One running question to Windows about paired devices.
type Search = IAsyncOperation<DeviceInformationCollection>;

/// Ask Windows for the paired devices that match `selector`, with
/// the values this program shows. The answer comes later.
fn start_search(selector: &HSTRING) -> windows::core::Result<Search> {
    let keys = [BATTERY_KEY, CONNECTED_KEY, ADDRESS_KEY].map(HSTRING::from);
    let wanted = IIterable::<HSTRING>::from(keys.to_vec());
    let kind = DeviceInformationKind::AssociationEndpoint;
    DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(selector, &wanted, kind)
}

/// One listed device with the address Windows knows it by. Without an
/// address the entry's own Windows name is used, so two devices are
/// never taken for one by mistake.
fn describe(item: DeviceInformation) -> (String, BluetoothDevice) {
    let name = item.Name().map(|name| name.to_string()).unwrap_or_default();
    let connected = extra::<bool>(&item, CONNECTED_KEY).unwrap_or(false);
    let device = known_device(&name, connected, extra::<u8>(&item, BATTERY_KEY));
    let address = extra::<HSTRING>(&item, ADDRESS_KEY).or_else(|| item.Id().ok());
    (address.unwrap_or_default().to_string(), device)
}

/// Wait for the answers of `searches` and put the devices together.
/// A question that failed or was called off gives no devices.
fn collect(searches: &[Search]) -> Vec<BluetoothDevice> {
    let answers = searches.iter().filter_map(|search| search.join().ok());
    merged(answers.flatten().map(describe).collect())
}

/// The paired Bluetooth devices of both kinds with the charge Windows
/// already keeps. Nothing is sent to a device. A helper thread waits
/// for Windows; after eight seconds the questions are called off and
/// the list is empty. While an earlier question has still not ended,
/// the list is empty too, so slow answers never pile up.
pub(crate) fn bluetooth_devices() -> Vec<BluetoothDevice> {
    if BLUETOOTH_BUSY.swap(true, Ordering::SeqCst) {
        return Vec::new();
    }
    let selectors = [
        BluetoothLEDevice::GetDeviceSelectorFromPairingState(true),
        ClassicDevice::GetDeviceSelectorFromPairingState(true),
    ];
    let started = selectors.into_iter().flatten();
    let searches: Vec<Search> = started.filter_map(|one| start_search(&one).ok()).collect();
    let (answer, waiting) = channel();
    let waited_for = searches.clone();
    std::thread::spawn(move || {
        let found = collect(&waited_for);
        BLUETOOTH_BUSY.store(false, Ordering::SeqCst);
        let _ = answer.send(found);
    });
    waiting.recv_timeout(BLUETOOTH_WAIT).unwrap_or_else(|_| {
        // Calling a question off ends the wait of the helper thread.
        searches.iter().for_each(|search| drop(search.Cancel()));
        Vec::new()
    })
}

/// True: this system can show notifications, so the menu has the
/// notification switches.
pub(crate) const CAN_NOTIFY: bool = true;

/// The name this program gives Windows with its notifications. The setup
/// program (`installer/ajazz-tray.iss`) registers it.
const NOTIFICATION_ID: &str = "iSentinel.AjazzBatteryTray.Rust";

/// Who sends the notifications: this program once it was installed.
/// A sender that is not registered has no proper name in Windows and may
/// not be shown, so a copy that was not installed uses Windows PowerShell,
/// which is always there.
fn sender() -> &'static str {
    let key = format!(r"Software\Classes\AppUserModelId\{NOTIFICATION_ID}");
    let registered = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(key);
    registered.map_or(Toast::POWERSHELL_APP_ID, |_| NOTIFICATION_ID)
}

/// Show a Windows notification. A failure is ignored: the icon still
/// shows the state.
pub(crate) fn notify(notice: &Notice) {
    let toast = Toast::new(sender())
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
