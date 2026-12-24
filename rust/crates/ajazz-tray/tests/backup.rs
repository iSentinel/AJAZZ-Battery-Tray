//! Tests for the copy of the settings.

use ajazz_tray::backup::{copy_files, copy_files_with, put_file, CopyError};
use std::path::{Path, PathBuf};

/// A new empty folder for one test.
fn test_folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ajazz-copy-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// The text of a file, or `None` when it is missing.
fn read(folder: &Path, name: &str) -> Option<String> {
    std::fs::read_to_string(folder.join(name)).ok()
}

#[test]
fn a_copy_is_saved_and_brought_back() {
    let live = test_folder("round-trip");
    let copy = live.join("settings-copy");
    std::fs::write(live.join("settings.txt"), "interval=60\n").unwrap();
    std::fs::write(live.join("device-names.txt"), "A=Desk mouse\n").unwrap();
    std::fs::write(live.join("local-api.txt"), "Token: secret\n").unwrap();
    assert_eq!(copy_files(&live, &copy), Ok(2));
    // Only the two files with choices are copied, never the token file.
    assert!(!copy.join("local-api.txt").exists());
    // The user changes things, then brings the copy back.
    std::fs::write(live.join("settings.txt"), "interval=15\n").unwrap();
    std::fs::remove_file(live.join("device-names.txt")).unwrap();
    assert_eq!(copy_files(&copy, &live), Ok(2));
    assert_eq!(read(&live, "settings.txt").unwrap(), "interval=60\n");
    assert_eq!(read(&live, "device-names.txt").unwrap(), "A=Desk mouse\n");
    std::fs::remove_dir_all(&live).unwrap();
}

#[test]
fn a_new_copy_takes_the_place_of_the_whole_old_one() {
    let live = test_folder("snapshot");
    let copy = live.join("settings-copy");
    std::fs::write(live.join("settings.txt"), "interval=60\n").unwrap();
    std::fs::write(live.join("device-names.txt"), "A=Old name\n").unwrap();
    assert_eq!(copy_files(&live, &copy), Ok(2));
    // The names file is gone when the next copy is saved: the copy
    // must not keep the old names next to the new settings.
    std::fs::remove_file(live.join("device-names.txt")).unwrap();
    assert_eq!(copy_files(&live, &copy), Ok(1));
    assert_eq!(read(&copy, "device-names.txt"), None);
    // Bringing that copy back also leaves no names file behind.
    std::fs::write(live.join("device-names.txt"), "A=Newer\n").unwrap();
    assert_eq!(copy_files(&copy, &live), Ok(1));
    assert_eq!(read(&live, "device-names.txt"), None);
    std::fs::remove_dir_all(&live).unwrap();
}

#[test]
fn a_failure_at_the_second_file_puts_the_first_one_back() {
    let live = test_folder("roll-back");
    let copy = live.join("settings-copy");
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::write(copy.join("settings.txt"), "interval=120\n").unwrap();
    std::fs::write(copy.join("device-names.txt"), "A=From copy\n").unwrap();
    std::fs::write(live.join("settings.txt"), "interval=15\n").unwrap();
    std::fs::write(live.join("device-names.txt"), "A=In use\n").unwrap();
    let no_names = |path: &Path, content: Option<&[u8]>| {
        if path.ends_with("device-names.txt") {
            return Err(std::io::Error::other("names cannot be written"));
        }
        put_file(path, content)
    };
    assert_eq!(
        copy_files_with(&copy, &live, &no_names),
        Err(CopyError::Unchanged)
    );
    assert_eq!(read(&live, "settings.txt").unwrap(), "interval=15\n");
    assert_eq!(read(&live, "device-names.txt").unwrap(), "A=In use\n");
    // The same failure while saving keeps the earlier copy whole.
    assert_eq!(
        copy_files_with(&live, &copy, &no_names),
        Err(CopyError::Unchanged)
    );
    assert_eq!(read(&copy, "settings.txt").unwrap(), "interval=120\n");
    assert_eq!(read(&copy, "device-names.txt").unwrap(), "A=From copy\n");
    std::fs::remove_dir_all(&live).unwrap();
}

#[test]
fn a_failure_that_cannot_be_undone_is_told_apart() {
    let live = test_folder("partial");
    let copy = live.join("settings-copy");
    std::fs::create_dir_all(&copy).unwrap();
    std::fs::write(copy.join("settings.txt"), "interval=120\n").unwrap();
    std::fs::write(copy.join("device-names.txt"), "A=From copy\n").unwrap();
    std::fs::write(live.join("settings.txt"), "interval=15\n").unwrap();
    // The first file is written once; every later step fails, also
    // the one that would put the first file back.
    let steps = std::cell::Cell::new(0);
    let once = |path: &Path, content: Option<&[u8]>| {
        steps.set(steps.get() + 1);
        if steps.get() > 1 {
            return Err(std::io::Error::other("disk is full"));
        }
        put_file(path, content)
    };
    assert_eq!(
        copy_files_with(&copy, &live, &once),
        Err(CopyError::Partial)
    );
    assert_eq!(read(&live, "settings.txt").unwrap(), "interval=120\n");
    std::fs::remove_dir_all(&live).unwrap();
}

#[test]
fn nothing_to_copy_and_a_blocked_folder_are_told_apart() {
    let live = test_folder("empty");
    assert_eq!(copy_files(&live.join("no-copy-yet"), &live), Ok(0));
    // A plain file sits where the copy folder should be.
    std::fs::write(live.join("settings.txt"), "interval=60\n").unwrap();
    std::fs::write(live.join("blocked"), "not a folder").unwrap();
    assert_eq!(
        copy_files(&live, &live.join("blocked")),
        Err(CopyError::Unchanged)
    );
    assert_eq!(read(&live, "blocked").unwrap(), "not a folder");
    // An empty copy folder changes nothing in the settings in use.
    std::fs::create_dir_all(live.join("empty-copy")).unwrap();
    assert_eq!(copy_files(&live.join("empty-copy"), &live), Ok(0));
    assert_eq!(read(&live, "settings.txt").unwrap(), "interval=60\n");
    std::fs::remove_dir_all(&live).unwrap();
}
