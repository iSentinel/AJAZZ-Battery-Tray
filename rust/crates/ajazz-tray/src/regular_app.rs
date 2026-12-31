//! Takes over the choices made in the regular AJAZZ Battery Tray app.
//!
//! This program takes the place of that app, so its first start uses
//! what the user chose there. The regular apps for Windows, macOS and
//! High Sierra keep the same choices under slightly different names;
//! all of these names are known here. The settings of the regular app
//! are only read, never changed.

use crate::history::{add_from, file_name};
use crate::names::{
    change_file, cleaned, read_or_empty, split_line, with_changed_line, INTERVAL_RANGE,
};
use crate::settings::{alerts_text, parse_alerts, Settings};
use crate::texts::Language;
use ajazz_core::alerts::Thresholds;
use ajazz_core::schedule::normalize_interval;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

/// The key of the regular Windows app for the AULA L99 keyboard.
pub const AULA_KEY: &str = "AULA-L99";
/// The name of the only device the regular macOS app reads.
const FIRST_DOCK: &str = "2.4 GHz dock 3151:5007 #1";

/// A yes/no value as the regular apps write it: `true` in the Windows
/// file, `1` on macOS. Anything else is no answer.
fn yes_or_no(value: &str) -> Option<bool> {
    match value {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// The levels in a number of the regular apps: 1 stands for 50 %, 2 for
/// 25 % and 4 for 10 %.
fn levels_in(mask: u64) -> Thresholds {
    let mut alerts = Thresholds::default();
    for (limit, bit) in [(50, 1), (25, 2), (10, 4)] {
        alerts = alerts.with(limit, mask & bit != 0);
    }
    alerts
}

/// The low battery levels the regular app notified about.
fn levels(read: &impl Fn(&str) -> Option<String>) -> Thresholds {
    // The High Sierra app keeps all levels in one number.
    let mask = read("LegacyThresholdMask").and_then(|mask| mask.parse().ok());
    let mut alerts = mask.map_or_else(Thresholds::default, levels_in);
    for limit in Thresholds::LIMITS {
        let single = read(&format!("AlertBelow{limit}"));
        if let Some(enabled) = single.as_deref().and_then(yes_or_no) {
            alerts = alerts.with(limit, enabled);
        }
    }
    alerts
}

/// The settings that match the choices of the regular app. `read` gives
/// the stored value for a name, or `None` when there is none; such a
/// choice keeps the default of this program.
pub fn take_over(read: impl Fn(&str) -> Option<String>) -> Settings {
    let first = |names: &[&str]| names.iter().find_map(|name| read(name));
    let choice = |names: &[&str], usual| {
        let found = first(names).as_deref().and_then(yes_or_no);
        found.unwrap_or(usual)
    };
    let usual = Settings::default();
    let seconds = first(&["PollSeconds", "LegacyPollSeconds"]).and_then(|text| text.parse().ok());
    let language = first(&["Language", "UILanguage", "LegacyLanguage"]);
    // One switch of the regular app turns all battery levels off.
    let notify = choice(
        &[
            "NotificationsEnabled",
            "NotifyLowBattery",
            "LegacyNotifyLow",
        ],
        true,
    );
    let unplug = ["NotifyOnDisconnect", "LegacyNotifyDisconnect"];
    Settings {
        aula_l99: choice(&["MonitorAulaL99"], usual.aula_l99),
        dock_clock: choice(&["AutomaticDockClockSync"], usual.dock_clock),
        interval: seconds.map_or(usual.interval, normalize_interval),
        language: language.and_then(|code| Language::from_code(&code)),
        alerts: if notify {
            levels(&read)
        } else {
            parse_alerts("")
        },
        // The regular app looks for updates only while it may notify.
        daily_updates: notify && choice(&["AutomaticUpdateChecks"], usual.daily_updates),
        unplug_alert: choice(&unplug, usual.unplug_alert),
        history: choice(&["RecordBatteryHistory"], usual.history),
        device_icons: choice(&["MultipleTrayIcons"], usual.device_icons),
        ..usual
    }
}

/// The names under which macOS keeps the choices of the regular app and
/// of its edition for High Sierra.
const MACOS_APPS: [&str; 2] = [
    "com.isentinel.ajazzbatterytray",
    "com.isentinel.ajazzbatterytray.highsierra",
];

/// The app whose choices are taken over on macOS. `is_used` tells whether
/// there are choices under a name. When both apps were used, the regular
/// one counts: it needs macOS 13, so it is the one used last there.
pub fn used_macos_app(is_used: impl Fn(&str) -> bool) -> Option<&'static str> {
    MACOS_APPS.into_iter().find(|app| is_used(app))
}

/// The choices in the settings file of the regular Windows app, or
/// `None` when the text is not such a file.
pub fn from_windows_file(text: &str) -> Option<Settings> {
    let stored: Value = serde_json::from_str(text).ok()?;
    let stored = stored.as_object()?;
    Some(take_over(|name| {
        stored.get(name).map(|value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
    }))
}

/// What the regular Windows app stored for the device `key`, written the
/// way the names file has it after `=`; empty when there is nothing.
/// `stored` is the content of that app's settings file.
///
/// That app has one switch for all battery notifications. While it is
/// off, the levels of single devices do not count there, so they are left
/// out here: the device then follows the levels for every device, which
/// are taken over as "none" (see [`take_over`]).
fn own_choices(stored: &Value, key: &str) -> String {
    let choice = |group: &str| stored.get(group)?.get(key);
    let mut line = choice("DeviceAliases")
        .and_then(Value::as_str)
        .map_or_else(String::new, cleaned);
    let muted = stored.get("NotificationsEnabled").and_then(Value::as_bool) == Some(false);
    let mask = choice("DeviceAlertMasks").and_then(Value::as_u64);
    if let Some(mask) = mask.filter(|mask| !muted && *mask <= 7) {
        line += &format!(" | alerts={}", alerts_text(levels_in(mask)));
    }
    let seconds = choice("DevicePollIntervals").and_then(Value::as_u64);
    let seconds = seconds.and_then(|seconds| u32::try_from(seconds).ok());
    if let Some(seconds) = seconds.filter(|seconds| INTERVAL_RANGE.contains(seconds)) {
        line += &format!(" | interval={seconds}");
    }
    let hidden = stored.get("HiddenTrayDevices").and_then(Value::as_array);
    if hidden.is_some_and(|hidden| hidden.iter().any(|device| device == key)) {
        line += " | icon=off";
    }
    if let Some(color) = choice("DeviceTrayColors").and_then(Value::as_str) {
        line += &format!(" | color={}", cleaned(color));
    }
    if choice("DeviceDisconnectAlerts").and_then(Value::as_bool) == Some(false) {
        line += " | unplug=off";
    }
    line
}

/// Whether the names file with this `text` has a line for `device`.
fn has_line(text: &str, device: &str) -> bool {
    let mut listed = text.lines().filter_map(split_line);
    listed.any(|(name, _)| name == device)
}

/// Where this program keeps what belongs to single devices.
#[derive(Debug, Clone, Copy)]
pub struct OwnFiles<'a> {
    /// The file with the names and choices for single devices.
    pub names: &'a Path,
    /// The folder with the history files, or `None` while the user has
    /// the history turned off: then no history is taken over.
    pub history: Option<&'a Path>,
}

/// Takes over what the regular app knows about single devices, each at
/// the moment the device is seen for the first time.
#[derive(Debug)]
pub struct RegularDevices {
    /// The folder of the regular app.
    folder: PathBuf,
    /// The devices that need no further look until the next start.
    done: BTreeSet<String>,
    /// Choices that could not be saved yet, by device name.
    unsaved: BTreeMap<String, String>,
}

impl RegularDevices {
    /// Look into the `folder` of the regular app. `None` when that app
    /// was not used here.
    pub fn open(folder: PathBuf) -> Option<Self> {
        folder.is_dir().then(|| Self {
            folder,
            done: BTreeSet::new(),
            unsaved: BTreeMap::new(),
        })
    }

    /// The content of the settings file of the regular app; empty when
    /// there is none. A file that cannot be read or is damaged is an error.
    fn stored(&self) -> io::Result<Value> {
        let text = read_or_empty(&self.folder.join("settings.json"))?;
        if text.is_empty() {
            return Ok(Value::Null);
        }
        Ok(serde_json::from_str(&text)?)
    }

    /// Choices that could not be saved yet, by device name, each written
    /// like the text after `=` in the names file. They are to be used all
    /// the same.
    pub fn unsaved(&self) -> &BTreeMap<String, String> {
        &self.unsaved
    }

    /// The history file of the regular app for `device`, which that app
    /// knows under `key`.
    fn history_file(&self, key: &str, device: &str) -> PathBuf {
        self.folder.join(match key {
            AULA_KEY => "aula-l99-history.csv".to_owned(),
            // The macOS app has a single file, for the first dock.
            _ if cfg!(target_os = "macos") && device == FIRST_DOCK => {
                "battery-history.csv".to_owned()
            }
            _ => format!("ajazz-{key}-history.csv"),
        })
    }

    /// Take over the choices and the history of `device`, which the
    /// regular app knows under `key`. Returns whether there was
    /// something new.
    ///
    /// This happens once: afterwards the device has a line in the names
    /// file, and a device with a line is left alone. So a later change
    /// in this program is never undone. After an error nothing counts as
    /// taken over: the next call tries again, and until then the choices
    /// are in [`RegularDevices::unsaved`].
    pub fn take_over(
        &mut self,
        (device, key): (&str, &str),
        files: OwnFiles<'_>,
        now: u64,
    ) -> io::Result<bool> {
        if self.done.contains(device) {
            return Ok(false);
        }
        // Asked first: the user's own line counts, whatever the files of
        // the regular app say and even when they cannot be read.
        let names = read_or_empty(files.names);
        if names.as_deref().is_ok_and(|text| has_line(text, device)) {
            self.unsaved.remove(device);
            self.done.insert(device.to_owned());
            return Ok(false);
        }
        let choices = own_choices(&self.stored()?, key);
        self.unsaved.insert(device.to_owned(), choices.clone());
        names?;
        let taken = self.save(
            (device, &choices),
            &self.history_file(key, device),
            files,
            now,
        )?;
        self.unsaved.remove(device);
        self.done.insert(device.to_owned());
        Ok(taken)
    }

    /// Write the `choices` for `device` and the lines of the regular app's
    /// `history` file to the files of this program. Returns false when
    /// there is nothing to write.
    fn save(
        &self,
        (device, choices): (&str, &str),
        history: &Path,
        files: OwnFiles<'_>,
        now: u64,
    ) -> io::Result<bool> {
        let own_history = match files.history {
            Some(folder) if history.try_exists()? => Some(folder.join(file_name(device))),
            _ => None,
        };
        if choices.is_empty() && own_history.is_none() {
            return Ok(false);
        }
        // The line comes last: without it the next start tries again.
        if let Some(own_history) = own_history {
            add_from(&own_history, history, now)?;
        }
        change_file(files.names, |text| {
            Some(with_changed_line(text, device, |_| choices.to_owned()))
        })?;
        Ok(true)
    }
}
