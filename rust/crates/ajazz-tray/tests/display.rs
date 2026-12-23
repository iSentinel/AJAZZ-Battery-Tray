//! Tests for the tray display rules: texts, badge choice and the icon.

use ajazz_core::monitor::BatteryState;
use ajazz_tray::icon::{badge_style, render, SIZE};
use ajazz_tray::view::{build_view, Badge};

/// A named device state.
fn device(name: &str, state: BatteryState) -> (String, BatteryState) {
    (name.to_owned(), state)
}

/// How many white pixels the icon has (the pixels of the number).
fn white_pixels(icon: &[u8]) -> usize {
    let pixels = icon.chunks_exact(4);
    pixels.filter(|pixel| pixel[..3] == [0xFF; 3]).count()
}

#[test]
fn fresh_value_is_shown_as_is() {
    let states = [device("dock #1", BatteryState::Fresh { percent: 73 })];
    let view = build_view(&states, None);
    assert_eq!(view.badge, Badge::Fresh(73));
    assert_eq!(view.lines, vec!["dock #1: 73%"]);
    assert_eq!(
        view.tooltip,
        "AJAZZ battery (Rust experiment)\ndock #1: 73%"
    );
}

#[test]
fn cached_value_is_never_shown_as_current() {
    let states = [device("dock #1", BatteryState::Cached { percent: 40 })];
    let view = build_view(&states, None);
    assert_eq!(view.badge, Badge::Cached(40));
    assert!(view.lines[0].contains("last known 40%"));
}

#[test]
fn the_lowest_fresh_value_wins_over_cached_ones() {
    let states = [
        device("a", BatteryState::Cached { percent: 5 }),
        device("b", BatteryState::Fresh { percent: 80 }),
        device("c", BatteryState::Fresh { percent: 35 }),
        device("d", BatteryState::Disconnected),
    ];
    let view = build_view(&states, None);
    assert_eq!(view.badge, Badge::Fresh(35));
    assert_eq!(view.lines.len(), 4);
    assert_eq!(view.lines[3], "d: receiver unplugged");
}

#[test]
fn nothing_found_and_problems_are_explained() {
    let view = build_view(&[], None);
    assert_eq!(view.badge, Badge::Unknown);
    assert_eq!(view.lines, vec!["No supported dock or cabled mouse found"]);

    let states = [device("dock #1", BatteryState::Fresh { percent: 73 })];
    let view = build_view(&states, Some("HID error: busy"));
    assert_eq!(view.badge, Badge::Fresh(73));
    assert_eq!(view.lines[1], "Problem: HID error: busy");
}

#[test]
fn tooltip_is_cut_to_the_windows_limit() {
    let long_name = "x".repeat(300);
    let states = [device(&long_name, BatteryState::Unknown)];
    assert_eq!(build_view(&states, None).tooltip.chars().count(), 127);
}

#[test]
fn colors_follow_the_alert_levels() {
    let color = |badge| badge_style(badge).1;
    assert_eq!(color(Badge::Fresh(10)), color(Badge::Fresh(1)));
    assert_ne!(color(Badge::Fresh(10)), color(Badge::Fresh(11)));
    assert_ne!(color(Badge::Fresh(25)), color(Badge::Fresh(26)));
    assert_eq!(color(Badge::Fresh(26)), color(Badge::Fresh(100)));
    // An old value must not look like a fresh one of the same level.
    assert_ne!(color(Badge::Cached(80)), color(Badge::Fresh(80)));
    assert_eq!(badge_style(Badge::Unknown).0, "--");
}

#[test]
fn every_badge_draws_a_full_opaque_icon_with_a_number() {
    let mut badges = vec![Badge::Unknown, Badge::Cached(7)];
    badges.extend((1..=100).map(Badge::Fresh));
    for badge in badges {
        let icon = render(badge);
        assert_eq!(icon.len(), SIZE * SIZE * 4);
        assert!(icon.chunks_exact(4).all(|pixel| pixel[3] == 0xFF));
        let white = white_pixels(&icon);
        assert!(white > 20 && white < SIZE * SIZE / 2, "{badge:?}: {white}");
    }
}

#[test]
fn different_numbers_give_different_pictures() {
    assert_ne!(render(Badge::Fresh(68)), render(Badge::Fresh(88)));
    assert_ne!(render(Badge::Fresh(100)), render(Badge::Fresh(10)));
}
