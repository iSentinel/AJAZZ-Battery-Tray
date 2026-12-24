//! Tests for noticing that the readings have stopped.

use ajazz_tray::silence::{Silence, PATIENCE};
use ajazz_tray::texts::{text, Language, Text};
use ajazz_tray::view::{silent_view, Badge, View};
use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_secs(30);

#[test]
fn a_long_silence_is_noticed_once() {
    let start = Instant::now();
    let late = start + INTERVAL + PATIENCE;
    let mut silence = Silence::new(start);
    assert_eq!(silence.deadline(INTERVAL), Some(late));
    assert!(!silence.is_too_long(late - Duration::from_millis(1), INTERVAL));
    assert!(silence.is_too_long(late, INTERVAL));
    // Noticed: nothing more to wait for.
    assert_eq!(silence.deadline(INTERVAL), None);
    assert!(!silence.is_too_long(late + PATIENCE, INTERVAL));
}

#[test]
fn every_sign_of_life_starts_the_wait_again() {
    let start = Instant::now();
    let mut silence = Silence::new(start);
    let later = start + INTERVAL + PATIENCE;
    assert!(silence.is_too_long(later, INTERVAL));
    silence.end(later);
    assert!(!silence.is_too_long(later + INTERVAL, INTERVAL));
    assert!(silence.is_too_long(later + INTERVAL + PATIENCE, INTERVAL));
}

#[test]
fn a_number_is_not_shown_as_current_during_the_silence() {
    for (before, after) in [
        (Badge::Fresh(57), Badge::Cached(57)),
        (Badge::Cached(40), Badge::Cached(40)),
        (Badge::Unknown, Badge::Unknown),
    ] {
        let last = View {
            badge: before,
            devices: Vec::new(),
            usual_names: Vec::new(),
            own_lines: Vec::new(),
            more_icons: Vec::new(),
            color: None,
            lines: vec!["dock #1: 57%".to_owned()],
            tooltip: "57%".to_owned(),
        };
        let view = silent_view(&last, Language::English);
        assert_eq!(view.badge, after);
        assert!(!view.tooltip.contains("57%") && !view.lines.concat().contains("57%"));
    }
}

#[test]
fn the_explanation_fits_the_tooltip_in_every_language() {
    let last = View {
        badge: Badge::Unknown,
        devices: Vec::new(),
        usual_names: Vec::new(),
        own_lines: Vec::new(),
        more_icons: Vec::new(),
        color: None,
        lines: Vec::new(),
        tooltip: String::new(),
    };
    for language in Language::ALL {
        let whole = text(language, Text::NoAnswer);
        assert!(silent_view(&last, language).tooltip.ends_with(whole));
    }
}
