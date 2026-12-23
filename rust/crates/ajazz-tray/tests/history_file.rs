//! Tests for the battery history files, in a folder of their own.

use ajazz_core::history::{Reading, HEADER, KEEP_SECONDS};
use ajazz_tray::history::{file_name, read_samples, History};
use std::path::PathBuf;

/// 2026-12-23 22:06:06 UTC in seconds since 1970.
const MOMENT: u64 = 1_798_063_566;
const DOCK: &str = "2.4 GHz dock 3151:5007 #1";

/// An empty folder for one test.
fn folder(test: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ajazz-history-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    folder
}

#[test]
fn readings_are_written_as_lines_and_repeats_are_left_out() {
    let folder = folder("lines");
    let mut history = History::new(folder.clone());
    history.record(DOCK, MOMENT, Reading::Online(57)).unwrap();
    history
        .record(DOCK, MOMENT + 30, Reading::Online(57))
        .unwrap();
    history
        .record(DOCK, MOMENT + 60, Reading::Online(56))
        .unwrap();
    history
        .record(DOCK, MOMENT + 90, Reading::Unavailable)
        .unwrap();
    let path = folder.join(file_name(DOCK));
    assert_eq!(path.file_name().unwrap(), "2-4-GHz-dock-3151-5007--1.csv");
    let text = std::fs::read_to_string(&path).unwrap();
    let expected = format!(
        "{HEADER}\n2026-12-23T22:06:06Z,57,online\n\
         2026-12-23T22:07:06Z,56,online\n2026-12-23T22:07:36Z,,unavailable\n"
    );
    assert_eq!(text, expected);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn every_device_has_its_own_file() {
    let folder = folder("devices");
    let mut history = History::new(folder.clone());
    history.record(DOCK, MOMENT, Reading::Online(57)).unwrap();
    history
        .record("AULA L99 #1", MOMENT, Reading::Online(80))
        .unwrap();
    assert_eq!(read_samples(&folder.join(file_name(DOCK))).len(), 1);
    assert_eq!(read_samples(&folder.join("AULA-L99--1.csv")).len(), 1);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn an_old_file_is_continued_and_cleaned_after_a_restart() {
    let folder = folder("restart");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(file_name(DOCK));
    let old = format!(
        "{HEADER}\n2026-10-01T00:00:00Z,90,online\nhalf a li\n\
         2026-12-23T22:06:06.0000000+00:00,57,online\n"
    );
    std::fs::write(&path, old).unwrap();
    let mut history = History::new(folder.clone());
    // Same value one minute later: nothing new to write.
    history
        .record(DOCK, MOMENT + 60, Reading::Online(57))
        .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, format!("{HEADER}\n2026-12-23T22:06:06Z,57,online\n"));
    // A day later the lines older than 30 days are removed again.
    let later = MOMENT + KEEP_SECONDS + 10;
    history.record(DOCK, later, Reading::Online(40)).unwrap();
    let samples = read_samples(&path);
    assert_eq!(samples.len(), 1);
    assert_eq!(samples[0].reading, Reading::Online(40));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_folder_that_cannot_be_made_gives_an_error() {
    let folder = folder("blocked");
    std::fs::write(&folder, "a file, not a folder").unwrap();
    let mut history = History::new(folder.join("inside"));
    assert!(history.record(DOCK, MOMENT, Reading::Online(57)).is_err());
    std::fs::remove_file(folder).unwrap();
}

#[test]
fn hours_left_come_from_the_file_of_the_device() {
    let folder = folder("hours");
    let mut history = History::new(folder.clone());
    // 60 % to 54 % in one hour, one line every ten minutes.
    for step in 0..7u8 {
        let time = MOMENT + u64::from(step) * 600;
        history
            .record(DOCK, time, Reading::Online(60 - step))
            .unwrap();
    }
    let now = MOMENT + 3600;
    let hours = history.hours_left(DOCK, now).unwrap();
    assert!((hours - 9.0).abs() < 1e-9);
    assert_eq!(history.hours_left("AULA L99 #1", now), None);
    std::fs::remove_dir_all(folder).unwrap();
}
