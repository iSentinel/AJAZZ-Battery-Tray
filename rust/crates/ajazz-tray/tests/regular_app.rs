//! Tests for taking over the choices of the regular app.

use ajazz_core::history::{parse_row, HEADER};
use ajazz_tray::history::{file_name, read_samples};
use ajazz_tray::names::Names;
use ajazz_tray::regular_app::{
    from_windows_file, take_over, used_macos_app, OwnFiles, RegularDevices, AULA_KEY,
};
use ajazz_tray::settings::{alerts_text, Settings};
use ajazz_tray::texts::Language;
use std::fs;
use std::path::PathBuf;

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
        history: Some(&history),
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
        history: Some(&folder.join("history")),
    };
    let mut devices = RegularDevices::open(regular).unwrap();
    assert!(!devices.take_over((DOCK, "DEF"), files, 0).unwrap());
    assert!(!names.exists());
    fs::remove_dir_all(&folder).unwrap();
    assert!(RegularDevices::open(folder).is_none());
}

#[test]
fn a_file_of_the_windows_app_itself_is_understood() {
    let (folder, regular) = regular_app("real", AULA_KEY);
    fs::write(regular.join("settings.json"), WINDOWS_FILE).unwrap();
    let names = folder.join("names.txt");
    let files = OwnFiles {
        names: &names,
        history: Some(&folder.join("history")),
    };
    let mut devices = RegularDevices::open(regular).unwrap();
    // The key that app made for the path in the test of `ajazz-hid`.
    let dock_key = "7EF9FDF204682456819BDFB06B62D8139DC0E4CBF7D624B7C515867023D3FB84";
    for device in [(DOCK, dock_key), (KEYBOARD, AULA_KEY)] {
        assert!(devices.take_over(device, files, 0).unwrap());
    }
    let taken = Names::load(&names);
    let dock = "Миша \"Desk\" | alerts=25,10 | interval=120 | color=teal | unplug=off";
    assert_eq!(taken.line(DOCK), Some(format!("{DOCK}={dock}")));
    assert_eq!(
        taken.line(KEYBOARD),
        Some(format!("{KEYBOARD}=Keyboard | icon=off"))
    );
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn levels_of_a_device_do_not_count_while_all_notifications_are_off() {
    let (folder, regular) = regular_app("muted", AULA_KEY);
    let on = r#""NotificationsEnabled": true"#;
    assert!(WINDOWS_FILE.contains(on));
    let text = WINDOWS_FILE.replace(on, r#""NotificationsEnabled": false"#);
    fs::write(regular.join("settings.json"), &text).unwrap();
    let names = folder.join("names.txt");
    let files = OwnFiles {
        names: &names,
        history: None,
    };
    let key = "7EF9FDF204682456819BDFB06B62D8139DC0E4CBF7D624B7C515867023D3FB84";
    let mut devices = RegularDevices::open(regular).unwrap();
    assert!(devices.take_over((DOCK, key), files, 0).unwrap());
    // The device follows the levels for every device, and those are off.
    assert!(Names::load(&names).alerts().is_empty());
    assert_eq!(alerts_text(from_windows_file(&text).unwrap().alerts), "");
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn with_the_history_off_only_the_choices_come_along() {
    let (folder, regular) = regular_app("no-history", AULA_KEY);
    fs::write(regular.join("aula-l99-history.csv"), EARLIER).unwrap();
    let names = folder.join("names.txt");
    let files = OwnFiles {
        names: &names,
        history: None,
    };
    let now = parse_row(LATER).unwrap().time;
    let mut devices = RegularDevices::open(regular).unwrap();
    assert!(devices.take_over((KEYBOARD, AULA_KEY), files, now).unwrap());
    assert_eq!(Names::load(&names).own(KEYBOARD), "Desk  one");
    assert!(!folder.join("history").exists());
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_second_try_adds_no_history_line_twice() {
    let (folder, regular) = regular_app("again", AULA_KEY);
    fs::write(
        regular.join("aula-l99-history.csv"),
        format!("{EARLIER}\n{LATER}\n"),
    )
    .unwrap();
    let (names, history) = (folder.join("names.txt"), folder.join("history"));
    let files = OwnFiles {
        names: &names,
        history: Some(&history),
    };
    let now = parse_row(LATER).unwrap().time + 60;
    for _ in 0..2 {
        let mut devices = RegularDevices::open(regular.clone()).unwrap();
        assert!(devices.take_over((KEYBOARD, AULA_KEY), files, now).unwrap());
        assert_eq!(read_samples(&history.join(file_name(KEYBOARD))).len(), 2);
        // As if the program had ended before it could write the names.
        fs::remove_file(&names).unwrap();
    }
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn what_cannot_be_read_is_tried_again() {
    let (folder, regular) = regular_app("unreadable", AULA_KEY);
    let (names, history) = (folder.join("names.txt"), folder.join("history"));
    let files = OwnFiles {
        names: &names,
        history: Some(&history),
    };
    let device = (KEYBOARD, AULA_KEY);
    let mut devices = RegularDevices::open(regular.clone()).unwrap();
    // A folder in the place of a file cannot be read as one.
    let old_history = regular.join("aula-l99-history.csv");
    fs::create_dir(&old_history).unwrap();
    assert!(devices.take_over(device, files, 0).is_err());
    assert!(!names.exists(), "not marked as taken over");
    assert!(devices.unsaved()[KEYBOARD].starts_with("Desk  one"));

    fs::remove_dir(&old_history).unwrap();
    let settings = regular.join("settings.json");
    let whole = fs::read_to_string(&settings).unwrap();
    fs::write(&settings, &whole[..20]).unwrap();
    assert!(devices.take_over(device, files, 0).is_err());
    assert!(!names.exists());

    fs::write(&settings, whole).unwrap();
    assert!(devices.take_over(device, files, 0).unwrap());
    assert!(devices.unsaved().is_empty());
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn an_own_line_counts_even_when_the_old_files_cannot_be_read() {
    let (folder, regular) = regular_app("own-line", AULA_KEY);
    let names = folder.join("names.txt");
    let files = OwnFiles {
        names: &names,
        history: Some(&folder.join("history")),
    };
    let device = (KEYBOARD, AULA_KEY);
    let mut devices = RegularDevices::open(regular.clone()).unwrap();
    // A folder in the place of the history file cannot be read as one.
    fs::create_dir(regular.join("aula-l99-history.csv")).unwrap();
    assert!(devices.take_over(device, files, 0).is_err());
    assert!(!devices.unsaved().is_empty());

    // The user gives the device a name here before the next try.
    let own = format!("{KEYBOARD}=My keyboard\n");
    fs::write(&names, &own).unwrap();
    assert!(!devices.take_over(device, files, 0).unwrap());
    assert!(devices.unsaved().is_empty(), "nothing covers the own name");

    // The next start, with damaged settings of the regular app as well.
    fs::write(regular.join("settings.json"), "{").unwrap();
    let mut devices = RegularDevices::open(regular).unwrap();
    assert!(!devices.take_over(device, files, 0).unwrap());
    assert!(devices.unsaved().is_empty());
    assert_eq!(fs::read_to_string(&names).unwrap(), own);
    fs::remove_dir_all(&folder).unwrap();
}
