//! Tests for the rule that only one copy of the program runs.

use ajazz_tray::single::{claim, Claim};
use std::path::PathBuf;

/// A fresh lock file place for one test.
fn lock_file(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ajazz-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder.join("ajazz-tray").join("running.lock")
}

#[test]
fn a_second_copy_is_refused_until_the_first_one_ends() {
    let path = lock_file("single");
    // The folder does not exist before the first start.
    let first = claim(&path);
    assert!(matches!(first, Claim::Only(_)));
    assert!(matches!(claim(&path), Claim::AlreadyRunning));
    // The file stays after the end; only the lock counts.
    drop(first);
    assert!(path.exists());
    assert!(matches!(claim(&path), Claim::Only(_)));
}

#[test]
fn a_place_that_cannot_be_used_does_not_stop_the_program() {
    let path = lock_file("single-folder");
    std::fs::create_dir_all(&path).unwrap();
    assert!(matches!(claim(&path), Claim::Unavailable));
}
