//! One choice for one device, as the window sends it and as the names
//! file keeps it.
//!
//! In the file a choice is a part of the device's line (see
//! [`crate::names`]). The window sends the same words to the tray:
//!
//! ```text
//! own-name=Desk mouse|2.4 GHz dock 3151:5007 #1
//! own-alerts=25,10|2.4 GHz dock 3151:5007 #1
//! own-alerts|2.4 GHz dock 3151:5007 #1
//! ```
//!
//! A word without `=` means: like the other devices.

use crate::icon::IconColor;
use crate::names::{
    change_file, cleaned, fits_file, own_alerts, own_color, own_interval, with_changed_line,
};
use crate::settings::alerts_text;
use ajazz_core::alerts::Thresholds;
use std::io::ErrorKind;
use std::path::Path;

/// Start of the line with which the window sends a choice.
const PREFIX: &str = "own-";

/// Something the user can choose for one device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnChoice {
    /// The own name; empty for the usual one.
    Name(String),
    /// The own notification levels; `None` for those of the program.
    Alerts(Option<Thresholds>),
    /// The own reading interval in seconds; `None` for the usual one.
    Interval(Option<u32>),
    /// Whether the tray icon shows the device.
    OnIcon(bool),
    /// The own icon color; `None` for that of the program.
    Color(Option<IconColor>),
    /// Whether unplugging the device raises a notification.
    UnplugAlert(bool),
}

impl OwnChoice {
    /// The choice as one word or as `word=value`, without `|`.
    fn to_text(&self) -> String {
        match self {
            Self::Name(name) => format!("name={}", cleaned(name)),
            Self::Alerts(Some(levels)) => format!("alerts={}", alerts_text(*levels)),
            Self::Alerts(None) => "alerts".to_owned(),
            Self::Interval(Some(seconds)) => format!("interval={seconds}"),
            Self::Interval(None) => "interval".to_owned(),
            Self::OnIcon(true) => "icon".to_owned(),
            Self::OnIcon(false) => "icon=off".to_owned(),
            Self::Color(Some(color)) => format!("color={}", color.code()),
            Self::Color(None) => "color".to_owned(),
            Self::UnplugAlert(true) => "unplug".to_owned(),
            Self::UnplugAlert(false) => "unplug=off".to_owned(),
        }
    }

    /// Read the text of a choice back; `None` when it means nothing.
    fn parse(text: &str) -> Option<Self> {
        match text {
            "alerts" => return Some(Self::Alerts(None)),
            "interval" => return Some(Self::Interval(None)),
            "icon" => return Some(Self::OnIcon(true)),
            "icon=off" => return Some(Self::OnIcon(false)),
            "color" => return Some(Self::Color(None)),
            "unplug" => return Some(Self::UnplugAlert(true)),
            "unplug=off" => return Some(Self::UnplugAlert(false)),
            _ => {}
        }
        if let Some(name) = text.strip_prefix("name=") {
            return Some(Self::Name(cleaned(name)));
        }
        let alerts = own_alerts(text).map(|levels| Self::Alerts(Some(levels)));
        let interval = || own_interval(text).map(|seconds| Self::Interval(Some(seconds)));
        let color = || own_color(text).map(|color| Self::Color(Some(color)));
        alerts.or_else(interval).or_else(color)
    }

    /// The line that asks the tray to use this choice for `device`.
    pub fn to_line(&self, device: &str) -> String {
        let device = device.replace(char::is_control, " ");
        format!("{PREFIX}{}|{device}", self.to_text())
    }

    /// The device and the choice in a line of the window.
    pub fn from_line(line: &str) -> Option<(String, Self)> {
        let (choice, device) = line.strip_prefix(PREFIX)?.split_once('|')?;
        Some((device.to_owned(), Self::parse(choice)?))
    }

    /// What follows `=` on a device's line, `value`, with this choice in
    /// it. All other parts stay as they are.
    fn put_into(&self, value: &str) -> String {
        let (name, others) = value.split_once('|').unwrap_or((value, ""));
        if let Self::Name(own) = self {
            let rest = value.get(name.len()..).unwrap_or_default();
            let gap = if rest.is_empty() { "" } else { " " };
            return format!("{}{gap}{rest}", cleaned(own));
        }
        let choice = self.to_text();
        let key = choice.split('=').next().unwrap_or_default();
        let same = |part: &&str| part.split('=').next().map(str::trim) == Some(key);
        let mut line = name.trim_end().to_owned();
        let kept = others.split('|').filter(|part| !same(part));
        let new = choice.contains('=').then_some(choice.as_str());
        for part in kept
            .chain(new)
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            line += " | ";
            line += part;
        }
        line
    }
}

/// The text of the names file with `choice` made for `device`. The line
/// is added when there is none; all other lines stay as they are.
pub fn with_choice(text: &str, device: &str, choice: &OwnChoice) -> String {
    with_changed_line(text, device, |value| choice.put_into(value))
}

/// Make `choice` for `device` in the names file at `path`. It is an
/// error when the file cannot hold a device of this name; the file then
/// stays as it is.
pub fn save_choice(path: &Path, device: &str, choice: &OwnChoice) -> std::io::Result<()> {
    if !fits_file(device) {
        return Err(ErrorKind::InvalidInput.into());
    }
    change_file(path, |text| Some(with_choice(text, device, choice)))
}
