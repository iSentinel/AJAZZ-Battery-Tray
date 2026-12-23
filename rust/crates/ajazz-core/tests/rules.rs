//! Tests for alerts, the monitor and the poll schedule. The alert cases
//! mirror the C# checks in tests/AjazzBatteryTray.Tests/Program.cs.

use ajazz_core::alerts::{DisconnectAlert, LowBatteryAlert, Thresholds};
use ajazz_core::monitor::{BatteryState, Event, Monitor, PollResult};
use ajazz_core::schedule::{normalize_interval, PollSchedule};

const ALL: Thresholds = Thresholds {
    below_50: true,
    below_25: true,
    below_10: true,
};
const ONLY_25: Thresholds = Thresholds {
    below_50: false,
    below_25: true,
    below_10: false,
};

#[test]
fn low_battery_alerts_once_per_level() {
    let mut alert = LowBatteryAlert::default();
    let steps = [
        (75, None),
        (50, None),
        (49, Some(50)),
        (48, None),
        (25, None),
        (24, Some(25)),
        (10, None),
        (9, Some(10)),
        (4, None),
        (55, None),
        (49, Some(50)),
        (101, None),
    ];
    for (percent, expected) in steps {
        assert_eq!(alert.evaluate(percent, ALL), expected, "at {percent}%");
    }
}

#[test]
fn only_selected_levels_alert_and_rearm() {
    let mut alert = LowBatteryAlert::default();
    assert_eq!(alert.evaluate(49, ONLY_25), None);
    assert_eq!(alert.evaluate(24, ONLY_25), Some(25));
    assert_eq!(alert.evaluate(9, ONLY_25), None);
    assert_eq!(alert.evaluate(30, ONLY_25), None);
    assert_eq!(alert.evaluate(24, ONLY_25), Some(25));
}

#[test]
fn large_drop_gives_only_the_most_urgent_alert() {
    let mut alert = LowBatteryAlert::default();
    assert_eq!(alert.evaluate(75, ALL), None);
    assert_eq!(alert.evaluate(9, ALL), Some(10));
    assert_eq!(alert.evaluate(9, ALL), None);
    let none = Thresholds {
        below_50: false,
        below_25: false,
        below_10: false,
    };
    assert_eq!(LowBatteryAlert::default().evaluate(9, none), None);
}

#[test]
fn disconnect_alert_needs_two_missing_polls_after_a_connection() {
    let mut alert = DisconnectAlert::default();
    let steps = [
        ((false, false), false), // never online yet
        ((true, true), false),
        ((false, false), false), // one missing poll is ignored
        ((false, false), true),
        ((false, false), false), // no duplicate
        ((true, true), false),
        ((false, true), false), // receiver present, mouse asleep
        ((false, false), false),
        ((false, false), true),
    ];
    for (index, ((connected, present), expected)) in steps.into_iter().enumerate() {
        assert_eq!(alert.evaluate(connected, present), expected, "step {index}");
    }
}

#[test]
fn sleeping_mouse_shows_a_cached_value_and_never_alerts() {
    let mut monitor = Monitor::default();
    monitor.apply(PollResult::Fresh(80), ALL);
    let events = monitor.apply(
        PollResult::Asleep {
            last_known: Some(9),
        },
        ALL,
    );
    assert_eq!(
        events,
        vec![Event::StateChanged(BatteryState::Cached { percent: 9 })]
    );
    let events = monitor.apply(PollResult::NoValue, ALL);
    assert!(events.is_empty());
    assert_eq!(monitor.state(), BatteryState::Cached { percent: 9 });
}

#[test]
fn no_value_before_any_reading_stays_unknown() {
    let mut monitor = Monitor::default();
    assert!(monitor.apply(PollResult::NoValue, ALL).is_empty());
    assert!(monitor
        .apply(PollResult::Asleep { last_known: None }, ALL)
        .is_empty());
    assert_eq!(monitor.state(), BatteryState::Unknown);
}

#[test]
fn unplugged_receiver_is_confirmed_after_two_polls_and_drops_the_value() {
    let mut monitor = Monitor::default();
    monitor.apply(PollResult::Fresh(60), ALL);
    assert!(monitor.apply(PollResult::ReceiverMissing, ALL).is_empty());
    assert_eq!(monitor.state(), BatteryState::Fresh { percent: 60 });
    let events = monitor.apply(PollResult::ReceiverMissing, ALL);
    assert_eq!(
        events,
        vec![
            Event::StateChanged(BatteryState::Disconnected),
            Event::ReceiverDisconnected
        ]
    );
    // After a confirmed removal an old value must not come back as cached.
    monitor.apply(PollResult::NoValue, ALL);
    assert_eq!(monitor.state(), BatteryState::Unknown);
}

#[test]
fn failed_device_listing_changes_nothing() {
    let mut monitor = Monitor::default();
    monitor.apply(PollResult::Fresh(60), ALL);
    for _ in 0..5 {
        assert!(monitor.apply(PollResult::PresenceUnknown, ALL).is_empty());
    }
    assert_eq!(monitor.state(), BatteryState::Fresh { percent: 60 });
}

#[test]
fn fresh_value_raises_state_change_then_alert() {
    let mut monitor = Monitor::default();
    let events = monitor.apply(PollResult::Fresh(24), ALL);
    assert_eq!(
        events,
        vec![
            Event::StateChanged(BatteryState::Fresh { percent: 24 }),
            Event::LowBattery { below: 25 }
        ]
    );
}

#[test]
fn schedule_has_no_catch_up_bursts() {
    let mut schedule = PollSchedule::default();
    assert!(schedule.is_due("dock", 0, 30, false));
    schedule.complete("dock", 1_000);
    assert!(!schedule.is_due("dock", 30_999, 30, false));
    assert!(schedule.is_due("dock", 31_000, 30, false));
    assert!(schedule.is_due("dock", 2_000, 30, true));
    // A very late poll restarts the interval instead of polling many times.
    schedule.complete("dock", 500_000);
    assert!(!schedule.is_due("dock", 500_001, 30, false));
    // Time going backwards makes the receiver due again.
    assert!(schedule.is_due("dock", 10, 30, false));
}

#[test]
fn schedule_forgets_absent_receivers_and_fixes_bad_intervals() {
    let mut schedule = PollSchedule::default();
    schedule.complete("a", 0);
    schedule.complete("b", 0);
    schedule.keep_only(&["b"]);
    assert!(schedule.is_due("a", 1, 30, false));
    assert!(!schedule.is_due("b", 1, 30, false));
    assert_eq!(normalize_interval(7), 30);
    assert_eq!(normalize_interval(120), 120);
    // An interval that is not allowed behaves like 30 seconds.
    assert!(!schedule.is_due("b", 29_999, 7, false));
    assert!(schedule.is_due("b", 30_000, 7, false));
}
