//! Rules and file format of the local battery history.
//!
//! The format is the one the Windows app of this project writes, so the
//! files can be read by the same tools: a header line
//! `utc_timestamp,percent,state` and one line per observation, such as
//! `2026-12-23T22:06:06Z,57,online`. Nothing here touches a file; the
//! tray does the reading and writing.

use crate::monitor::BatteryState;

/// First line of a history file.
pub const HEADER: &str = "utc_timestamp,percent,state";
/// Observations older than this many seconds (30 days) are dropped.
pub const KEEP_SECONDS: u64 = 30 * 24 * 60 * 60;
/// At most this many observations are kept.
pub const KEEP_ROWS: usize = 20_000;
/// An unchanged observation is written again after this many seconds.
pub const REPEAT_SECONDS: u64 = 5 * 60;

const SECONDS_PER_DAY: u64 = 24 * 60 * 60;

/// What was seen at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// A battery level just measured, 1..=100 (the file may hold 0 too).
    Online(u8),
    /// The receiver is there, but there is no fresh value.
    Unavailable,
    /// The receiver is unplugged.
    Disconnected,
}

impl Reading {
    /// The history entry for a battery state. Only a freshly measured
    /// value is stored as a number; an older value is not repeated.
    pub fn of(state: BatteryState) -> Self {
        match state {
            BatteryState::Fresh { percent } => Self::Online(percent),
            BatteryState::Disconnected => Self::Disconnected,
            BatteryState::Unknown | BatteryState::Cached { .. } => Self::Unavailable,
        }
    }
}

/// One observation: a reading and its time in seconds since
/// 1970-01-01 00:00:00 UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    /// Seconds since 1970-01-01 00:00:00 UTC.
    pub time: u64,
    /// What was seen.
    pub reading: Reading,
}

/// True when `sample` should be written after `previous`: it is the
/// first one, something changed, five minutes passed, or the clock of
/// the computer went backwards.
pub fn should_record(previous: Option<Sample>, sample: Sample) -> bool {
    previous.is_none_or(|previous| {
        previous.reading != sample.reading
            || sample.time < previous.time
            || sample.time - previous.time >= REPEAT_SECONDS
    })
}

/// The observations worth keeping at time `now`: not older than 30
/// days, not from the future, oldest first, at most 20 000.
pub fn retain(mut samples: Vec<Sample>, now: u64) -> Vec<Sample> {
    let oldest = now.saturating_sub(KEEP_SECONDS);
    samples.retain(|sample| (oldest..=now).contains(&sample.time));
    samples.sort_by_key(|sample| sample.time);
    let extra = samples.len().saturating_sub(KEEP_ROWS);
    samples.split_off(extra)
}

/// The date (year, month, day) that lies `days` days after 1970-01-01.
fn date_of(days: u64) -> (u64, u64, u64) {
    // The usual calendar arithmetic on 400-year blocks that start on
    // 1 March, so the leap day is the last day of a year.
    let shifted = days + 719_468;
    let (block, day_of_block) = (shifted / 146_097, shifted % 146_097);
    let year_of_block = (day_of_block - day_of_block / 1_460 + day_of_block / 36_524
        - day_of_block / 146_096)
        / 365;
    let day_of_year =
        day_of_block - (365 * year_of_block + year_of_block / 4 - year_of_block / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = (month_from_march + 2) % 12 + 1;
    let year = year_of_block + block * 400 + u64::from(month <= 2);
    (year, month, day)
}

/// Days from 1970-01-01 to the given date; `None` for a date before
/// 1970 or one that does not exist.
fn days_to(year: u64, month: u64, day: u64) -> Option<u64> {
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let shifted_year = year - u64::from(month <= 2);
    let (block, year_of_block) = (shifted_year / 400, shifted_year % 400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_block = year_of_block * 365 + year_of_block / 4 - year_of_block / 100 + day_of_year;
    let days = (block * 146_097 + day_of_block).checked_sub(719_468)?;
    // A day such as 31 February comes back as another date.
    (date_of(days) == (year, month, day)).then_some(days)
}

/// The time as text, such as `2026-12-23T22:06:06Z`.
fn format_time(time: u64) -> String {
    let (year, month, day) = date_of(time / SECONDS_PER_DAY);
    let second_of_day = time % SECONDS_PER_DAY;
    let (hour, minute, second) = (
        second_of_day / 3600,
        second_of_day / 60 % 60,
        second_of_day % 60,
    );
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// The number written in `text[range]`, if those are all digits.
fn digits(text: &str, range: std::ops::Range<usize>) -> Option<u64> {
    let part = text.get(range)?;
    let all_digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    all_digits.then(|| part.parse().ok())?
}

/// Read a UTC time such as `2026-12-23T22:06:06Z`. A fraction of a
/// second is dropped; `+00:00` is taken like `Z`, as the Windows app
/// writes `2026-12-23T22:06:06.0000000+00:00`. Other time zones are
/// refused.
fn parse_time(text: &str) -> Option<u64> {
    let separators = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')];
    let bytes = text.as_bytes();
    if !separators
        .iter()
        .all(|(index, wanted)| bytes.get(*index) == Some(wanted))
    {
        return None;
    }
    let rest = text.get(19..)?;
    let after_fraction = match rest.strip_prefix('.') {
        Some(fraction) => fraction.trim_start_matches(|digit: char| digit.is_ascii_digit()),
        None => rest,
    };
    if !matches!(after_fraction, "Z" | "+00:00") {
        return None;
    }
    let days = days_to(
        digits(text, 0..4)?,
        digits(text, 5..7)?,
        digits(text, 8..10)?,
    )?;
    let (hour, minute, second) = (
        digits(text, 11..13)?,
        digits(text, 14..16)?,
        digits(text, 17..19)?,
    );
    let valid = hour < 24 && minute < 60 && second < 60;
    valid.then_some(days * SECONDS_PER_DAY + hour * 3600 + minute * 60 + second)
}

/// One line of the history file for `sample`, without the line break.
pub fn format_row(sample: Sample) -> String {
    let time = format_time(sample.time);
    match sample.reading {
        Reading::Online(percent) => format!("{time},{percent},online"),
        Reading::Unavailable => format!("{time},,unavailable"),
        Reading::Disconnected => format!("{time},,disconnected"),
    }
}

/// Read one line of a history file. The header and every line that is
/// cut off, damaged or does not make sense give `None` and are skipped.
pub fn parse_row(row: &str) -> Option<Sample> {
    let mut parts = row.trim_end_matches('\r').split(',');
    let (time, percent, state) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let reading = match (percent, state) {
        ("", "unavailable") => Reading::Unavailable,
        ("", "disconnected") => Reading::Disconnected,
        (percent, "online") => {
            let value = digits(percent, 0..percent.len()).filter(|value| *value <= 100)?;
            Reading::Online(u8::try_from(value).ok()?)
        }
        _ => return None,
    };
    let time = parse_time(time)?;
    Some(Sample { time, reading })
}
