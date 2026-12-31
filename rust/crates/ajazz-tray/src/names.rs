//! Own names for devices, shown in the menu next to the usual name.
//!
//! They live in a small text file the user edits by hand, one device
//! per line: the usual device name, `=`, the own name.
//!
//! ```text
//! # comment lines start with "#"
//! 2.4 GHz dock 3151:5007 #1=Desk mouse
//! AULA L99 dongle 05AC:024F #1=Keyboard | alerts=10
//! ```
//!
//! After the name a line can carry the device's own notification
//! levels: `| alerts=` and a list out of 50, 25 and 10. They take the
//! place of the levels chosen in the menu for this device only; an
//! empty list keeps the device silent.
//!
//! A line can also carry the device's own reading interval:
//! `| interval=300` reads this device every 300 seconds at most, while
//! the others follow the menu. From 15 to 3600 seconds.
//!
//! With `| icon=off` the tray icon and its tooltip leave this device
//! out. It is still read, listed and watched for a low battery.
//!
//! `| color=teal` gives the device its own icon color, and with
//! `| unplug=off` it raises no notification when it is unplugged.
//!
//! A name belongs to the usual device name, which numbers devices of
//! the same kind in the order the system lists them (`#1`, `#2`). It
//! is not tied to one piece of hardware: two identical receivers can
//! swap names after a restart or after being plugged in again.
//!
//! The names are for display only. History files and everything sent
//! to a device keep using the usual name.

use crate::icon::IconColor;
use crate::report_file::replace_report;
use crate::settings::{alerts_text, parse_alerts};
use ajazz_core::alerts::Thresholds;
use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::Path;

/// The longest own name, in characters. Longer names are not used.
pub const MAX_LENGTH: usize = 40;

/// The explanation at the top of a new names file.
pub const HEADER: &str = "\
# Your own names for the devices in the AJAZZ tray menu.
# Write a name after \"=\" and save the file; the menu shows it after
# the next battery reading. A name can have up to 40 characters.
# Nothing after \"=\" means: show the device as usual.
# Own notification levels for one device go after the name, like
#   My mouse | alerts=25,10
# (a list out of 50, 25 and 10; \"alerts=\" alone means none).
# An own reading interval in seconds (15 to 3600) goes there too:
#   My keyboard | interval=300
# The device is then read less often than the others.
# With \"icon=off\" the tray icon does not show this device:
#   My keyboard | icon=off
# With \"color=teal\" its icon has this color while the battery is
# fine (green, blue, purple, teal, pink or slate), and \"unplug=off\"
# means no notification when it is unplugged.
# So a name cannot contain the sign \"|\".
# A name belongs to a place in the list (\"#1\", \"#2\"), not to one
# piece of hardware: two receivers of the same kind can swap places
# after a restart or after plugging them in again.
";

/// The own names by usual device name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Names {
    by_device: BTreeMap<String, String>,
    /// Mouse models told by the mice, shown where there is no own name.
    models: BTreeMap<String, String>,
    alerts: BTreeMap<String, Thresholds>,
    intervals: BTreeMap<String, u32>,
    off_icon: BTreeSet<String>,
    colors: BTreeMap<String, IconColor>,
    quiet_unplug: BTreeSet<String>,
}

/// The own name in `value` if it can be used: not empty, not longer
/// than [`MAX_LENGTH`] and without control characters.
fn usable(value: &str) -> Option<&str> {
    let name = value.trim();
    let fits = !name.is_empty() && name.chars().count() <= MAX_LENGTH;
    (fits && !name.chars().any(char::is_control)).then_some(name)
}

/// The notification levels in one part of a line after the name:
/// `alerts=25,10`, or `alerts=` alone for none. Any other part gives
/// nothing, and so does a list with anything that is not 50, 25 or
/// 10: a typing mistake must not silence a device, so that device
/// keeps the levels chosen in the menu.
pub(crate) fn own_alerts(part: &str) -> Option<Thresholds> {
    let (key, levels) = part.split_once('=')?;
    if key.trim() != "alerts" {
        return None;
    }
    let known = |level: &str| {
        let level = level.trim().parse::<u8>();
        level.is_ok_and(|level| Thresholds::LIMITS.contains(&level))
    };
    let usable = levels.trim().is_empty() || levels.split(',').all(known);
    usable.then(|| parse_alerts(levels))
}

/// The shortest and the longest own reading interval, in seconds.
pub const INTERVAL_RANGE: std::ops::RangeInclusive<u32> = 15..=3600;

