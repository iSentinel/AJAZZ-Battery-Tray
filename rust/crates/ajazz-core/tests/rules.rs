//! Tests for alerts, the monitor and the poll schedule. The alert cases
//! mirror the C# checks in tests/AjazzBatteryTray.Tests/Program.cs.

use ajazz_core::alerts::{DisconnectAlert, LowBatteryAlert, Thresholds};
use ajazz_core::monitor::{BatteryState, Event, Monitor, PollResult};
use ajazz_core::schedule::{normalize_interval, ClockSchedule, PollSchedule};
use ajazz_core::screen::{screen_action, ScreenAction, ScreenMode};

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

#[test]
fn impossible_fresh_values_are_never_shown_and_never_alert() {
    for impossible in [0, 101, 255] {
        // With nothing known before, the state stays unknown.
        let mut monitor = Monitor::default();
        let events = monitor.apply(PollResult::Fresh(impossible), Thresholds::default());
        assert!(events.is_empty(), "{impossible}: {events:?}");
        assert_eq!(monitor.state(), BatteryState::Unknown);

        // A good value seen before is kept, as "last known".
        let mut monitor = Monitor::default();
        monitor.apply(PollResult::Fresh(80), Thresholds::default());
        let events = monitor.apply(PollResult::Fresh(impossible), Thresholds::default());
        let cached = BatteryState::Cached { percent: 80 };
        assert_eq!(events, vec![Event::StateChanged(cached)], "{impossible}");
    }
}

#[test]
fn impossible_remembered_values_are_dropped() {
    for impossible in [0, 101, 255] {
        let asleep = PollResult::Asleep {
            last_known: Some(impossible),
        };
        let mut monitor = Monitor::default();
        assert!(monitor.apply(asleep, Thresholds::default()).is_empty());
        assert_eq!(monitor.state(), BatteryState::Unknown);

        // The earlier good value wins over the impossible one.
        let mut monitor = Monitor::default();
        monitor.apply(PollResult::Fresh(42), Thresholds::default());
        monitor.apply(asleep, Thresholds::default());
        assert_eq!(monitor.state(), BatteryState::Cached { percent: 42 });
    }
}

#[test]
fn the_edges_of_the_valid_range_are_accepted() {
    for (percent, alerts) in [(1, true), (100, false)] {
        let mut monitor = Monitor::default();
        let events = monitor.apply(PollResult::Fresh(percent), Thresholds::default());
        assert_eq!(
            events[0],
            Event::StateChanged(BatteryState::Fresh { percent })
        );
        assert_eq!(events.len() > 1, alerts, "{percent}");
    }
}

#[test]
fn unknown_presence_between_two_missing_polls_does_not_restart_the_count() {
    let thresholds = Thresholds::default();
    let mut monitor = Monitor::default();
    monitor.apply(PollResult::Fresh(70), thresholds);
    assert!(monitor
        .apply(PollResult::ReceiverMissing, thresholds)
        .is_empty());
    assert!(monitor
        .apply(PollResult::PresenceUnknown, thresholds)
        .is_empty());
    assert_eq!(monitor.state(), BatteryState::Fresh { percent: 70 });
    let events = monitor.apply(PollResult::ReceiverMissing, thresholds);
    assert!(events.contains(&Event::ReceiverDisconnected));
    assert_eq!(monitor.state(), BatteryState::Disconnected);
}

#[test]
fn a_present_receiver_between_two_missing_polls_restarts_the_count() {
    let thresholds = Thresholds::default();
    let mut monitor = Monitor::default();
    monitor.apply(PollResult::Fresh(70), thresholds);
    monitor.apply(PollResult::ReceiverMissing, thresholds);
    monitor.apply(PollResult::NoValue, thresholds);
    let events = monitor.apply(PollResult::ReceiverMissing, thresholds);
    assert!(!events.contains(&Event::ReceiverDisconnected));
    assert_ne!(monitor.state(), BatteryState::Disconnected);
}

#[test]
fn a_level_turned_on_below_its_limit_alerts_once_at_the_next_value() {
    let mut alert = LowBatteryAlert::default();
    let none = ALL.with(50, false).with(25, false).with(10, false);
    // 20 % with everything off: silent, and nothing is used up.
    assert_eq!(alert.evaluate(20, none), None);
    assert_eq!(alert.evaluate(20, ONLY_25), Some(25));
    assert_eq!(alert.evaluate(19, ONLY_25), None);
    // Turning the level off and on again does not repeat the alert.
    assert_eq!(alert.evaluate(19, none), None);
    assert_eq!(alert.evaluate(19, ONLY_25), None);
}

#[test]
fn a_level_passed_with_a_more_urgent_alert_waits_for_a_recharge() {
    let mut alert = LowBatteryAlert::default();
    let only_10 = ALL.with(50, false).with(25, false);
    assert_eq!(alert.evaluate(9, only_10), Some(10));
    // 25 and 50 were passed in the same drop: turning them on is silent.
    assert_eq!(alert.evaluate(9, ALL), None);
    // After a recharge above 30 the 25 % level works again.
    assert_eq!(alert.evaluate(31, ALL), None);
    assert_eq!(alert.evaluate(24, ALL), Some(25));
}

