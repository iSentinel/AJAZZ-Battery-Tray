//! Takes over the choices made in the regular AJAZZ Battery Tray app.
//!
//! This program takes the place of that app, so its first start uses
//! what the user chose there. The regular apps for Windows, macOS and
//! High Sierra keep the same choices under slightly different names;
//! all of these names are known here. The settings of the regular app
//! are only read, never changed.

use crate::settings::Settings;
use crate::texts::Language;
use ajazz_core::alerts::Thresholds;
use ajazz_core::schedule::normalize_interval;
use serde_json::Value;

/// A yes/no value as the regular apps write it: `true` in the Windows
/// file, `1` on macOS. Anything else is no answer.
fn yes_or_no(value: &str) -> Option<bool> {
    match value {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

/// The low battery levels the regular app notified about.
fn levels(read: &impl Fn(&str) -> Option<String>) -> Thresholds {
    let mask = read("LegacyThresholdMask").and_then(|mask| mask.parse::<u8>().ok());
    let mut alerts = Thresholds::default();
    // The High Sierra app keeps all levels in one number: 1 stands for
    // 50 %, 2 for 25 % and 4 for 10 %.
    for (limit, bit) in [(50, 1), (25, 2), (10, 4)] {
        let single = read(&format!("AlertBelow{limit}"));
        let single = single.as_deref().and_then(yes_or_no);
        let enabled = single.or(mask.map(|mask| mask & bit != 0));
        alerts = alerts.with(limit, enabled.unwrap_or(true));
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
            crate::settings::parse_alerts("")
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
