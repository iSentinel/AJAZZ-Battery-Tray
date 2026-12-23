//! When each receiver is due for its next poll.
//!
//! The caller supplies a steadily increasing time in milliseconds (a
//! monotonic clock), so changes to the wall clock cannot cause bursts.

use std::collections::{BTreeMap, HashMap};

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

/// Decides which docks should get the time now: a dock that was just
/// plugged in, every dock right after the automatic update is turned
/// on, and then each dock every five minutes. Never more often, so a
/// dock is not written to over and over.
///
/// Every dock is followed on its own (`K` tells docks apart), so a dock
/// added next to one that is already plugged in still gets its first
/// update at once.
#[derive(Debug, Clone)]
pub struct ClockSchedule<K> {
    last_attempt: BTreeMap<K, u64>,
    was_enabled: bool,
}

impl<K> Default for ClockSchedule<K> {
    fn default() -> Self {
        Self {
            last_attempt: BTreeMap::new(),
            was_enabled: false,
        }
    }
}

impl<K: Ord + Copy> ClockSchedule<K> {
    /// The docks out of `present` whose clock should be set now. Call it
    /// after every poll with the same steadily increasing time as
    /// [`PollSchedule`].
    ///
    /// Nothing is due while the automatic update is turned off. A dock
    /// that is not plugged in is forgotten, so it is due at once when it
    /// comes back. If time went backwards, the update is due.
    pub fn due(&mut self, now_ms: u64, enabled: bool, present: &[K]) -> Vec<K> {
        self.last_attempt.retain(|dock, _| present.contains(dock));
        let just_enabled = enabled && !self.was_enabled;
        self.was_enabled = enabled;
        if !enabled {
            return Vec::new();
        }
        let interval_passed = |dock: &K| {
            let last = self.last_attempt.get(dock);
            last.is_none_or(|last| now_ms < *last || now_ms - last >= CLOCK_SYNC_INTERVAL_MS)
        };
        let docks = present.iter().copied();
        docks
            .filter(|dock| just_enabled || interval_passed(dock))
            .collect()
    }

    /// Record that the clock message was sent to `dock` at `now_ms`,
    /// even if sending failed, so a broken dock is not retried at every
    /// poll.
    pub fn record_attempt(&mut self, dock: K, now_ms: u64) {
        self.last_attempt.insert(dock, now_ms);
    }
}
