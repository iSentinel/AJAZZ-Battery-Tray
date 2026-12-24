//! Tests for the Linux desktop rules: the start-up file and the
//! arguments of the notification tool.

use ajazz_tray::notice::{notify_send_arguments, Notice};
use ajazz_tray::startup::{
    desktop_entry, is_desktop_entry_for, update_start_file, DESKTOP_FILE_NAME,
};
use std::path::PathBuf;

#[test]
fn the_start_up_file_starts_the_program_in_quotes() {
    let path = "/home/user/my apps/ajazz-tray";
    let entry = desktop_entry(path).unwrap();
    assert!(entry.starts_with("[Desktop Entry]\nType=Application\n"));
    assert!(entry.contains("\nExec=\"/home/user/my apps/ajazz-tray\"\n"));
    assert!(entry.contains("\nTerminal=false\n"));
    assert_eq!(DESKTOP_FILE_NAME, "ajazz-tray-rust.desktop");
}

#[test]
fn characters_with_a_meaning_in_the_file_are_marked() {
    let entry = desktop_entry(r#"/opt/a"b$c`d\e%f/tray"#).unwrap();
    assert!(entry.contains(r#"Exec="/opt/a\\"b\\$c\\`d\\\\e%%f/tray""#));
}

#[test]
fn a_path_with_a_line_break_gives_no_start_up_file() {
    assert_eq!(desktop_entry("/opt/tray\nExec=/bin/other"), None);
    assert!(!is_desktop_entry_for("anything", "/opt/tray\n"));
}

#[test]
fn only_the_file_for_this_very_program_counts_as_ours() {
    let path = "/opt/ajazz/ajazz-tray";
    let entry = desktop_entry(path).unwrap();
    assert!(is_desktop_entry_for(&entry, path));
    assert!(!is_desktop_entry_for(&entry, "/opt/other/ajazz-tray"));
    assert!(!is_desktop_entry_for(&entry.to_uppercase(), path));
}

#[test]
fn the_notification_texts_are_never_taken_for_options() {
    let notice = Notice {
        title: "--urgency=critical".to_owned(),
        body: "-t 0 below 25%".to_owned(),
    };
    let arguments = notify_send_arguments(&notice);
    assert_eq!(arguments.len(), 4);
    assert_eq!(arguments[0], "--app-name=AJAZZ Battery Tray");
    // Everything after "--" is plain text for the tool.
    assert_eq!(arguments[1], "--");
    assert_eq!(arguments[2], notice.title);
    assert_eq!(arguments[3], notice.body);
}

/// A new empty folder for one test.
fn test_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ajazz-start-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn turning_on_writes_the_file_and_turning_off_removes_only_it() {
    let folder = test_folder("on-off");
    let file = folder.join("autostart").join(DESKTOP_FILE_NAME);
    let other = folder.join("autostart").join("other.desktop");
    update_start_file(&file, true, Some("ours".to_owned())).unwrap();
    std::fs::write(&other, "theirs").unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "ours");
    update_start_file(&file, false, None).unwrap();
    assert!(!file.exists());
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "theirs");
    // Turning off twice is fine: the file is already gone.
    update_start_file(&file, false, None).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_failed_turn_on_keeps_the_entry_that_is_there() {
    let folder = test_folder("keep");
    let file = folder.join(DESKTOP_FILE_NAME);
    std::fs::write(&file, "earlier").unwrap();
    // No content: the program path could not be written safely.
    assert!(update_start_file(&file, true, None).is_err());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "earlier");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_folder_that_cannot_be_made_is_reported() {
    let folder = test_folder("blocked");
    // A plain file sits where the folder should be.
    std::fs::write(folder.join("autostart"), "not a folder").unwrap();
    let file = folder.join("autostart").join(DESKTOP_FILE_NAME);
    assert!(update_start_file(&file, true, Some("ours".to_owned())).is_err());
    assert_eq!(
        std::fs::read_to_string(folder.join("autostart")).unwrap(),
        "not a folder"
    );
    std::fs::remove_dir_all(&folder).unwrap();
}

#[cfg(unix)]
#[test]
fn a_link_at_the_place_of_the_file_is_replaced_and_never_followed() {
    let folder = test_folder("link");
    let target = folder.join("someone-elses-file");
    std::fs::write(&target, "precious").unwrap();
    let file = folder.join(DESKTOP_FILE_NAME);
    std::os::unix::fs::symlink(&target, &file).unwrap();
    update_start_file(&file, true, Some("ours".to_owned())).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "precious");
    assert!(!file.symlink_metadata().unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "ours");
    // Turning off removes a link itself, not what it points at.
    std::os::unix::fs::symlink(&target, folder.join("link")).unwrap();
    update_start_file(&folder.join("link"), false, None).unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "precious");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_draft_name_that_is_taken_is_left_alone() {
    let folder = test_folder("draft");
    let file = folder.join(DESKTOP_FILE_NAME);
    let taken = ajazz_tray::report_file::draft_path(&file, 0);
    std::fs::write(&taken, "not ours").unwrap();
    update_start_file(&file, true, Some("ours".to_owned())).unwrap();
    assert_eq!(std::fs::read_to_string(&taken).unwrap(), "not ours");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "ours");
    std::fs::remove_dir_all(&folder).unwrap();
}
