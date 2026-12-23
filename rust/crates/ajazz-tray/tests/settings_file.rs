//! Tests for saving the settings file safely and for taking queued
//! menu requests together.

use ajazz_core::screen::ScreenMode;
use ajazz_tray::notice::save_failed;
use ajazz_tray::request::{wait_for_settings, Request, Wake};
use ajazz_tray::settings::Settings;
use ajazz_tray::texts::Language;
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;

/// A new empty folder for one test, and the settings file inside it.
fn settings_file(test: &str) -> PathBuf {
    let name = format!("ajazz-tray-test-{}-{test}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&folder);
    folder.join("ajazz-tray").join("settings.txt")
}

/// Settings with the keyboard turned on or off.
fn keyboard(on: bool) -> Settings {
    Settings {
        aula_l99: on,
        ..Settings::default()
    }
}

/// What the worker gets when nobody asked to set the dock clock.
fn plain(settings: Settings) -> Wake {
    Wake {
        settings,
        sync_clock: false,
    }
}

#[test]
fn saved_settings_come_back_after_a_restart() {
    let path = settings_file("restart");
    assert_eq!(Settings::load(&path), Settings::default());
    keyboard(true).save(&path).unwrap();
    assert_eq!(Settings::load(&path), keyboard(true));
    keyboard(false).save(&path).unwrap();
    assert_eq!(Settings::load(&path), keyboard(false));
    // Nothing but the settings file is left in the folder.
    let left = std::fs::read_dir(path.parent().unwrap()).unwrap().count();
    assert_eq!(left, 1);
}

#[test]
fn a_failed_save_is_reported_and_leaves_the_old_file_whole() {
    let path = settings_file("failed");
    keyboard(true).save(&path).unwrap();
    // Block the place where the new text is written first.
    let blocker = path.with_file_name("settings.txt.new");
    std::fs::create_dir(&blocker).unwrap();

    assert!(keyboard(false).save(&path).is_err());
    // After a restart the old file is read in full: the keyboard is
    // still on there, which is why the failure must be shown.
    assert_eq!(Settings::load(&path), keyboard(true));
    let saved = std::fs::read_to_string(&path).unwrap();
    assert_eq!(saved, keyboard(true).to_text());
}

#[test]
fn a_save_into_an_impossible_folder_is_reported() {
    let path = settings_file("no-folder");
    let folder = path.parent().unwrap();
    std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
    // A plain file sits where the folder should be.
    std::fs::write(folder, "in the way").unwrap();
    assert!(keyboard(false).save(&path).is_err());
    assert_eq!(Settings::load(&path), Settings::default());
}

#[test]
fn the_failure_notice_warns_when_the_keyboard_would_come_back() {
    let plain = save_failed(false, Language::English);
    let warning = save_failed(true, Language::English);
    assert!(plain.body.contains("could not be saved"));
    assert!(!plain.body.contains("AULA"));
    assert!(warning.body.contains("could not be saved"));
    assert!(warning
        .body
        .contains("AULA keyboard will then be read again"));
    let russian = save_failed(true, Language::Russian);
    assert!(russian.body.contains("Не удалось сохранить"));
    assert!(russian.body.contains("AULA"));
}

#[test]
fn queued_requests_are_taken_together_and_the_newest_settings_win() {
    let (menu, requests) = channel();
    let long = Duration::from_secs(60);
    // Turned on and off again while a reading was still running.
    menu.send(Request::Apply(keyboard(true))).unwrap();
    menu.send(Request::Refresh).unwrap();
    menu.send(Request::Apply(keyboard(false))).unwrap();
    menu.send(Request::Refresh).unwrap();
    let next = wait_for_settings(&requests, long, keyboard(false));
    assert_eq!(next, Some(plain(keyboard(false))));
    // Nothing is left over to cause one more reading.
    assert!(requests.try_recv().is_err());
}

#[test]
fn waiting_ends_with_the_same_settings_or_with_a_stop() {
    let (menu, requests) = channel();
    let short = Duration::from_millis(1);
    assert_eq!(
        wait_for_settings(&requests, short, keyboard(true)),
        Some(plain(keyboard(true)))
    );
    menu.send(Request::Refresh).unwrap();
    assert_eq!(
        wait_for_settings(&requests, short, keyboard(true)),
        Some(plain(keyboard(true)))
    );
    drop(menu);
    assert_eq!(wait_for_settings(&requests, short, keyboard(true)), None);
}

#[test]
fn several_clock_requests_give_one_clock_update() {
    let (menu, requests) = channel();
    menu.send(Request::SyncClock).unwrap();
    menu.send(Request::Apply(keyboard(true))).unwrap();
    menu.send(Request::SyncClock).unwrap();
    let next = wait_for_settings(&requests, Duration::from_secs(60), keyboard(false));
    let expected = Wake {
        settings: keyboard(true),
        sync_clock: true,
    };
    assert_eq!(next, Some(expected));
    assert!(requests.try_recv().is_err());
}

#[test]
fn the_dock_clock_switch_is_off_by_default_and_saved() {
    assert!(!Settings::default().dock_clock);
    assert!(!Settings::parse("dock_clock=yes\n").dock_clock);
    let on = Settings {
        dock_clock: true,
        ..Settings::default()
    };
    assert!(on.to_text().contains("dock_clock=true\n"));
    assert_eq!(Settings::parse(&on.to_text()), on);
}

#[test]
fn the_dock_screen_choice_is_off_by_default_and_saved() {
    assert_eq!(Settings::default().dock_screen, ScreenMode::Off);
    for wrong in ["dock_screen=on\n", "dock_screen=ALWAYS\n", "dock_screen=\n"] {
        assert_eq!(Settings::parse(wrong).dock_screen, ScreenMode::Off);
    }
    for mode in [ScreenMode::Off, ScreenMode::Low, ScreenMode::Always] {
        let chosen = Settings {
            dock_screen: mode,
            ..Settings::default()
        };
        assert_eq!(Settings::parse(&chosen.to_text()), chosen);
    }
    assert!(Settings::parse("dock_screen=low\n")
        .to_text()
        .contains("dock_screen=low\n"));
}
