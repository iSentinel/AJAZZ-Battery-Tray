//! Tests for the Linux desktop rules: the start-up file and the
//! arguments of the notification tool.

use ajazz_tray::notice::{notify_send_arguments, Notice};
use ajazz_tray::startup::{desktop_entry, is_desktop_entry_for, DESKTOP_FILE_NAME};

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
