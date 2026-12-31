//! Tests for taking over the choices of the regular app.

use ajazz_core::history::{parse_row, HEADER};
use ajazz_tray::history::{file_name, read_samples};
use ajazz_tray::names::Names;
use ajazz_tray::regular_app::{from_windows_file, take_over, OwnFiles, RegularDevices, AULA_KEY};
use ajazz_tray::settings::{alerts_text, Settings};
use ajazz_tray::texts::Language;
use std::fs;
use std::path::PathBuf;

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

const DOCK: &str = "2.4 GHz dock 3151:5007 #1";
const KEYBOARD: &str = "AULA L99 dongle 05AC:024F #1";
/// Two history lines and a moment shortly after them.
const EARLIER: &str = "2026-12-23T22:06:06.0000000+00:00,57,online";
const LATER: &str = "2026-12-23T22:16:06Z,56,online";

/// An empty folder for one test, and in it the folder of the regular app
/// with a settings file that has choices for the device `key`.
fn regular_app(test: &str, key: &str) -> (PathBuf, PathBuf) {
    let folder = std::env::temp_dir().join(format!("ajazz-regular-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    let regular = folder.join("AJAZZBatteryTray");
    fs::create_dir_all(&regular).unwrap();
    let text = format!(
        r#"{{"DeviceAliases": {{"{key}": "Desk | one"}}, "DeviceAlertMasks": {{"{key}": 6}},
            "DevicePollIntervals": {{"{key}": 300}}, "HiddenTrayDevices": ["{key}"],
            "DeviceTrayColors": {{"{key}": "teal"}}, "DeviceDisconnectAlerts": {{"{key}": false}}}}"#
    );
    fs::write(regular.join("settings.json"), text).unwrap();
    (folder, regular)
}

#[test]
fn a_device_brings_its_choices_and_history_once() {
    let (folder, regular) = regular_app("once", AULA_KEY);
    let old = format!("{HEADER}\n{EARLIER}\n");
    fs::write(regular.join("aula-l99-history.csv"), &old).unwrap();
    let (names, history) = (folder.join("names.txt"), folder.join("history"));
    fs::create_dir_all(&history).unwrap();
    let own_history = history.join(file_name(KEYBOARD));
    fs::write(&own_history, format!("{HEADER}\n{LATER}\n")).unwrap();
    let files = OwnFiles {
        names: &names,
        history: &history,
    };
    let now = parse_row(LATER).unwrap().time + 60;
    let device = (KEYBOARD, AULA_KEY);
    let start = || RegularDevices::open(regular.clone()).unwrap();

    assert!(start().take_over(device, files, now).unwrap());
    let line = Names::load(&names).line(KEYBOARD).unwrap();
    let choices = "Desk  one | alerts=25,10 | interval=300 | icon=off | color=teal | unplug=off";
    assert_eq!(line, format!("{KEYBOARD}={choices}"));
    let both = [EARLIER, LATER].map(|row| parse_row(row).unwrap());
    assert_eq!(read_samples(&own_history), both);

    // A later start leaves the line and the history alone.
    fs::write(&names, format!("{KEYBOARD}=\n")).unwrap();
    assert!(!start().take_over(device, files, now).unwrap());
    assert_eq!(
        fs::read_to_string(&names).unwrap(),
        format!("{KEYBOARD}=\n")
    );
    assert_eq!(read_samples(&own_history).len(), 2);
    // The file of the regular app is as it was.
    let kept = fs::read_to_string(regular.join("aula-l99-history.csv")).unwrap();
    assert_eq!(kept, old);
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_device_the_regular_app_does_not_know_changes_nothing() {
    let (folder, regular) = regular_app("unknown", "ABC");
    let names = folder.join("names.txt");
    let files = OwnFiles {
        names: &names,
        history: &folder.join("history"),
    };
    let mut devices = RegularDevices::open(regular).unwrap();
    assert!(!devices.take_over((DOCK, "DEF"), files, 0).unwrap());
    assert!(!names.exists());
    fs::remove_dir_all(&folder).unwrap();
    assert!(RegularDevices::open(folder).is_none());
}
