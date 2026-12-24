//! The few choices the tray remembers between starts.
//!
//! They are kept as a small text file, one `name=value` per line, so a
//! user can read and fix it by hand:
//!
//! ```text
//! aula_l99=true
//! dock_clock=false
//! dock_screen=off
//! icon_color=green
//! interval=60
//! language=auto
//! alerts=50,25,10
//! daily_updates=false
//! unplug_alert=true
//! history=true
//! device_icons=false
//! ```

use crate::icon::IconColor;
use crate::texts::Language;
use ajazz_core::alerts::Thresholds;
use ajazz_core::schedule::{normalize_interval, DEFAULT_INTERVAL};
use ajazz_core::screen::ScreenMode;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// What the user chose in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    /// Also read the AULA L99 keyboard dongle.
    pub aula_l99: bool,
    /// Also show the charge of paired AJAZZ Bluetooth devices.
    pub bluetooth: bool,
    /// Keep the clock on the dock screen set to this computer's time.
    pub dock_clock: bool,
    /// When the dock screen shows the mouse charge.
    pub dock_screen: ScreenMode,
    /// The color of the icon while the battery is fine.
    pub icon_color: IconColor,
    /// Seconds between battery readings: 15, 30, 60 or 120.
    pub interval: u32,
    /// Language of the texts; `None` means "same as Windows".
    pub language: Option<Language>,
    /// Which low battery levels raise a notification.
    pub alerts: Thresholds,
    /// Look for a newer version of this program once a day.
    pub daily_updates: bool,
    /// Raise a notification when a working receiver is unplugged.
    pub unplug_alert: bool,
    /// Write the battery history files.
    pub history: bool,
    /// Show an icon of its own for every device.
    pub device_icons: bool,
}

impl Default for Settings {
    /// Keyboard off, dock clock and dock screen left alone, one reading every 30 seconds, language of Windows,
    /// all notifications, battery history written, one icon for all devices, no daily look for a new version.
    fn default() -> Self {
        Self {
            aula_l99: false,
            bluetooth: false,
            dock_clock: false,
            dock_screen: ScreenMode::Off,
            icon_color: IconColor::Green,
            interval: DEFAULT_INTERVAL,
            language: None,
            alerts: Thresholds::default(),
            daily_updates: false,
            unplug_alert: true,
            history: true,
            device_icons: false,
        }
    }
}

impl Settings {
    /// Read settings from the text of a settings file.
    ///
    /// Never fails: unknown lines are skipped and a missing or wrong
    /// value falls back to its default, so a damaged file cannot stop
    /// the program or turn the keyboard on by accident.
    pub fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        for line in text.lines() {
            let Some((name, value)) = line.split_once('=') else {
                continue;
            };
            match (name.trim(), value.trim()) {
                ("aula_l99", value) => settings.aula_l99 = value == "true",
                ("bluetooth", value) => settings.bluetooth = value == "true",
                ("dock_clock", value) => settings.dock_clock = value == "true",
                ("dock_screen", value) => settings.dock_screen = screen_mode(value),
                ("icon_color", value) => settings.icon_color = IconColor::from_code(value),
                ("interval", value) => {
                    let seconds = value.parse().unwrap_or(DEFAULT_INTERVAL);
                    settings.interval = normalize_interval(seconds);
                }
                ("language", value) => settings.language = Language::from_code(value),
                ("daily_updates", value) => settings.daily_updates = value == "true",
                // On unless turned off, as in the defaults.
                ("unplug_alert", value) => settings.unplug_alert = value != "false",
                ("history", value) => settings.history = value != "false",
                ("device_icons", value) => settings.device_icons = value == "true",
                ("alerts", value) => settings.alerts = parse_alerts(value),
                _ => {}
            }
        }
        settings
    }

    /// The text to store in the settings file.
    pub fn to_text(&self) -> String {
        let language = self.language.map_or("auto", Language::code);
        format!(
            "aula_l99={}\nbluetooth={}\ndock_clock={}\ndock_screen={}\nicon_color={}\ninterval={}\nlanguage={language}\nalerts={}\ndaily_updates={}\nunplug_alert={}\nhistory={}\ndevice_icons={}\n",
            self.aula_l99,
            self.bluetooth,
            self.dock_clock,
            screen_code(self.dock_screen),
            self.icon_color.code(),
            self.interval,
            alerts_text(self.alerts),
            self.daily_updates,
            self.unplug_alert,
            self.history,
            self.device_icons
        )
    }

    /// Read the settings file at `path`; defaults when there is no
    /// readable file.
    pub fn load(path: &Path) -> Self {
        let saved = std::fs::read_to_string(path).ok();
        saved.map_or_else(Self::default, |saved| Self::parse(&saved))
    }

    /// Save the settings to the file at `path`, all or nothing.
    ///
    /// The text is first written in full to a new file next to it, and
    /// only then put in place of the old file in one step. So the old
    /// file is never left half written: after a failure it still holds
    /// the earlier choices, and the caller gets the error to show.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let draft = draft_path(path);
        let mut file = File::create(&draft)?;
        file.write_all(self.to_text().as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&draft, path)
    }
}

/// Where the new text is written before it replaces the file at `path`:
/// the same name with `.new` added, in the same folder.
fn draft_path(path: &Path) -> PathBuf {
    let mut name = OsString::from(path.as_os_str());
    name.push(".new");
    PathBuf::from(name)
}

/// The levels that are on, as stored in the file: `50,25,10`, or
/// nothing when all are off.
pub fn alerts_text(alerts: Thresholds) -> String {
    let limits = Thresholds::LIMITS.into_iter();
    let enabled: Vec<String> = limits
        .filter(|limit| alerts.is_enabled(*limit))
        .map(|limit| limit.to_string())
        .collect();
    enabled.join(",")
}

/// Read the list of levels that are on. Only the listed levels are
/// turned on; anything that is not 50, 25 or 10 is skipped.
pub fn parse_alerts(value: &str) -> Thresholds {
    let mut alerts = Thresholds::default();
    for limit in Thresholds::LIMITS {
        let listed = value
            .split(',')
            .any(|part| part.trim().parse() == Ok(limit));
        alerts = alerts.with(limit, listed);
    }
    alerts
}

/// The dock screen choices with their names in the file.
pub const SCREEN_MODES: [(ScreenMode, &str); 4] = [
    (ScreenMode::Off, "off"),
    (ScreenMode::Low, "low"),
    (ScreenMode::Always, "always"),
    (ScreenMode::Panel, "panel"),
];

/// The name of a dock screen choice in the settings file.
pub fn screen_code(mode: ScreenMode) -> &'static str {
    let found = SCREEN_MODES.iter().find(|(known, _)| *known == mode);
    found.map_or("off", |(_, code)| code)
}

/// The dock screen choice for a name; anything unknown means "off", so
/// a damaged file never makes the program write to the dock.
pub fn screen_mode(code: &str) -> ScreenMode {
    let found = SCREEN_MODES.iter().find(|(_, known)| *known == code);
    found.map_or(ScreenMode::Off, |(mode, _)| *mode)
}
