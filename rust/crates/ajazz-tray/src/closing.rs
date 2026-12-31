//! The rule for closing the tray: after "Exit" the program waits a
//! limited time for the worker to give the dock screens their clock
//! back, and then closes whatever happened.

use std::path::Path;
use std::time::{Duration, Instant};

/// Name of the file, next to the settings, with which the Windows setup
/// program (`installer/ajazz-tray.iss`) asks the program to close.
pub const REQUEST_FILE: &str = "close.request";

/// Whether the file at `path` asks the program to close. The file is
/// removed, so each request counts once.
pub fn is_requested(path: &Path) -> bool {
    std::fs::remove_file(path).is_ok()
}

/// How long the program waits after "Exit" at most.
pub const CLOSING_TIME: Duration = Duration::from_secs(15);

/// Whether the program is closing, and until when it waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Closing {
    deadline: Option<Instant>,
}

impl Closing {
    /// Start closing at `now`. Returns true the first time only: a
    /// second "Exit" neither starts over nor moves the deadline.
    pub fn start(&mut self, now: Instant) -> bool {
        if self.deadline.is_some() {
            return false;
        }
        self.deadline = Some(now + CLOSING_TIME);
        true
    }

    /// True once "Exit" was chosen. Menu commands are ignored then.
    pub fn is_closing(&self) -> bool {
        self.deadline.is_some()
    }

    /// The moment the program closes at the latest; `None` while it is
    /// not closing.
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// True when the program is closing and has waited long enough.
    pub fn timed_out(&self, now: Instant) -> bool {
        self.deadline.is_some_and(|deadline| now >= deadline)
    }
}
