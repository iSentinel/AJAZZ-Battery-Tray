//! When each receiver is due for its next poll.
//!
//! The caller supplies a steadily increasing time in milliseconds (a
//! monotonic clock), so changes to the wall clock cannot cause bursts.

use std::collections::HashMap;

/// Poll intervals the user may choose, in seconds.
pub const ALLOWED_INTERVALS: [u32; 4] = [15, 30, 60, 120];

/// Interval used when a setting is missing or not allowed.
pub const DEFAULT_INTERVAL: u32 = 30;

/// True when `seconds` is one of the allowed intervals.
pub fn is_valid_interval(seconds: u32) -> bool {
    ALLOWED_INTERVALS.contains(&seconds)
}

/// Return `seconds` when allowed, otherwise the default of 30.
pub fn normalize_interval(seconds: u32) -> u32 {
    if is_valid_interval(seconds) {
        seconds
    } else {
        DEFAULT_INTERVAL
    }
}

/// Remembers when each receiver was last polled.
#[derive(Debug, Clone, Default)]
pub struct PollSchedule {
    last_attempt: HashMap<String, u64>,
}

impl PollSchedule {
    /// True when the receiver `key` should be polled now.
    ///
    /// A receiver that was never polled is due at once. `force` (manual
    /// refresh) is always due. If time went backwards the receiver is due,
    /// which avoids a long silent gap. There are no catch-up polls: one
    /// late poll simply restarts the interval.
    pub fn is_due(&self, key: &str, now_ms: u64, seconds: u32, force: bool) -> bool {
        let Some(last) = self.last_attempt.get(key) else {
            return true;
        };
        if force || now_ms < *last {
            return true;
        }
        now_ms - last >= u64::from(normalize_interval(seconds)) * 1000
    }

    /// Record that a poll of `key` finished at `now_ms`, even if it failed.
    pub fn complete(&mut self, key: &str, now_ms: u64) {
        self.last_attempt.insert(key.to_owned(), now_ms);
    }

    /// Forget every receiver that is not in `present`. Call this only
    /// after a device listing that succeeded.
    pub fn keep_only(&mut self, present: &[&str]) {
        self.last_attempt
            .retain(|key, _| present.contains(&key.as_str()));
    }
}

/// Time between two automatic updates of the dock clock: five minutes,
/// as in the Windows app.
pub const CLOCK_SYNC_INTERVAL_MS: u64 = 5 * 60 * 1000;

/// Decides when the dock clock should be set again: when a dock is
/// plugged in, and then every five minutes. Never more often, so the
/// dock is not written to over and over.
#[derive(Debug, Clone, Default)]
pub struct ClockSchedule {
    last_attempt: Option<u64>,
    dock_was_present: bool,
}

impl ClockSchedule {
    /// True when the clock should be set now. Call it after every poll
    /// with the same steadily increasing time as [`PollSchedule`].
    ///
    /// Nothing is due while no dock is plugged in or while the automatic
    /// update is turned off. A dock that was just plugged in is due at
    /// once. If time went backwards, the update is due.
    pub fn should_attempt(&mut self, now_ms: u64, enabled: bool, dock_present: bool) -> bool {
        if !dock_present {
            self.dock_was_present = false;
            return false;
        }
        let just_connected = !self.dock_was_present;
        self.dock_was_present = true;
        let interval_passed = self
            .last_attempt
            .is_none_or(|last| now_ms < last || now_ms - last >= CLOCK_SYNC_INTERVAL_MS);
        enabled && (just_connected || interval_passed)
    }

    /// Record that the clock message was sent at `now_ms`, even if
    /// sending failed, so a broken dock is not retried at every poll.
    pub fn record_attempt(&mut self, now_ms: u64) {
        self.last_attempt = Some(now_ms);
    }
}
