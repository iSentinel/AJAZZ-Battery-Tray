//! Tests for the user's own device names.

use ajazz_tray::names::{
    cleaned, prepare_file, rename, toggle_icon, with_icon, with_missing_devices, with_name, Names,
    HEADER, MAX_LENGTH,
};

const DOCK: &str = "2.4 GHz dock 3151:5007 #1";

#[test]
fn an_own_name_is_shown_in_front_of_the_usual_one() {
    let names = Names::parse(&format!("# my devices\n{DOCK} = Desk mouse \n"));
    assert_eq!(names.shown(DOCK), format!("Desk mouse ({DOCK})"));
    assert_eq!(
        names.shown("USB cable 3151:4026 #1"),
        "USB cable 3151:4026 #1"
    );
}

#[test]
fn names_that_cannot_be_used_leave_the_device_as_usual() {
    let long = "x".repeat(MAX_LENGTH + 1);
    let text = format!("{DOCK}=\nA={long}\nB=bell\u{7}\nno equals sign\n#C=hidden\n");
    let names = Names::parse(&text);
    assert_eq!(names, Names::default());
    for device in [DOCK, "A", "B", "C"] {
        assert_eq!(names.shown(device), device);
    }
}

#[test]
fn a_name_of_exactly_the_longest_length_is_used() {
    let longest = "я".repeat(MAX_LENGTH);
    let names = Names::parse(&format!("{DOCK}={longest}"));
    assert_eq!(names.shown(DOCK), format!("{longest} ({DOCK})"));
}

#[test]
fn a_missing_file_gives_no_names() {
    let nowhere = std::env::temp_dir().join("ajazz-tray-no-such-names-file.txt");
    assert_eq!(Names::load(&nowhere), Names::default());
}

#[test]
fn a_new_file_explains_itself_and_lists_the_devices() {
    let devices = [DOCK.to_owned(), "AULA L99".to_owned()];
    let text = with_missing_devices("", &devices).unwrap();
    assert_eq!(text, format!("{HEADER}{DOCK}=\nAULA L99=\n"));
    // Lines waiting to be filled in name nothing yet.
    assert_eq!(Names::parse(&text), Names::default());
    // Even without devices the explanation is written.
    assert_eq!(with_missing_devices("", &[]), Some(HEADER.to_owned()));
}

#[test]
fn only_devices_without_a_line_are_added_and_the_rest_is_kept() {
    let before = format!("# mine\n{DOCK}=Desk mouse");
    let devices = [DOCK.to_owned(), "AULA L99".to_owned()];
    let after = with_missing_devices(&before, &devices).unwrap();
    assert_eq!(after, format!("{before}\nAULA L99=\n"));
    // Nothing is missing any more: the file is left alone.
    assert_eq!(with_missing_devices(&after, &devices), None);
}

