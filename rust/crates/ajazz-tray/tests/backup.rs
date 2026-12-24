//! Tests for the copy of the settings.

use ajazz_tray::backup::copy_files;
use std::path::PathBuf;

/// A new empty folder for one test.
fn test_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ajazz-copy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_copy_is_saved_and_brought_back() {
    let live = test_folder("round-trip");
    let copy = live.join("settings-copy");
    std::fs::write(live.join("settings.txt"), "interval=60\n").unwrap();
    std::fs::write(live.join("device-names.txt"), "A=Desk mouse\n").unwrap();
    std::fs::write(live.join("local-api.txt"), "Token: secret\n").unwrap();
    assert_eq!(copy_files(&live, &copy).unwrap(), 2);
    // Only the two files with choices are copied, never the token file.
    assert!(!copy.join("local-api.txt").exists());
    // The user changes things, then brings the copy back.
    std::fs::write(live.join("settings.txt"), "interval=15\n").unwrap();
    std::fs::remove_file(live.join("device-names.txt")).unwrap();
    assert_eq!(copy_files(&copy, &live).unwrap(), 2);
    let read = |name: &str| std::fs::read_to_string(live.join(name)).unwrap();
    assert_eq!(read("settings.txt"), "interval=60\n");
    assert_eq!(read("device-names.txt"), "A=Desk mouse\n");
    std::fs::remove_dir_all(&live).unwrap();
}

#[test]
fn a_missing_file_is_skipped_and_its_counterpart_is_kept() {
    let live = test_folder("partial");
    let copy = live.join("settings-copy");
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::write(copy.join("settings.txt"), "interval=120\n").unwrap();
    std::fs::write(live.join("device-names.txt"), "A=Kept\n").unwrap();
    // The copy has no names file: the names in use stay.
    assert_eq!(copy_files(&copy, &live).unwrap(), 1);
    let names = std::fs::read_to_string(live.join("device-names.txt")).unwrap();
    assert_eq!(names, "A=Kept\n");
    std::fs::remove_dir_all(&live).unwrap();
}

#[test]
fn nothing_to_copy_and_a_blocked_folder_are_told_apart() {
    let live = test_folder("empty");
    assert_eq!(copy_files(&live.join("no-copy-yet"), &live).unwrap(), 0);
    // A plain file sits where the copy folder should be.
    std::fs::write(live.join("settings.txt"), "interval=60\n").unwrap();
    std::fs::write(live.join("blocked"), "not a folder").unwrap();
    assert!(copy_files(&live, &live.join("blocked")).is_err());
    assert_eq!(
        std::fs::read_to_string(live.join("blocked")).unwrap(),
        "not a folder"
    );
    std::fs::remove_dir_all(&live).unwrap();
}
