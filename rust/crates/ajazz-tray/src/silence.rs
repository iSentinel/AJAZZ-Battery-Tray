//! The rule for noticing that the worker thread went silent.
//!
//! A device can block a reading for good: the system then never returns
//! from the call. The icon would keep its last number and look as if it
//! was up to date, so after a while the user is told that it is not.

use std::time::{Duration, Instant};

/// How much longer than the reading interval the worker may take. A
/// slow round (several docks with a new picture for their screens, a
/// diagnostic report) ends well before that.
pub const PATIENCE: Duration = Duration::from_secs(120);

/// When the worker was last heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Silence {
    /// `None` once the silence was noticed, until the next sign of life.
    heard: Option<Instant>,
}

impl Silence {
    /// Start waiting for the worker at `now`.
    pub fn new(now: Instant) -> Self {
        Self { heard: Some(now) }
    }

    /// The worker sent something at `now`.
    pub fn end(&mut self, now: Instant) {
        self.heard = Some(now);
    }

    /// The moment the silence is too long when the battery is read
    /// every `interval`; `None` when it was noticed already.
    pub fn deadline(&self, interval: Duration) -> Option<Instant> {
        self.heard.map(|heard| heard + interval + PATIENCE)
    }

    /// True once when the silence has become too long at `now`.
    pub fn is_too_long(&mut self, now: Instant, interval: Duration) -> bool {
        let too_long = self
            .deadline(interval)
            .is_some_and(|deadline| now >= deadline);
        if too_long {
            self.heard = None;
        }
        too_long
    }
}
