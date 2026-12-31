//! Tests for taking over the choices of the regular app.

use ajazz_tray::regular_app::{from_windows_file, take_over, used_macos_app};
use ajazz_tray::settings::{alerts_text, Settings};
use ajazz_tray::texts::Language;

/// A file written by the `AppSettings.Save` of the regular Windows app
/// itself, with a made-up device.
const WINDOWS_FILE: &str = include_str!("data/regular-windows-settings.json");

/// Settings read from the given names and values, as macOS keeps them.
fn from_pairs(pairs: &[(&str, &str)]) -> Settings {
    take_over(|name| {
        let found = pairs.iter().find(|(known, _)| *known == name);
        found.map(|(_, value)| (*value).to_owned())
    })
}

#[test]
fn choices_of_the_windows_app_are_taken_over() {
    let settings = from_windows_file(WINDOWS_FILE).expect("a settings file");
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

#[test]
fn the_newer_macos_app_counts_when_both_were_used() {
    let (newer, older) = (
        "com.isentinel.ajazzbatterytray",
        "com.isentinel.ajazzbatterytray.highsierra",
    );
    assert_eq!(used_macos_app(|_| true), Some(newer));
    assert_eq!(used_macos_app(|app| app == older), Some(older));
    assert_eq!(used_macos_app(|_| false), None);
}
