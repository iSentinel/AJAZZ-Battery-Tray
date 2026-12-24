//! Rules for the battery of Bluetooth devices.
//!
//! The program never talks to a Bluetooth device itself. It asks the
//! system, which already reads the standard battery level of paired
//! devices. On Linux the system part is BlueZ, asked through the
//! `busctl` tool; this module understands what that tool prints.
//!
//! Only devices whose name looks like an AJAZZ device are shown, so
//! the menu never lists the user's other Bluetooth devices.

use ajazz_core::monitor::BatteryState;

/// True when a Bluetooth name looks like an AJAZZ device. The same
/// three name parts as in the Windows app; letter case does not matter.
pub fn is_candidate_name(name: &str) -> bool {
    let name = name.trim().to_uppercase();
    ["AJAZZ", "AJ159", "AJ179"]
        .iter()
        .any(|part| name.contains(part))
}

/// True when `line` is the BlueZ address of a remote device, such as
/// `/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF`.
fn is_device_path(line: &str) -> bool {
    let Some(rest) = line.strip_prefix("/org/bluez/hci") else {
        return false;
    };
    let Some((adapter, device)) = rest.split_once("/dev_") else {
        return false;
    };
    let hex = |letter: char| letter.is_ascii_hexdigit() || letter == '_';
    let number = !adapter.is_empty() && adapter.chars().all(|letter| letter.is_ascii_digit());
    number && !device.is_empty() && device.chars().all(hex)
}

/// The device addresses in what `busctl --list tree org.bluez` prints.
pub fn device_paths(tree: &str) -> Vec<&str> {
    let lines = tree.lines().map(str::trim);
    lines.filter(|line| is_device_path(line)).collect()
}

/// One value as `busctl get-property` prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Property {
    /// A text, printed as `s "AJ159 APEX"`.
    Text(String),
    /// Yes or no, printed as `b true`.
    Flag(bool),
    /// A small number, printed as `y 100`.
    Number(u8),
}

/// The text between the quotes of `s "..."`, with `\"` and `\\` read
/// as the plain signs.
fn unquote(quoted: &str) -> Option<String> {
    let inner = quoted.strip_prefix('"')?.strip_suffix('"')?;
    let mut text = String::new();
    let mut letters = inner.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => text.push(letters.next()?),
            other => text.push(other),
        }
    }
    Some(text)
}

/// Read one printed line; `None` for anything else.
fn property(line: &str) -> Option<Property> {
    let (kind, value) = line.trim().split_once(' ')?;
    match kind {
        "s" => unquote(value).map(Property::Text),
        "b" => value.parse().ok().map(Property::Flag),
        "y" => value.parse().ok().map(Property::Number),
        _ => None,
    }
}

/// The values in what `busctl get-property` prints, one per line.
/// Lines that are not understood are left out.
pub fn properties(output: &str) -> Vec<Property> {
    output.lines().filter_map(property).collect()
}

/// What the system says about one paired Bluetooth device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothDevice {
    /// The name the system shows, such as `AJ159 APEX`.
    pub name: String,
    /// The charge from 0 to 100; `None` when the device is not
    /// connected now or tells no charge.
    pub percent: Option<u8>,
}

/// Put together a device from the answers about its name and
/// connection (`identity`: `s "name"` and `b true`) and about its
/// battery (`battery`: `y 100`, or nothing when it is not connected or
/// has no battery level). `None` when the name is missing.
pub fn device_from(identity: &str, battery: Option<&str>) -> Option<BluetoothDevice> {
    let answers = properties(identity);
    let [Property::Text(name), Property::Flag(connected)] = answers.as_slice() else {
        return None;
    };
    let level = battery.map(properties).unwrap_or_default();
    let level = match level.as_slice() {
        [Property::Number(percent)] => Some(*percent),
        _ => None,
    };
    Some(known_device(name, *connected, level))
}

/// A device from what the system tells: its `name`, whether it is
/// `connected` now and the charge `level` the system keeps. The charge
/// counts only for a connected device and only from 0 to 100.
pub fn known_device(name: &str, connected: bool, level: Option<u8>) -> BluetoothDevice {
    let percent = level.filter(|percent| connected && *percent <= 100);
    BluetoothDevice {
        name: name.to_owned(),
        percent,
    }
}

/// One entry per name, sorted by name. A system can list one device
/// twice (once for each kind of Bluetooth); the entry with a charge
/// is the one that stays.
pub fn merged(mut devices: Vec<BluetoothDevice>) -> Vec<BluetoothDevice> {
    let without_charge = |device: &BluetoothDevice| device.percent.is_none();
    devices.sort_by(|a, b| (&a.name, without_charge(a)).cmp(&(&b.name, without_charge(b))));
    devices.dedup_by(|later, kept| later.name == kept.name);
    devices
}

/// The lines for the menu: one per device that looks like an AJAZZ
/// device, named `Bluetooth <name>`. A connected device with a charge
/// counts as just measured; any other one has no value.
pub fn states(devices: &[BluetoothDevice]) -> Vec<(String, BatteryState)> {
    let candidates = devices
        .iter()
        .filter(|device| is_candidate_name(&device.name));
    let state = |device: &BluetoothDevice| match device.percent {
        Some(percent) => BatteryState::Fresh { percent },
        None => BatteryState::Unknown,
    };
    candidates
        .map(|device| (format!("Bluetooth {}", device.name), state(device)))
        .collect()
}
