//! What the tray and its window tell each other.
//!
//! The window is a second process of the same program: if it fails, the
//! tray goes on. The tray writes to it everything the window shows, as
//! one block of `name=value` lines that ends with an empty line. The
//! window answers with the id of each clicked line or button, one per
//! line; a new device name goes after such an id (see [`rename_line`]).
//! Only the tray reads devices and changes files.
//!
//! ```text
//! interval=30
//! ...the other lines of the settings file...
//! startup=true
//! api=false
//! device=fresh 73|2.4 GHz dock 3151:5007 #1
//! name=2.4 GHz dock 3151:5007 #1|Desk mouse
//! off_icon=AULA L99 dongle 05AC:024F #1
//! note=Dock clock 12:30: ...
//! ```

use crate::names::cleaned;
use crate::settings::Settings;
use crate::view::View;
use ajazz_core::monitor::BatteryState;

/// The block that brings the window to the front.
pub const TO_FRONT: &str = "to-front\n\n";

/// Everything the window shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Snapshot {
    /// The choices of the user.
    pub settings: Settings,
    /// Whether the program starts at sign-in; `None` where this system
    /// has no such switch.
    pub startup: Option<bool>,
    /// Whether the local API is running.
    pub api: bool,
    /// The devices with their states.
    pub devices: Vec<(String, BatteryState)>,
    /// The usual name of every device with the name the user gave it.
    pub names: Vec<(String, String)>,
    /// The usual names of the devices the tray icon leaves out.
    pub off_icon: Vec<String>,
    /// Lines that are not about one device's charge.
    pub notes: Vec<String>,
}

/// One value on one line: a line break inside it would end the line.
fn one_line(value: &str) -> String {
    value.replace(char::is_control, " ")
}

/// Start of the line with which the window gives a device a new name.
pub const RENAME_PREFIX: &str = "rename-";

/// Start of the line that shows a device on the tray icon or leaves it
/// out; the usual name of the device follows.
pub const ON_ICON_PREFIX: &str = "on-icon-";

/// The line that asks the tray to change that for `device`.
pub fn on_icon_line(device: &str) -> String {
    format!("{ON_ICON_PREFIX}{}", one_line(device))
}

/// A device and its own name as one text. An own name never holds `|`,
/// so the last `|` is always the one between the two.
fn device_and_name(device: &str, name: &str) -> String {
    format!("{}|{}", one_line(device), one_line(name))
}

/// The device and the name in what follows [`RENAME_PREFIX`].
pub fn split_name(text: &str) -> Option<(String, String)> {
    let (device, name) = text.rsplit_once('|')?;
    Some((device.to_owned(), name.to_owned()))
}

/// The line that asks the tray to give `device` the name `name`.
pub fn rename_line(device: &str, name: &str) -> String {
    format!("{RENAME_PREFIX}{}", device_and_name(device, &cleaned(name)))
}

/// A state as it is written in a block.
fn state_text(state: BatteryState) -> String {
    match state {
        BatteryState::Fresh { percent } => format!("fresh {percent}"),
        BatteryState::Cached { percent } => format!("cached {percent}"),
        BatteryState::Unknown => "unknown".to_owned(),
        BatteryState::Disconnected => "unplugged".to_owned(),
    }
}

/// Read a state back; anything that cannot be read is "unknown".
fn state_of(text: &str) -> BatteryState {
    let (word, number) = text.split_once(' ').unwrap_or((text, ""));
    match (word, number.parse()) {
        ("fresh", Ok(percent)) => BatteryState::Fresh { percent },
        ("cached", Ok(percent)) => BatteryState::Cached { percent },
        ("unplugged", _) => BatteryState::Disconnected,
        _ => BatteryState::Unknown,
    }
}

impl Snapshot {
    /// Put together what the window shows for `view`.
    pub fn new(view: &View, settings: Settings, startup: Option<bool>, api: bool) -> Self {
        Self {
            settings,
            startup,
            api,
            devices: view.devices.clone(),
            names: view.names.clone(),
            off_icon: view.off_icon.clone(),
            notes: view.notes().to_vec(),
        }
    }

    /// The block of lines for the window.
    pub fn to_block(&self) -> String {
        let mut block = self.settings.to_text();
        if let Some(on) = self.startup {
            block += &format!("startup={on}\n");
        }
        block += &format!("api={}\n", self.api);
        for (name, state) in &self.devices {
            block += &format!("device={}|{}\n", state_text(*state), one_line(name));
        }
        for (device, name) in &self.names {
            block += &format!("name={}\n", device_and_name(device, name));
        }
        for device in &self.off_icon {
            block += &format!("off_icon={}\n", one_line(device));
        }
        for note in &self.notes {
            block += &format!("note={}\n", one_line(note));
        }
        block + "\n"
    }

    /// Read a block back. Lines that cannot be read are skipped.
    pub fn parse(block: &str) -> Self {
        let mut found = Self {
            settings: Settings::parse(block),
            ..Self::default()
        };
        for (name, value) in block.lines().filter_map(|line| line.split_once('=')) {
            match name {
                "startup" => found.startup = Some(value == "true"),
                "api" => found.api = value == "true",
                "name" => found.names.extend(split_name(value)),
                "off_icon" => found.off_icon.push(value.to_owned()),
                "note" => found.notes.push(value.to_owned()),
                "device" => {
                    let (state, device) = value.split_once('|').unwrap_or(("", value));
                    found.devices.push((device.to_owned(), state_of(state)));
                }
                _ => {}
            }
        }
        found
    }
}
