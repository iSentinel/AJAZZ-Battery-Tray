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

/// The most devices that are looked at in one reading. BlueZ also
/// lists devices it only saw nearby, which can be many; the limit
/// keeps one reading short.
pub const MAX_DEVICES: usize = 32;

/// The device addresses in what `busctl --list tree org.bluez` prints,
/// at most [`MAX_DEVICES`] of them.
pub fn device_paths(tree: &str) -> Vec<&str> {
    let lines = tree.lines().map(str::trim);
    let devices = lines.filter(|line| is_device_path(line));
    devices.take(MAX_DEVICES).collect()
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
    /// The charge from 1 to 100 that the system keeps; `None` when
    /// the device is not connected now or tells no charge.
    pub percent: Option<u8>,
}

/// What BlueZ tells about one device before its battery is asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// The name the system shows.
    pub name: String,
    /// True when the device is connected now.
    pub connected: bool,
}

/// Read the answer about a device's name, pairing and connection
/// (`s "name"`, `b true`, `b true`). `None` when the answer is not
/// understood, when the device is not paired (BlueZ also lists devices
/// it only saw nearby) or when its name does not look like AJAZZ, so
/// no further question is asked about such a device.
pub fn identity(answer: &str) -> Option<Identity> {
    let answers = properties(answer);
    let [Property::Text(name), Property::Flag(paired), Property::Flag(connected)] =
        answers.as_slice()
    else {
        return None;
    };
    let wanted = *paired && is_candidate_name(name);
    wanted.then(|| Identity {
        name: name.clone(),
        connected: *connected,
    })
}

/// Put together a device from its [`Identity`] and the answer about
/// its battery (`y 100`, or nothing when it has no battery level).
/// The charge counts only for a connected device and from 1 to 100.
pub fn device_from(identity: Identity, battery: Option<&str>) -> BluetoothDevice {
    let level = battery.map(properties).unwrap_or_default();
    let level = match level.as_slice() {
        [Property::Number(percent)] => Some(*percent),
        _ => None,
    };
    known_device(&identity.name, identity.connected, level)
}

/// A device from what the system tells: its `name`, whether it is
/// `connected` now and the charge `level` the system keeps. The charge
/// counts only for a connected device and only from 1 to 100.
pub fn known_device(name: &str, connected: bool, level: Option<u8>) -> BluetoothDevice {
    let percent = level.filter(|percent| connected && (1..=100).contains(percent));
    BluetoothDevice {
        name: name.to_owned(),
        percent,
    }
}

/// Two entries of the same hardware as one: the name that looks like
/// AJAZZ stays (the earlier one when both or neither do), and so does
/// a charge, whichever entry had it.
fn joined(earlier: &BluetoothDevice, later: BluetoothDevice) -> BluetoothDevice {
    let later_named = is_candidate_name(&later.name) && !is_candidate_name(&earlier.name);
    let name = if later_named {
        later.name
    } else {
        earlier.name.clone()
    };
    BluetoothDevice {
        name,
        percent: earlier.percent.or(later.percent),
    }
}

/// One entry per piece of hardware, sorted by name. Each device comes
/// with the address the system knows it by; the address is only used
/// here and never shown or stored. A system can list one device twice
/// (once for each kind of Bluetooth, even under two names): entries
/// with the same address become one that keeps the AJAZZ name and the
/// charge. Two devices with the same name but different addresses
/// both stay, and so does every entry without an address.
pub fn merged(devices: Vec<(String, BluetoothDevice)>) -> Vec<BluetoothDevice> {
    let mut kept: Vec<(String, BluetoothDevice)> = Vec::new();
    for (address, device) in devices {
        let same = |entry: &&mut (String, BluetoothDevice)| entry.0 == address;
        match kept.iter_mut().find(same).filter(|_| !address.is_empty()) {
            Some(earlier) => earlier.1 = joined(&earlier.1, device),
            None => kept.push((address, device)),
        }
    }
    let mut devices: Vec<BluetoothDevice> = kept.into_iter().map(|(_, device)| device).collect();
    // A steady order; devices with the same name keep the order given.
    devices.sort_by(|a, b| a.name.cmp(&b.name));
    devices
}

/// Start of the usual name of every Bluetooth device.
pub const LINE_START: &str = "Bluetooth ";

/// The lines for the menu: one per device that looks like an AJAZZ
/// device, named `Bluetooth <name>`. A name that is already taken by
/// an earlier line gets ` #2`, ` #3` and so on, until it is free, so
/// no two lines ever have the same name. The charge is the value the
/// system keeps, not one this program measured, so it is shown as
/// "last known"; a device without one has no value.
pub fn states(devices: &[BluetoothDevice]) -> Vec<(String, BatteryState)> {
    let candidates = devices
        .iter()
        .filter(|device| is_candidate_name(&device.name));
    let mut lines: Vec<(String, BatteryState)> = Vec::new();
    for device in candidates {
        let state = match device.percent {
            Some(percent) => BatteryState::Cached { percent },
            None => BatteryState::Unknown,
        };
        let plain = format!("{LINE_START}{}", device.name);
        let taken = |name: &String| lines.iter().any(|(used, _)| used == name);
        let numbered = (2..).map(|number| format!("{plain} #{number}"));
        let mut names = std::iter::once(plain.clone()).chain(numbered);
        if let Some(name) = names.find(|name| !taken(name)) {
            lines.push((name, state));
        }
    }
    lines
}
