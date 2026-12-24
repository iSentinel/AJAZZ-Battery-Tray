//! The battery chart: one web page with the history of every device,
//! made as text so it can be tested without a window.
//!
//! The page is a single file without scripts. It loads nothing from
//! the internet and is drawn by the usual browser of the computer.

use crate::texts::{text, with_number, Language, Text};
use ajazz_core::history::{retain, Reading, Sample};
use std::fmt::Write;

/// One device with its history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    /// The name shown above its charts.
    pub name: String,
    /// What was seen, in any order.
    pub samples: Vec<Sample>,
}

/// A measured charge: time in seconds since 1970 (UTC) and percent.
type Point = (u64, u8);

/// Turns a time in seconds since 1970 (UTC) into text for the user.
type TimeText<'a> = &'a dyn Fn(u64) -> String;

const HOUR: u64 = 60 * 60;
const DAY: u64 = 24 * HOUR;

/// The periods with a chart of their own, and whether the chart is
/// unfolded when the page opens.
const PERIODS: [(u64, Text, bool); 3] = [
    (DAY, Text::ChartDay, false),
    (7 * DAY, Text::ChartWeek, true),
    (30 * DAY, Text::ChartMonth, false),
];

/// Measurements further apart than this are not joined by a line. A
/// little more than the longest reading interval (one hour).
const LONGEST_STEP: u64 = HOUR + 5 * 60;

/// An unchanged charge is drawn at most this many times per chart, so
/// the page of a whole month stays small.
const STEPS: u64 = 300;

/// Size of the picture and the place of the drawing inside it.
const WIDTH: u64 = 900;
const HEIGHT: u64 = 250;
const LEFT: u64 = 50;
const RIGHT: u64 = 850;
const TOP: u64 = 15;
const BOTTOM: u64 = 215;