/// The reading interval in one part of a line after the name:
/// `interval=300`. Any other part, or a number out of range, gives
/// nothing.
pub(crate) fn own_interval(part: &str) -> Option<u32> {
    let (key, seconds) = part.split_once('=')?;
    let seconds: u32 = seconds.trim().parse().ok()?;
    (key.trim() == "interval" && INTERVAL_RANGE.contains(&seconds)).then_some(seconds)
}

/// The icon color in one part of a line after the name: `color=teal`.
/// Any other part, or a color that does not exist, gives nothing.
pub(crate) fn own_color(part: &str) -> Option<IconColor> {
    let (key, code) = part.split_once('=')?;
    let mut all = IconColor::ALL.iter();
    let found = all.find(|(_, known, _)| *known == code.trim())?;
    (key.trim() == "color").then_some(found.0)
}

/// Whether one part of a line after the name turns `key` off, such as
/// `icon=off`.
pub(crate) fn turns_off(part: &str, key: &str) -> bool {
    let setting = part.split_once('=');
    setting.is_some_and(|(found, value)| found.trim() == key && value.trim() == "off")
}

/// Split one line of the file into the device and what follows `=`.
/// Comment lines and lines without `=` give nothing.
pub fn split_line(line: &str) -> Option<(&str, &str)> {
    if line.trim_start().starts_with('#') {
        return None;
    }
    let (device, value) = line.split_once('=')?;
    Some((device.trim(), value))
}

/// Whether the file can hold a line for a device of this name: reading
/// the line must give the same name again. A Bluetooth name with `=` or
/// with spaces around it, for example, does not fit.
pub(crate) fn fits_file(device: &str) -> bool {
    let line = format!("{device}=");
    split_line(&line) == Some((device, "")) && !device.contains(char::is_control)
}

impl Names {
    /// Read the names from the text of a names file.
    ///
    /// Never fails: lines that cannot be used are skipped, so a damaged
    /// file only means that devices are shown as usual.
    pub fn parse(text: &str) -> Self {
        let mut names = Self::default();
        for (device, value) in text.lines().filter_map(split_line) {
            names.add_line(device, value);
        }
        names
    }

    /// Remember what one line of the file says: `value` is the text after
    /// `device=`.
    pub fn add_line(&mut self, device: &str, value: &str) {
        let mut parts = value.split('|');
        if let Some(name) = parts.next().and_then(usable) {
            self.by_device.insert(device.to_owned(), name.to_owned());
        }
        for part in parts {
            self.take_part(device, part);
        }
    }

    /// Remember what one part of a line after the name says. The first
    /// of several levels, intervals or colors counts.
    fn take_part(&mut self, device: &str, part: &str) {
        let device = device.to_owned();
        if let Some(levels) = own_alerts(part) {
            self.alerts.entry(device).or_insert(levels);
        } else if let Some(seconds) = own_interval(part) {
            self.intervals.entry(device).or_insert(seconds);
        } else if let Some(color) = own_color(part) {
            self.colors.entry(device).or_insert(color);
        } else if turns_off(part, "icon") {
            self.off_icon.insert(device);
        } else if turns_off(part, "unplug") {
            self.quiet_unplug.insert(device);
        }
    }

    /// Read the names file at `path`; no names when there is no
    /// readable file.
    pub fn load(path: &Path) -> Self {
        let saved = std::fs::read_to_string(path).ok();
        saved.map_or_else(Self::default, |saved| Self::parse(&saved))
    }

    /// The own notification levels, by usual device name. A device
    /// that is not listed uses the levels chosen in the menu.
    pub fn alerts(&self) -> &BTreeMap<String, Thresholds> {
        &self.alerts
    }

    /// The own reading intervals in seconds, by usual device name. A
    /// device that is not listed is read as often as the menu says.
    pub fn intervals(&self) -> &BTreeMap<String, u32> {
        &self.intervals
    }

    /// The usual names of the devices the tray icon leaves out.
    pub fn off_icon(&self) -> &BTreeSet<String> {
        &self.off_icon
    }

    /// The own icon colors, by usual device name. A device that is not
    /// listed has the color chosen for the program.
    pub fn colors(&self) -> &BTreeMap<String, IconColor> {
        &self.colors
    }

    /// The usual names of the devices that raise no notification when
    /// they are unplugged.
    pub fn quiet_unplug(&self) -> &BTreeSet<String> {
        &self.quiet_unplug
    }

