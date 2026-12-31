//! Tests for taking over the choices of the regular app.

use ajazz_tray::regular_app::{from_windows_file, take_over};
use ajazz_tray::settings::{alerts_text, Settings};
use ajazz_tray::texts::Language;

/// Settings read from the given names and values, as macOS keeps them.
fn from_pairs(pairs: &[(&str, &str)]) -> Settings {
    take_over(|name| {
        let found = pairs.iter().find(|(known, _)| *known == name);
        found.map(|(_, value)| (*value).to_owned())
    })
}

#[test]
fn choices_of_the_windows_app_are_taken_over() {
    let text = r#"{
        "PollSeconds": 60, "AutomaticUpdateChecks": true, "Language": "uk",
        "NotificationsEnabled": true, "AlertBelow50": false, "AlertBelow25": true,
        "AlertBelow10": true, "RecordBatteryHistory": false,
        "NotifyOnDisconnect": false, "AutomaticDockClockSync": true,
        "MonitorAulaL99": true, "MultipleTrayIcons": true,
        "DeviceAliases": {"AULA-L99": "Keyboard"}
    }"#;
    let settings = from_windows_file(text).expect("a settings file");
    assert_eq!(
        settings,
        Settings {
            aula_l99: true,
            dock_clock: true,
            interval: 60,
            language: Some(Language::Ukrainian),
            alerts: settings.alerts,
            daily_updates: true,
            unplug_alert: false,
            history: false,
            device_icons: true,
            ..Settings::default()
        }
    );
    assert_eq!(alerts_text(settings.alerts), "25,10");
}

#[test]
fn a_damaged_windows_file_gives_nothing() {
    assert_eq!(from_windows_file(""), None);
    assert_eq!(from_windows_file("[1]"), None);
}

#[test]
fn wrong_values_keep_the_defaults() {
    let text = r#"{"PollSeconds": 7, "Language": "xx", "MonitorAulaL99": "maybe"}"#;
    assert_eq!(from_windows_file(text), Some(Settings::default()));
}

#[test]
fn one_switch_turns_all_levels_off() {
    let text = r#"{"NotificationsEnabled": false, "AlertBelow10": true}"#;
    let settings = from_windows_file(text).expect("a settings file");
    assert_eq!(alerts_text(settings.alerts), "");
}

#[test]
fn choices_of_the_macos_app_are_taken_over() {
    let settings = from_pairs(&[
        ("UILanguage", "ru"),
        ("PollSeconds", "15"),
        ("NotifyLowBattery", "1"),
        ("AlertBelow10", "0"),
        ("NotifyOnDisconnect", "0"),
    ]);
    assert_eq!(settings.language, Some(Language::Russian));
    assert_eq!(settings.interval, 15);
    assert_eq!(alerts_text(settings.alerts), "50,25");
    assert!(!settings.unplug_alert);
    assert!(settings.history, "not stored, so the default stays");
}

#[test]
fn choices_of_the_high_sierra_app_are_taken_over() {
    let settings = from_pairs(&[
        ("LegacyLanguage", "uk"),
        ("LegacyPollSeconds", "120"),
        ("LegacyNotifyLow", "1"),
        ("LegacyThresholdMask", "5"),
    ]);
    assert_eq!(settings.language, Some(Language::Ukrainian));
    assert_eq!(settings.interval, 120);
    assert_eq!(alerts_text(settings.alerts), "50,10");
    let silent = from_pairs(&[("LegacyNotifyLow", "0")]);
    assert_eq!(alerts_text(silent.alerts), "");
}
