//! Tests for the battery chart. Times are plain numbers here.

use ajazz_core::history::{Reading, Sample};
use ajazz_tray::chart::{page, Series};
use ajazz_tray::texts::Language;

const DAY: u64 = 24 * 60 * 60;
const NOW: u64 = 100 * DAY;

/// A measured charge `ago` seconds before now.
fn online(ago: u64, percent: u8) -> Sample {
    let reading = Reading::Online(percent);
    Sample {
        time: NOW - ago,
        reading,
    }
}

/// The page of one device with these samples.
fn page_of(samples: Vec<Sample>) -> String {
    let name = "Mouse <1> & dock".to_owned();
    let devices = vec![Series { name, samples }];
    page(devices, NOW, Language::English, &|time| format!("t{time}"))
}

/// How many separate lines of data the page has.
fn lines(page: &str) -> usize {
    page.matches("<path d=").count()
}

#[test]
fn every_period_shows_the_measurements_that_belong_to_it() {
    let made = page_of(vec![
        online(20 * DAY, 90),
        online(3 * DAY, 60),
        online(600, 40),
    ]);
    for range in [
        "Lowest: 40%. Highest: 40%.",
        "Lowest: 40%. Highest: 60%.",
        "Lowest: 40%. Highest: 90%.",
    ] {
        assert_eq!(made.matches(range).count(), 1, "{range}");
    }
    // One, two and three measurements far apart: each stands alone.
    assert_eq!(
        (lines(&made), made.matches("class=\"alone\"").count()),
        (6, 6)
    );
    assert!(made.contains(&format!("<title>t{}: 40%</title>", NOW - 600)));
}

#[test]
fn the_line_has_a_gap_where_nothing_was_measured() {
    let asleep = Sample {
        time: NOW - 900,
        reading: Reading::Unavailable,
    };
    let together = page_of(vec![online(1200, 50), online(900, 50), online(600, 49)]);
    let apart = page_of(vec![online(1200, 50), asleep, online(600, 49)]);
    let program_was_off = page_of(vec![online(3 * 3600, 50), online(600, 49)]);
    // Each line is in all three charts.
    let counts = [&together, &apart, &program_was_off].map(|page| lines(page));
    assert_eq!(counts, [3, 6, 6]);
}

#[test]
fn a_month_of_an_unchanged_charge_gives_a_small_page() {
    let samples = (0..30 * DAY / 300)
        .map(|step| online(step * 300, 80))
        .collect();
    let made = page_of(samples);
    assert_eq!(lines(&made), 3);
    assert!(made.len() < 200_000, "{} bytes", made.len());
}

#[test]
fn a_change_after_a_long_steady_time_keeps_its_moment() {
    let mut samples: Vec<Sample> = (1..=100).rev().map(|step| online(step * 300, 80)).collect();
    samples.push(online(0, 20));
    // The last moment with 80 percent is drawn, so the drop is steep.
    assert!(
        page_of(samples)
            .matches(&format!("<title>t{}: 80%", NOW - 300))
            .count()
            == 3
    );
}

#[test]
fn names_cannot_add_parts_to_the_page() {
    let made = page_of(Vec::new());
    assert!(made.contains("<h2>Mouse &lt;1&gt; &amp; dock</h2>"));
    assert_eq!(made.matches("Nothing was measured").count(), 3);
    assert!(!made.contains("<script") && !made.contains("http"));
}

#[test]
fn a_page_without_devices_says_so() {
    let made = page(Vec::new(), NOW, Language::Russian, &|_| String::new());
    assert_eq!(made.matches("За это время измерений нет.").count(), 1);
}