    /// The line of the names file with everything chosen for `device`,
    /// or `None` when the file cannot hold a device of this name.
    pub fn line(&self, device: &str) -> Option<String> {
        if !fits_file(device) {
            return None;
        }
        let mut line = format!("{device}=");
        line += self.own(device);
        if let Some(levels) = self.alerts.get(device) {
            line += &format!(" | alerts={}", alerts_text(*levels));
        }
        if let Some(seconds) = self.intervals.get(device) {
            line += &format!(" | interval={seconds}");
        }
        if self.off_icon.contains(device) {
            line += " | icon=off";
        }
        if let Some(color) = self.colors.get(device) {
            line += &format!(" | color={}", color.code());
        }
        if self.quiet_unplug.contains(device) {
            line += " | unplug=off";
        }
        Some(line)
    }

    /// Show the mouse model where the user gave no own name. `models`
    /// are the model names by usual device name.
    pub fn add_models(&mut self, models: BTreeMap<String, String>) {
        self.models = models;
    }

    /// The name the user gave this device; empty when there is none.
    pub fn own(&self, device: &str) -> &str {
        self.by_device.get(device).map_or("", String::as_str)
    }

    /// How a device is shown: `Desk mouse (2.4 GHz dock 3151:5007 #1)`
    /// with an own name or a known mouse model, else the usual name alone.
    /// The usual name is always part of it, so two devices with the same
    /// own name are still told apart.
    pub fn shown(&self, device: &str) -> String {
        let own = self.by_device.get(device);
        match own.or_else(|| self.models.get(device)) {
            Some(name) => format!("{name} ({device})"),
            None => device.to_owned(),
        }
    }
}

/// The text of the names file with a line for every device in
/// `devices` that has none yet, or `None` when nothing is missing.
///
/// Everything already in the file stays exactly as it is; new lines
/// (`device=`, ready to be filled in) are only added at the end. An
/// empty file gets the explanation [`HEADER`] first.
pub fn with_missing_devices(text: &str, devices: &[String]) -> Option<String> {
    let listed: Vec<&str> = text
        .lines()
        .filter_map(split_line)
        .map(|line| line.0)
        .collect();
    let is_missing = |device: &&String| !listed.contains(&device.as_str());
    let missing: Vec<&String> = devices.iter().filter(is_missing).collect();
    if missing.is_empty() && !text.is_empty() {
        return None;
    }
    let mut next = if text.is_empty() {
        HEADER.to_owned()
    } else {
        text.to_owned()
    };
    if !next.ends_with('\n') {
        next.push('\n');
    }
    for device in missing {
        next.push_str(device);
        next.push_str("=\n");
    }
    Some(next)
}

/// A typed name in the form the names file can hold: without `|` and
/// control characters, and not longer than [`MAX_LENGTH`].
pub fn cleaned(typed: &str) -> String {
    let allowed = |letter: &char| *letter != '|' && !letter.is_control();
    let kept: String = typed.trim().chars().filter(allowed).collect();
    let short: String = kept.trim().chars().take(MAX_LENGTH).collect();
    short.trim_end().to_owned()
}

/// The text of the names file with what follows `=` on the line of
/// `device` replaced by what `change` makes of it. The line is added
/// when there is none; all other lines stay as they are.
pub(crate) fn with_changed_line(
    text: &str,
    device: &str,
    change: impl Fn(&str) -> String,
) -> String {
    let device_line = [device.to_owned()];
    let text = with_missing_devices(text, &device_line).unwrap_or_else(|| text.to_owned());
    let changed = |line: &str| match split_line(line) {
        Some((listed, value)) if listed == device => format!("{device}={}\n", change(value)),
        _ => format!("{line}\n"),
    };
    text.lines().map(changed).collect()
}

/// Make the names file at `path` ready for editing: create it with the
/// explanation when there is none, and add a line for every device in
/// `devices` that has none yet.
pub fn prepare_file(path: &Path, devices: &[String]) -> std::io::Result<()> {
    change_file(path, |text| with_missing_devices(text, devices))
}

/// The text of the file at `path`; a missing file counts as empty.
pub(crate) fn read_or_empty(path: &Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        read => read,
    }
}

/// Replace the text of the file at `path` with what `change` makes of
/// it; `None` leaves the file alone. A missing file counts as empty.
///
/// A file that exists but cannot be read is left alone and reported as
/// an error, so the user's names are never replaced by an empty file.
/// The new text takes the place of the old file in one step.
pub(crate) fn change_file(
    path: &Path,
    change: impl Fn(&str) -> Option<String>,
) -> std::io::Result<()> {
    let Some(next) = change(&read_or_empty(path)?) else {
        return Ok(());
    };
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    replace_report(path, next.as_bytes())
}
