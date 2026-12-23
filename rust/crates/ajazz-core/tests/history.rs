//! Tests for the battery history rules and its file format.

use ajazz_core::history::{
    format_row, parse_row, retain, should_record, Reading, Sample, HEADER, KEEP_ROWS, KEEP_SECONDS,
};
use ajazz_core::monitor::BatteryState;

/// 2026-12-23 22:06:06 UTC in seconds since 1970.
const MOMENT: u64 = 1_798_063_566;

fn sample(time: u64, reading: Reading) -> Sample {
    Sample { time, reading }
}

#[test]
fn rows_look_like_the_ones_of_the_windows_app() {
    let online = sample(MOMENT, Reading::Online(57));
    assert_eq!(format_row(online), "2026-12-23T22:06:06Z,57,online");
    let asleep = sample(MOMENT, Reading::Unavailable);
    assert_eq!(format_row(asleep), "2026-12-23T22:06:06Z,,unavailable");
    let gone = sample(0, Reading::Disconnected);
    assert_eq!(format_row(gone), "1970-01-01T00:00:00Z,,disconnected");
    for written in [online, asleep, gone] {
        assert_eq!(parse_row(&format_row(written)), Some(written));
    }
    // The way the Windows app writes the time.
    let windows = "2026-12-23T22:06:06.0000000+00:00,57,online\r";
    assert_eq!(parse_row(windows), Some(online));
}

#[test]
fn dates_are_right_around_leap_days() {
    let day = 24 * 60 * 60;
    // 2024-02-29 and 2024-03-01, 2100-02-28 and 2100-03-01 (no leap day).
    for (time, text) in [
        (1_709_164_800, "2024-02-29T00:00:00Z"),
        (1_709_164_800 + day, "2024-03-01T00:00:00Z"),
        (4_107_456_000, "2100-02-28T00:00:00Z"),
        (4_107_456_000 + day, "2100-03-01T00:00:00Z"),
    ] {
        let row = format_row(sample(time, Reading::Unavailable));
        assert_eq!(row, format!("{text},,unavailable"));
        assert_eq!(parse_row(&row).map(|sample| sample.time), Some(time));
    }
}

#[test]
fn damaged_rows_are_skipped() {
    for wrong in [
        HEADER,
        "",
        "2026-12-23T22:06:06Z,57",
        "2026-12-23T22:06:06Z,57,online,extra",
        "2026-12-23T22:06:06Z,,online",
        "2026-12-23T22:06:06Z,57,unavailable",
        "2026-12-23T22:06:06Z,101,online",
        "2026-12-23T22:06:06Z,-5,online",
        "2026-12-23T22:06:06Z,57,asleep",
        "2026-12-23T22:06:06+02:00,57,online",
        "2026-12-23 22:06:06Z,57,online",
        "2026-02-30T22:06:06Z,57,online",
        "2026-12-23T24:06:06Z,57,online",
        "2026-12-23T22:06:0",
    ] {
        assert_eq!(parse_row(wrong), None, "{wrong}");
    }
}

#[test]
fn an_unchanged_reading_is_written_again_only_after_five_minutes() {
    let first = sample(1000, Reading::Online(57));
    assert!(should_record(None, first));
    assert!(!should_record(
        Some(first),
        sample(1299, Reading::Online(57))
    ));
    assert!(should_record(
        Some(first),
        sample(1300, Reading::Online(57))
    ));
    assert!(should_record(
        Some(first),
        sample(1001, Reading::Online(56))
    ));
    assert!(should_record(
        Some(first),
        sample(1001, Reading::Unavailable)
    ));
    // The clock of the computer went backwards.
    assert!(should_record(Some(first), sample(999, Reading::Online(57))));
}

#[test]
fn only_thirty_days_and_twenty_thousand_rows_are_kept() {
    let now = MOMENT;
    let reading = Reading::Online(50);
    let samples = vec![
        sample(now, reading),
        sample(now + 1, reading),
        sample(now - KEEP_SECONDS - 1, reading),
        sample(now - KEEP_SECONDS, reading),
    ];
    let kept: Vec<u64> = retain(samples, now).iter().map(|kept| kept.time).collect();
    assert_eq!(kept, [now - KEEP_SECONDS, now]);

    let many = (0..KEEP_ROWS as u64 + 5).map(|step| sample(now - step, reading));
    let kept = retain(many.collect(), now);
    assert_eq!(kept.len(), KEEP_ROWS);
    assert_eq!(kept.last().map(|kept| kept.time), Some(now));
    assert_eq!(kept[0].time, now - KEEP_ROWS as u64 + 1);
}

#[test]
fn only_a_fresh_value_is_stored_as_a_number() {
    let fresh = BatteryState::Fresh { percent: 57 };
    assert_eq!(Reading::of(fresh), Reading::Online(57));
    let cached = BatteryState::Cached { percent: 57 };
    assert_eq!(Reading::of(cached), Reading::Unavailable);
    assert_eq!(Reading::of(BatteryState::Unknown), Reading::Unavailable);
    assert_eq!(
        Reading::of(BatteryState::Disconnected),
        Reading::Disconnected
    );
}