/// One minute in the time unit of the schedule (milliseconds).
const MINUTE: u64 = 60_000;

#[test]
fn dock_clock_is_set_on_plug_in_and_then_every_five_minutes() {
    let mut schedule = ClockSchedule::default();
    // No dock, or turned off: never.
    assert!(schedule.due(0, true, &[]).is_empty());
    assert!(ClockSchedule::default().due(0, false, &['A']).is_empty());

    assert_eq!(schedule.due(0, true, &['A']), ['A']);
    schedule.record_attempt('A', 0);
    assert!(schedule.due(4 * MINUTE, true, &['A']).is_empty());
    assert_eq!(schedule.due(5 * MINUTE, true, &['A']), ['A']);
    schedule.record_attempt('A', 5 * MINUTE);
    assert!(schedule.due(6 * MINUTE, true, &['A']).is_empty());

    // Unplugged and plugged in again: at once.
    assert!(schedule.due(7 * MINUTE, true, &[]).is_empty());
    assert_eq!(schedule.due(7 * MINUTE, true, &['A']), ['A']);
    schedule.record_attempt('A', 7 * MINUTE);
    // Time went backwards: due.
    assert_eq!(schedule.due(MINUTE, true, &['A']), ['A']);
}

#[test]
fn every_dock_is_followed_on_its_own() {
    let mut schedule = ClockSchedule::default();
    assert_eq!(schedule.due(0, true, &['A']), ['A']);
    schedule.record_attempt('A', 0);
    // A second dock is added while the first stays: only B is due.
    assert_eq!(schedule.due(MINUTE, true, &['A', 'B']), ['B']);
    schedule.record_attempt('B', MINUTE);
    assert!(schedule.due(2 * MINUTE, true, &['A', 'B']).is_empty());
    // A is replaced by C while B stays: only C is due.
    assert_eq!(schedule.due(3 * MINUTE, true, &['C', 'B']), ['C']);
    schedule.record_attempt('C', 3 * MINUTE);
    // Each dock keeps its own five minutes.
    assert_eq!(schedule.due(6 * MINUTE, true, &['C', 'B']), ['B']);
}

#[test]
fn turning_the_automatic_update_on_sets_every_clock_at_once() {
    let mut schedule = ClockSchedule::default();
    // A manual update a moment ago, with the automatic one still off.
    assert!(schedule.due(0, false, &['A', 'B']).is_empty());
    schedule.record_attempt('A', 0);
    schedule.record_attempt('B', 0);
    assert_eq!(schedule.due(1000, true, &['A', 'B']), ['A', 'B']);
    schedule.record_attempt('A', 1000);
    schedule.record_attempt('B', 1000);
    assert!(schedule.due(2000, true, &['A', 'B']).is_empty());
    // Off and on again: at once again.
    assert!(schedule.due(3000, false, &['A', 'B']).is_empty());
    assert_eq!(schedule.due(4000, true, &['A', 'B']), ['A', 'B']);
}

#[test]
fn low_mode_shows_the_charge_only_at_25_and_below() {
    use ScreenAction::{Nothing, Show, ShowClock};
    let low = ScreenMode::Low;
    assert_eq!(screen_action(low, Some(26), None), Nothing);
    assert_eq!(screen_action(low, Some(25), None), Show(25));
    // The same number is not sent again; a new one is.
    assert_eq!(screen_action(low, Some(25), Some(25)), Nothing);
    assert_eq!(screen_action(low, Some(24), Some(25)), Show(24));
    // Charged again: back to the dock's clock, once.
    assert_eq!(screen_action(low, Some(26), Some(24)), ShowClock);
    assert_eq!(screen_action(low, Some(26), None), Nothing);
}

#[test]
fn always_mode_shows_every_new_value_and_off_brings_the_clock_back() {
    use ScreenAction::{Nothing, Show, ShowClock};
    assert_eq!(screen_action(ScreenMode::Always, Some(80), None), Show(80));
    assert_eq!(
        screen_action(ScreenMode::Always, Some(80), Some(80)),
        Nothing
    );
    assert_eq!(
        screen_action(ScreenMode::Always, Some(79), Some(80)),
        Show(79)
    );
    assert_eq!(
        screen_action(ScreenMode::Off, Some(79), Some(80)),
        ShowClock
    );
    assert_eq!(screen_action(ScreenMode::Off, None, Some(80)), ShowClock);
    assert_eq!(screen_action(ScreenMode::Off, Some(5), None), Nothing);
    assert_eq!(ScreenMode::default(), ScreenMode::Off);
}

#[test]
fn without_a_fresh_value_the_screen_is_left_alone() {
    for mode in [ScreenMode::Low, ScreenMode::Always] {
        assert_eq!(screen_action(mode, None, None), ScreenAction::Nothing);
        assert_eq!(screen_action(mode, None, Some(20)), ScreenAction::Nothing);
    }
}
