//! The "set the clock" message for the screen of the AJAZZ 8K dock.
//!
//! The dock (USB `3151:5007`) shows a date and time on its screen. This
//! message sets that clock. It is the same message the Windows and Linux
//! apps of this project send (`00 28 ... D7 year month day hour minute
//! second`); it changes nothing else on the dock or the mouse.
//!
//! Unlike the battery request, this message changes what the dock shows,
//! so it is sent only when the user asks for it or turns it on.
//!
//! ```
//! use ajazz_protocol::dock_clock::{clock_request, is_approved_clock, ClockTime};
//!
//! let time = ClockTime { year: 2026, month: 12, day: 23, hour: 21, minute: 5, second: 9 };
//! let request = clock_request(time, 65).unwrap();
//! assert_eq!(&request[8..16], &[0xD7, 0x07, 0xEA, 12, 23, 21, 5, 9]);
//! assert!(is_approved_clock(&request));
//! ```

use crate::apex_request::{MAX_REQUEST_LEN, MIN_REQUEST_LEN};

/// Command byte of the clock message.
pub const CLOCK_COMMAND: u8 = 0x28;
/// Fixed marker byte the dock expects inside the clock message.
pub const CLOCK_MARKER: u8 = 0xD7;
/// Position of the marker; the date and time follow it.
const MARKER_INDEX: usize = 8;
/// First byte after the time fields; zeros from here on.
const END_INDEX: usize = 16;
/// Years a clock message may carry; anything else is a mistake.
const YEARS: std::ops::RangeInclusive<u16> = 2020..=2099;

/// A local date and time, as shown on a wall clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockTime {
    /// Full year, 2020..=2099.
    pub year: u16,
    /// Month, 1..=12.
    pub month: u8,
    /// Day of the month, starting at 1.
    pub day: u8,
    /// Hour, 0..=23.
    pub hour: u8,
    /// Minute, 0..=59.
    pub minute: u8,
    /// Second, 0..=59.
    pub second: u8,
}

/// Number of days in a month of a year (leap years included), or 0 for
/// a month that does not exist.
fn days_in_month(year: u16, month: u8) -> u8 {
    let leap = (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    }
}

impl ClockTime {
    /// True for a date and time that exists and that the dock accepts.
    pub fn is_valid(&self) -> bool {
        YEARS.contains(&self.year)
            && (1..=days_in_month(self.year, self.month)).contains(&self.day)
            && self.hour < 24
            && self.minute < 60
            && self.second < 60
    }
}

/// Build the clock message of the given total length.
///
/// Returns `None` when the length is outside 65..=256 or the time is not
/// valid, so a wrong time can never be sent.
pub fn clock_request(time: ClockTime, length: usize) -> Option<Vec<u8>> {
    if !(MIN_REQUEST_LEN..=MAX_REQUEST_LEN).contains(&length) || !time.is_valid() {
        return None;
    }
    let [year_high, year_low] = time.year.to_be_bytes();
    let mut report = vec![0u8; length];
    report[1] = CLOCK_COMMAND;
    report[MARKER_INDEX..END_INDEX].copy_from_slice(&[
        CLOCK_MARKER,
        year_high,
        year_low,
        time.month,
        time.day,
        time.hour,
        time.minute,
        time.second,
    ]);
    Some(report)
}

/// True only for a well-formed clock message: allowed length, report ID
/// `00`, command `28`, the marker, a valid date and time, and zeros
/// everywhere else.
pub fn is_approved_clock(report: &[u8]) -> bool {
    if !(MIN_REQUEST_LEN..=MAX_REQUEST_LEN).contains(&report.len()) {
        return false;
    }
    let zeros = |bytes: &[u8]| bytes.iter().all(|byte| *byte == 0);
    let time = ClockTime {
        year: u16::from_be_bytes([report[9], report[10]]),
        month: report[11],
        day: report[12],
        hour: report[13],
        minute: report[14],
        second: report[15],
    };
    report[0] == 0
        && report[1] == CLOCK_COMMAND
        && zeros(&report[2..MARKER_INDEX])
        && report[MARKER_INDEX] == CLOCK_MARKER
        && time.is_valid()
        && zeros(&report[END_INDEX..])
}

#[cfg(test)]
mod tests {
    use super::*;

    const TIME: ClockTime = ClockTime {
        year: 2026,
        month: 12,
        day: 23,
        hour: 21,
        minute: 5,
        second: 9,
    };

    #[test]
    fn message_matches_the_layout_of_the_existing_apps() {
        let request = clock_request(TIME, 65).unwrap();
        let mut expected = [0u8; 65];
        expected[1] = 0x28;
        expected[8..16].copy_from_slice(&[0xD7, 0x07, 0xEA, 12, 23, 21, 5, 9]);
        assert_eq!(request, expected);
        assert!(is_approved_clock(&request));
    }

    #[test]
    fn impossible_times_and_lengths_are_never_built() {
        let wrong = [
            ClockTime { year: 2019, ..TIME },
            ClockTime { year: 2100, ..TIME },
            ClockTime { month: 0, ..TIME },
            ClockTime { month: 13, ..TIME },
            ClockTime { day: 0, ..TIME },
            ClockTime {
                month: 2,
                day: 29,
                ..TIME
            },
            ClockTime {
                month: 4,
                day: 31,
                ..TIME
            },
            ClockTime { hour: 24, ..TIME },
            ClockTime { minute: 60, ..TIME },
            ClockTime { second: 60, ..TIME },
        ];
        for time in wrong {
            assert_eq!(clock_request(time, 65), None, "{time:?}");
        }
        assert_eq!(clock_request(TIME, 64), None);
        assert_eq!(clock_request(TIME, 257), None);
        let leap_day = ClockTime {
            year: 2028,
            month: 2,
            day: 29,
            ..TIME
        };
        assert!(clock_request(leap_day, 256).is_some());
    }

    #[test]
    fn any_change_outside_the_time_fields_is_refused() {
        let request = clock_request(TIME, 65).unwrap();
        for index in (0..9).chain(16..65) {
            let mut changed = request.clone();
            changed[index] ^= 0x01;
            assert!(!is_approved_clock(&changed), "byte {index}");
        }
        assert!(!is_approved_clock(&request[..64]));
        assert!(!is_approved_clock(&[]));
    }

    #[test]
    fn a_wrong_time_inside_a_message_is_refused() {
        let mut request = clock_request(TIME, 65).unwrap();
        request[13] = 24;
        assert!(!is_approved_clock(&request));
        // The battery request is not a clock message.
        let battery = crate::apex_request::battery_request(65).unwrap();
        assert!(!is_approved_clock(&battery));
    }
}