/// Colors for light and dark screens, and the look of all parts.
const STYLE: &str = "
:root{color-scheme:light dark;--page:#fff;--ink:#191919;--soft:#666;--grid:#e7e7e7;--line:#257de0}
@media(prefers-color-scheme:dark){:root{--page:#191919;--ink:#efefef;--soft:#9c9c9c;--grid:#303030;--line:#338ced}}
body{background:var(--page);color:var(--ink);font:15px system-ui,sans-serif;max-width:960px;margin:24px auto;padding:0 16px}
p,figcaption{color:var(--soft)}summary{cursor:pointer;margin:12px 0}svg{width:100%;height:auto}
text{fill:var(--soft);font-size:12px}.grid{stroke:var(--grid);stroke-width:1}
path{fill:none;stroke:var(--line);stroke-width:2;stroke-linecap:round;stroke-linejoin:round}
circle{fill:transparent}circle:hover,.alone{fill:var(--line)}
";

/// `text` with the signs that have a meaning in a web page replaced.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The runs of measurements that belong together. A run ends when the
/// device gave no value or when nothing was measured for a long time.
fn runs(samples: &[Sample]) -> Vec<Vec<Point>> {
    let mut runs: Vec<Vec<Point>> = vec![Vec::new()];
    let mut before = 0;
    for sample in samples {
        if sample.time - before > LONGEST_STEP {
            runs.push(Vec::new());
        }
        before = sample.time;
        match (sample.reading, runs.last_mut()) {
            (Reading::Online(percent), Some(run)) => run.push((sample.time, percent)),
            _ => runs.push(Vec::new()),
        }
    }
    runs.retain(|run| !run.is_empty());
    runs
}

/// The points of `run` worth drawing: the ends, every point next to a
/// change, and an unchanged charge only once every `step` seconds.
fn thinned(run: &[Point], step: u64) -> Vec<Point> {
    let mut kept: Vec<Point> = Vec::new();
    for (index, point) in run.iter().enumerate() {
        let changes = |other: Option<&Point>| other.is_none_or(|other| other.1 != point.1);
        let next_to_change = changes(run.get(index + 1)) || kept.is_empty() || {
            let previous = index.checked_sub(1).and_then(|index| run.get(index));
            changes(previous)
        };
        let waited = kept.last().is_none_or(|last| point.0 - last.0 >= step);
        if next_to_change || waited {
            kept.push(*point);
        }
    }
    kept
}

/// The line of one run and a circle on each point. The circle shows
/// when the pointer is on it, together with the time and the charge.
fn draw_run(svg: &mut String, run: &[Point], place: &dyn Fn(Point) -> (f64, f64), time: TimeText) {
    let spots: Vec<(f64, f64)> = run.iter().map(|point| place(*point)).collect();
    let corners: Vec<String> = spots
        .iter()
        .map(|(x, y)| format!("{x:.1} {y:.1}"))
        .collect();
    let _ = writeln!(svg, r#"<path d="M{}"/>"#, corners.join("L"));
    let class = if run.len() == 1 {
        r#" class="alone""#
    } else {
        ""
    };
    for ((x, y), (moment, percent)) in spots.iter().zip(run) {
        let label = escaped(&time(*moment));
        let _ = writeln!(
            svg,
            r#"<circle{class} cx="{x:.1}" cy="{y:.1}" r="4"><title>{label}: {percent}%</title></circle>"#
        );
    }
}

/// The lines for 0 to 100 percent and the times below the chart.
fn draw_frame(svg: &mut String, (start, length): (u64, u64), time: TimeText) {
    for percent in [0, 25, 50, 75, 100] {
        let y = BOTTOM - (BOTTOM - TOP) * percent / 100;
        let (label_x, label_y) = (LEFT - 8, y + 4);
        let _ = writeln!(
            svg,
            r#"<path class="grid" d="M{LEFT} {y}H{RIGHT}"/><text x="{label_x}" y="{label_y}" text-anchor="end">{percent}%</text>"#
        );
    }
    for quarter in 0..=4 {
        let x = LEFT + (RIGHT - LEFT) * quarter / 4;
        let y = BOTTOM + 22;
        let label = escaped(&time(start + length * quarter / 4));
        let _ = writeln!(
            svg,
            r#"<text x="{x}" y="{y}" text-anchor="middle">{label}</text>"#
        );
    }
}

/// The chart of the last `length` seconds before `now`, or a sentence
/// when nothing was measured in that time.
fn chart(
    samples: &[Sample],
    (now, length): (u64, u64),
    language: Language,
    time: TimeText,
) -> String {
    let start = now.saturating_sub(length);
    let recent = samples.partition_point(|sample| sample.time < start);
    let runs = runs(&samples[recent..]);
    let charges = || runs.iter().flatten().map(|point| point.1);
    let (Some(lowest), Some(highest)) = (charges().min(), charges().max()) else {
        return format!("<p>{}</p>\n", text(language, Text::ChartEmpty));
    };
    let place = |(moment, percent): Point| {
        let across = (moment - start) as f64 / length as f64;
        let up = f64::from(percent.min(100)) / 100.0;
        let x = LEFT as f64 + across * (RIGHT - LEFT) as f64;
        (x, BOTTOM as f64 - up * (BOTTOM - TOP) as f64)
    };
    let mut svg = format!("<figure><svg viewBox=\"0 0 {WIDTH} {HEIGHT}\" role=\"img\">\n");
    draw_frame(&mut svg, (start, length), time);
    for run in &runs {
        draw_run(&mut svg, &thinned(run, length / STEPS), &place, time);
    }
    let lowest = with_number(language, Text::ChartLowest, lowest.into());
    let highest = with_number(language, Text::ChartHighest, highest.into());
    let _ = writeln!(
        svg,
        "</svg><figcaption>{lowest}. {highest}.</figcaption></figure>"
    );
    svg
}

/// The whole page for `devices` at the time `now` (seconds since 1970,
/// UTC). `time` writes a moment the way the user reads it.
pub fn page(devices: Vec<Series>, now: u64, language: Language, time: TimeText) -> String {
    let title = text(language, Text::ChartTitle);
    let mut page = format!(
        "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{title}</title>\n<style>{STYLE}</style></head><body>\n<h1>{title}</h1>\n<p>{}. {}</p>\n",
        language.code(),
        escaped(&time(now)),
        text(language, Text::ChartHint),
    );
    if devices.is_empty() {
        let _ = writeln!(page, "<p>{}</p>", text(language, Text::ChartEmpty));
    }
    for device in devices {
        let samples = retain(device.samples, now);
        let _ = writeln!(page, "<h2>{}</h2>", escaped(&device.name));
        for (length, label, is_open) in PERIODS {
            let open = if is_open { " open" } else { "" };
            let label = text(language, label);
            let drawing = chart(&samples, (now, length), language, time);
            let _ = writeln!(
                page,
                "<details{open}><summary>{label}</summary>\n{drawing}</details>"
            );
        }
    }
    page.push_str("</body></html>\n");
    page
}