/// A new empty folder for one test.
fn test_folder(name: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("ajazz-names-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

#[test]
fn preparing_creates_the_file_and_keeps_names_already_written() {
    let folder = test_folder("prepare");
    let path = folder.join("inner").join("device-names.txt");
    prepare_file(&path, &[DOCK.to_owned()]).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        format!("{HEADER}{DOCK}=\n")
    );
    // The user fills the name in; a second device appears later.
    let filled = format!("{HEADER}{DOCK}=Desk mouse\n");
    std::fs::write(&path, &filled).unwrap();
    prepare_file(&path, &[DOCK.to_owned(), "AULA L99".to_owned()]).unwrap();
    let after = std::fs::read_to_string(&path).unwrap();
    assert_eq!(after, format!("{filled}AULA L99=\n"));
    assert_eq!(
        Names::load(&path).shown(DOCK),
        format!("Desk mouse ({DOCK})")
    );
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_file_that_cannot_be_read_is_not_replaced() {
    let folder = test_folder("unreadable");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("device-names.txt");
    // Not valid text: reading fails, and the bytes must stay.
    std::fs::write(&path, [0xFF, 0xFE, 0x00]).unwrap();
    assert!(prepare_file(&path, &[DOCK.to_owned()]).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), vec![0xFF, 0xFE, 0x00]);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_line_can_give_a_device_its_own_notification_levels() {
    use ajazz_core::alerts::Thresholds;
    let text = format!(
        "{DOCK}=Desk mouse | alerts=25, 10\nKeyboard #1= | alerts=\nPlain #1=Only a name\nOdd #1=x | volume=3\n"
    );
    let names = Names::parse(&text);
    assert_eq!(names.shown(DOCK), format!("Desk mouse ({DOCK})"));
    assert_eq!(names.shown("Keyboard #1"), "Keyboard #1");
    let levels = names.alerts();
    assert_eq!(levels.len(), 2);
    assert_eq!(levels[DOCK], Thresholds::default().with(50, false));
    let silent = Thresholds::default()
        .with(50, false)
        .with(25, false)
        .with(10, false);
    assert_eq!(levels["Keyboard #1"], silent);
    // The sign "|" ends the name.
    assert_eq!(Names::parse("A=left|right").shown("A"), "left (A)");
    // Without "alerts=" a device follows the menu.
    assert!(!levels.contains_key("Plain #1") && !levels.contains_key("Odd #1"));
}

#[test]
fn a_line_can_give_a_device_its_own_reading_interval() {
    let text = "A=Mouse | interval=300 | alerts=10\nB= | interval = 15\nC=x | interval=14\nD=x | interval=3601\nE=x | interval=soon\n";
    let names = Names::parse(text);
    let intervals = names.intervals();
    assert_eq!(intervals.len(), 2);
    assert_eq!((intervals["A"], intervals["B"]), (300, 15));
    // Both extras on one line work together.
    assert!(names.alerts().contains_key("A"));
    assert_eq!(names.shown("A"), "Mouse (A)");
}

#[test]
fn a_mistyped_list_of_levels_does_not_silence_a_device() {
    for wrong in [
        "100", "typo", "25,soon", "25,,10", "25,", "0", "-10", "25;10",
    ] {
        let names = Names::parse(&format!("A=Mouse | alerts={wrong}\n"));
        assert!(names.alerts().is_empty(), "{wrong:?}");
        // The name on the same line is still used.
        assert_eq!(names.shown("A"), "Mouse (A)", "{wrong:?}");
    }
    // A wrong line does not spoil a good one next to it.
    let mixed = Names::parse("A=x | alerts=99\nB=y | alerts= 10 \n");
    assert_eq!(mixed.alerts().keys().collect::<Vec<_>>(), ["B"]);
}

#[test]
fn a_known_model_is_shown_only_where_there_is_no_own_name() {
    let mut names = Names::parse("dock #1=Desk mouse\n");
    let model = |device: &str| (device.to_owned(), "AJAZZ AJ159 APEX".to_owned());
    names.add_models([model("dock #1"), model("dock #2")].into());
    assert_eq!(names.shown("dock #1"), "Desk mouse (dock #1)");
    assert_eq!(names.shown("dock #2"), "AJAZZ AJ159 APEX (dock #2)");
    assert_eq!(names.shown("dock #3"), "dock #3");
}

#[test]
fn a_new_name_changes_only_the_name_of_that_device() {
    let text = "# notes\nA=old | alerts=25 | interval=300\nB=other\nbroken line\n";
    let expected = "# notes\nA=new | alerts=25 | interval=300\nB=other\nbroken line\n";
    let changed = with_name(text, "A", "new");
    assert_eq!(changed, expected);
    let names = Names::parse(&changed);
    assert_eq!((names.own("A"), names.own("B")), ("new", "other"));
    assert_eq!(names.alerts(), Names::parse(text).alerts());
    assert_eq!(names.intervals().get("A"), Some(&300));
    // An empty name shows the device as usual again.
    let emptied = Names::parse(&with_name(&changed, "A", " "));
    assert_eq!(emptied.shown("A"), "A");
    assert_eq!(emptied.intervals().get("A"), Some(&300));
}

#[test]
fn a_typed_name_cannot_add_levels_or_lines() {
    assert_eq!(cleaned("  a|b\nC=1\t "), "abC=1");
    assert_eq!(cleaned(&"я".repeat(MAX_LENGTH + 5)), "я".repeat(MAX_LENGTH));
    let names = Names::parse(&with_name("", DOCK, "x | alerts=\nB=y"));
    assert_eq!(names.own(DOCK), "x  alerts=B=y");
    assert!(names.alerts().is_empty() && names.own("B").is_empty());
}

#[test]
fn a_name_is_written_to_a_new_and_to_an_existing_file() {
    let folder = std::env::temp_dir().join(format!("ajazz-rename-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let path = folder.join("device-names.txt");
    rename(&path, DOCK, "first").unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().starts_with(HEADER));
    rename(&path, DOCK, "second").unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches(DOCK).count(), 1);
    assert_eq!(Names::load(&path).own(DOCK), "second");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_model_is_not_taken_for_an_own_name() {
    let mut names = Names::default();
    names.add_models([(DOCK.to_owned(), "AJAZZ AJ159 APEX".to_owned())].into());
    assert_eq!(names.own(DOCK), "");
}

#[test]
fn a_device_is_left_off_the_icon_and_comes_back() {
    let text = "# notes\nA=icon=off | alerts=25\nB=other\n";
    assert!(Names::parse(text).off_icon().is_empty());
    let off = with_icon(text, "A", false);
    assert_eq!(off, "# notes\nA=icon=off | alerts=25 | icon=off\nB=other\n");
    let names = Names::parse(&off);
    assert!(names.off_icon().iter().eq(["A"]));
    assert_eq!(names.alerts(), Names::parse(text).alerts());
    // Giving a name keeps the choice; showing the device removes it.
    let renamed = with_name(&off, "A", "new");
    assert!(Names::parse(&renamed).off_icon().contains("A"));
    assert_eq!(with_icon(&off, "A", true), text);
}

#[test]
fn the_icon_choice_is_switched_in_the_file() {
    let folder = std::env::temp_dir().join(format!("ajazz-icon-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let path = folder.join("device-names.txt");
    toggle_icon(&path, DOCK).unwrap();
    assert!(Names::load(&path).off_icon().contains(DOCK));
    toggle_icon(&path, DOCK).unwrap();
    assert!(Names::load(&path).off_icon().is_empty());
    std::fs::remove_dir_all(folder).unwrap();
}
