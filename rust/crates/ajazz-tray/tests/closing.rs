//! Tests for the rule that closing the tray never takes longer than
//! the fixed waiting time.

use ajazz_tray::closing::{is_requested, Closing, CLOSING_TIME};
use std::time::{Duration, Instant};

#[test]
fn nothing_times_out_before_exit_is_chosen() {
    let closing = Closing::default();
    let much_later = Instant::now() + Duration::from_secs(3600);
    assert!(!closing.is_closing());
    assert_eq!(closing.deadline(), None);
    assert!(!closing.timed_out(much_later));
}

#[test]
fn closing_waits_fifteen_seconds_and_not_longer() {
    let start = Instant::now();
    let mut closing = Closing::default();
    assert!(closing.start(start));
    assert!(closing.is_closing());
    assert_eq!(closing.deadline(), Some(start + CLOSING_TIME));
    assert_eq!(CLOSING_TIME, Duration::from_secs(15));
    assert!(!closing.timed_out(start));
    assert!(!closing.timed_out(start + Duration::from_millis(14_999)));
    assert!(closing.timed_out(start + CLOSING_TIME));
    assert!(closing.timed_out(start + Duration::from_secs(60)));
}

#[test]
fn a_second_exit_does_not_move_the_deadline() {
    let start = Instant::now();
    let mut closing = Closing::default();
    assert!(closing.start(start));
    // A queued second click ten seconds later changes nothing.
    assert!(!closing.start(start + Duration::from_secs(10)));
    assert_eq!(closing.deadline(), Some(start + CLOSING_TIME));
    assert!(closing.timed_out(start + CLOSING_TIME));
}

#[test]
fn a_request_to_close_counts_once() {
    let name = format!("ajazz-close-{}.request", std::process::id());
    let path = std::env::temp_dir().join(name);
    assert!(!is_requested(&path));
    std::fs::write(&path, "").unwrap();
    assert!(is_requested(&path));
    assert!(!is_requested(&path));
}
