//! Tests for saving the settings file safely and for taking queued
//! menu requests together.

use ajazz_core::monitor::Event;
use ajazz_core::screen::ScreenMode;
use ajazz_tray::notice::{
    clock_result, is_wanted, osascript_arguments, report_result, save_failed, ComesBack, Notice,
};
use ajazz_tray::report_file::{draft_path, replace_report};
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
        bluetooth: on,
        ..Settings::default()
    }
}

/// What the worker gets when nobody asked to set the dock clock.
fn plain(settings: Settings) -> Wake {
    Wake::plain(settings)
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
    let keyboard_back = ComesBack::after(keyboard(true), keyboard(false));
    let plain = save_failed(ComesBack::default(), Language::English);
    let warning = save_failed(keyboard_back, Language::English);
    assert!(plain.body.contains("could not be saved"));
    assert!(!plain.body.contains("AULA"));
    assert!(warning.body.contains("could not be saved"));
    assert!(warning
        .body
        .contains("AULA keyboard will then be read again"));
    let russian = save_failed(keyboard_back, Language::Russian);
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
        quit: false,
        save_report: false,
        edit_names: false,
        show_chart: false,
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
fn the_daily_look_for_a_new_version_is_off_by_default_and_saved() {
    assert!(!Settings::default().daily_updates);
    assert!(!Settings::parse("daily_updates=yes\n").daily_updates);
    let on = Settings {
        daily_updates: true,
        ..Settings::default()
    };
    assert_eq!(Settings::parse(&on.to_text()), on);
}

#[test]
fn unplug_alert_and_history_are_on_until_turned_off() {
    let start = Settings::parse("");
    assert!(start.unplug_alert && start.history);
    let off = Settings::parse("unplug_alert=false\nhistory=false\n");
    assert!(!off.unplug_alert && !off.history);
    assert_eq!(Settings::parse(&off.to_text()), off);

    let low = Event::LowBattery { below: 10 };
    assert!(is_wanted(Event::ReceiverDisconnected, start) && is_wanted(low, start));
    assert!(!is_wanted(Event::ReceiverDisconnected, off) && is_wanted(low, off));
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

#[test]
fn a_failed_save_warns_when_the_dock_clock_switch_would_come_back() {
    let clock = |on| Settings {
        dock_clock: on,
        ..Settings::default()
    };
    // Turned off now, but the file still says on.
    let back = ComesBack::after(clock(true), clock(false));
    assert!(back.dock_clock && !back.keyboard);
    let warning = save_failed(back, Language::English);
    assert!(warning.body.contains("could not be saved"));
    assert!(warning
        .body
        .contains("dock clock will then be set by itself again"));
    assert!(!warning.body.contains("AULA"));
    // Turning it on, or leaving it as it is, needs no warning.
    assert_eq!(
        ComesBack::after(clock(false), clock(true)),
        ComesBack::default()
    );
    assert_eq!(
        ComesBack::after(clock(true), clock(true)),
        ComesBack::default()
    );
}

#[test]
fn the_clock_result_names_docks_that_did_not_take_the_time() {
    let all = clock_result(2, 2, Language::English).body;
    assert!(all.contains("took the time: 2") && !all.contains("did not take"));
    let partly = clock_result(2, 1, Language::English).body;
    assert!(partly.contains("took the time: 1"));
    assert!(partly.contains("did not take the time: 1"));
    let none = clock_result(1, 0, Language::Russian).body;
    assert!(none.contains("принявших время: 0") && none.contains("не принявших время: 1"));
    let no_dock = clock_result(0, 0, Language::English).body;
    assert!(no_dock.contains("No dock found") && !no_dock.contains("took"));
}

#[test]
fn a_failed_save_warns_when_the_dock_screen_choice_would_come_back() {
    let screen = |mode| Settings {
        dock_screen: mode,
        ..Settings::default()
    };
    let (off, low, always) = (ScreenMode::Off, ScreenMode::Low, ScreenMode::Always);
    // Turned off now, but the file still says that the charge is shown.
    let back = ComesBack::after(screen(always), screen(off));
    assert!(back.dock_screen && !back.dock_clock && !back.keyboard);
    let warning = save_failed(back, Language::English);
    assert!(warning.body.contains("shown on the dock screen again"));
    // Changing between the two ways of showing, or turning it on,
    // needs no warning.
    assert_eq!(
        ComesBack::after(screen(always), screen(low)),
        ComesBack::default()
    );
    assert_eq!(
        ComesBack::after(screen(off), screen(low)),
        ComesBack::default()
    );
}

#[test]
fn the_macos_notification_text_never_becomes_part_of_the_script() {
    let notice = Notice {
        title: "AJAZZ \"dock\" #1".to_owned(),
        body: "below 25%\" & (do shell script \"x\") & \"".to_owned(),
    };
    let arguments = osascript_arguments(&notice);
    assert_eq!(arguments.len(), 8);
    // Three script lines, each after "-e"; none holds the texts.
    for pair in arguments[..6].chunks(2) {
        assert_eq!(pair[0], "-e");
        assert!(!pair[1].contains("dock") && !pair[1].contains("shell"));
    }
    assert_eq!(arguments[6], notice.title);
    assert_eq!(arguments[7], notice.body);
}

#[test]
fn a_request_to_close_is_passed_on_with_whatever_else_is_waiting() {
    let (sender, requests) = channel();
    sender.send(Request::Refresh).unwrap();
    sender.send(Request::Quit).unwrap();
    sender.send(Request::Apply(keyboard(true))).unwrap();
    let next = wait_for_settings(&requests, Duration::from_secs(60), keyboard(false));
    let next = next.unwrap();
    assert!(next.quit);
    assert_eq!(next.settings, keyboard(true));
    // Without such a request the worker goes on.
    sender.send(Request::Refresh).unwrap();
    let next = wait_for_settings(&requests, Duration::from_secs(60), keyboard(false));
    assert!(!next.unwrap().quit);
}

#[test]
fn several_report_requests_give_one_report() {
    let (menu, requests) = channel();
    menu.send(Request::SaveReport).unwrap();
    menu.send(Request::SaveReport).unwrap();
    let next = wait_for_settings(&requests, Duration::from_secs(60), keyboard(false));
    let expected = Wake {
        settings: keyboard(false),
        sync_clock: false,
        quit: false,
        save_report: true,
        edit_names: false,
        show_chart: false,
    };
    assert_eq!(next, Some(expected));
    assert!(requests.try_recv().is_err());
}

#[test]
fn the_report_result_names_the_file_or_says_it_failed() {
    let saved = report_result(Some("C:\\Users\\me\\report.txt"), Language::English);
    assert_eq!(
        saved.body,
        "Diagnostic report saved: C:\\Users\\me\\report.txt"
    );
    let failed = report_result(None, Language::Russian);
    assert_eq!(failed.body, "Не удалось сохранить отчёт диагностики.");
    assert_eq!(saved.title, failed.title);
}

#[test]
fn a_new_report_replaces_the_old_one_and_leaves_no_draft() {
    let path = report_file("report");
    replace_report(&path, b"first report\n").unwrap();
    replace_report(&path, b"second report\n").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "second report\n");
    let folder = path.parent().unwrap();
    let names: Vec<_> = std::fs::read_dir(folder).unwrap().flatten().collect();
    assert_eq!(names.len(), 1, "only the report itself is left");
}

/// A new empty folder for one test, and the report file inside it.
fn report_file(test: &str) -> PathBuf {
    settings_file(test).with_file_name("diagnostic-report.txt")
}

#[test]
fn a_failed_report_save_keeps_the_old_report_whole() {
    let path = report_file("report-failed");
    replace_report(&path, b"old evidence\n").unwrap();
    // A folder sits where the report must go, so the last step fails.
    let blocked = path.with_file_name("blocked");
    std::fs::create_dir(&blocked).unwrap();
    std::fs::write(blocked.join("kept.txt"), "kept").unwrap();

    assert!(replace_report(&blocked, b"new report\n").is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "old evidence\n");
    // The draft made by the failed call is gone again.
    assert!(!draft_path(&blocked, 0).exists());
}

#[test]
fn a_file_already_at_the_draft_name_is_left_alone() {
    let path = report_file("report-draft-taken");
    replace_report(&path, b"old evidence\n").unwrap();
    let taken = draft_path(&path, 0);
    std::fs::write(&taken, "someone else's file").unwrap();

    replace_report(&path, b"new report\n").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new report\n");
    assert_eq!(
        std::fs::read_to_string(&taken).unwrap(),
        "someone else's file"
    );
    assert!(!draft_path(&path, 1).exists());
}

#[cfg(unix)]
#[test]
fn a_link_at_the_draft_name_is_never_followed() {
    let path = report_file("report-draft-link");
    replace_report(&path, b"old evidence\n").unwrap();
    let victim = path.with_file_name("other-file.txt");
    std::fs::write(&victim, "must stay").unwrap();
    let link = draft_path(&path, 0);
    std::os::unix::fs::symlink(&victim, &link).unwrap();

    replace_report(&path, b"new report\n").unwrap();
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "must stay");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new report\n");
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
}

#[test]
fn the_save_gives_up_when_every_draft_name_is_taken() {
    let path = report_file("report-drafts-full");
    replace_report(&path, b"old evidence\n").unwrap();
    for attempt in 0..16 {
        std::fs::write(draft_path(&path, attempt), "taken").unwrap();
    }
    assert!(replace_report(&path, b"new report\n").is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "old evidence\n");
    assert_eq!(
        std::fs::read_to_string(draft_path(&path, 15)).unwrap(),
        "taken"
    );
}

#[test]
fn a_request_for_the_names_file_is_passed_on_once() {
    let (menu, requests) = channel();
    menu.send(Request::EditNames).unwrap();
    menu.send(Request::EditNames).unwrap();
    let next = wait_for_settings(&requests, Duration::from_secs(60), keyboard(false));
    let expected = Wake {
        edit_names: true,
        ..plain(keyboard(false))
    };
    assert_eq!(next, Some(expected));
}
