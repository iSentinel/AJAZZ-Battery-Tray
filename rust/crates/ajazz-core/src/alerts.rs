//! When to tell the user about a low battery or a lost receiver.

/// Which low-battery levels the user wants to hear about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thresholds {
    /// Alert when the level falls below 50 %.
    pub below_50: bool,
    /// Alert when the level falls below 25 %.
    pub below_25: bool,
    /// Alert when the level falls below 10 %.
    pub below_10: bool,
}

impl Default for Thresholds {
    /// All three levels are on, as in the Windows app.
    fn default() -> Self {
        Self {
            below_50: true,
            below_25: true,
            below_10: true,
        }
    }
}

impl Thresholds {
    /// The levels a user can turn on or off, highest first.
    pub const LIMITS: [u8; 3] = [50, 25, 10];

    /// True when alerts for the level `limit` (10, 25 or 50) are on.
    pub fn is_enabled(&self, limit: u8) -> bool {
        match limit {
            10 => self.below_10,
            25 => self.below_25,
            50 => self.below_50,
            _ => false,
        }
    }

    /// The same choices with the level `limit` (10, 25 or 50) turned on
    /// or off. Any other number changes nothing.
    pub fn with(mut self, limit: u8, enabled: bool) -> Self {
        match limit {
            10 => self.below_10 = enabled,
            25 => self.below_25 = enabled,
            50 => self.below_50 = enabled,
            _ => {}
        }
        self
    }
}

/// The three levels as (limit, re-arm level), most urgent first.
///
/// A level is armed again only after the battery rises five points above
/// it, so a value hovering around a limit does not alert repeatedly.
const LEVELS: [(u8, u8); 3] = [(10, 15), (25, 30), (50, 55)];

/// Alerts once per low-battery level until the battery is recharged.
#[derive(Debug, Clone, Default)]
pub struct LowBatteryAlert {
    /// Limits already reported (or passed) since the last recharge.
    notified: Vec<u8>,
}

impl LowBatteryAlert {
    /// Feed one fresh battery value. Returns the most urgent level that
    /// was newly crossed (10, 25 or 50), or `None`.
    ///
    /// A level that is turned on while the battery is already below it
    /// alerts at the next value, unless that level was already passed
    /// together with a more urgent alert (then it waits for a recharge
    /// like any reported level). Turning a level off never causes an
    /// alert.
    ///
    /// Pass only fresh, trusted values: cached or remembered values must
    /// never raise an alert. Values above 100 are ignored.
    pub fn evaluate(&mut self, percent: u8, enabled: Thresholds) -> Option<u8> {
        if percent > 100 {
            return None;
        }
        let rearmed = |limit: &u8| {
            LEVELS
                .iter()
                .any(|(level, rearm)| level == limit && percent >= *rearm)
        };
        self.notified.retain(|limit| !rearmed(limit));
        let crossed = LEVELS.iter().filter(|(limit, _)| percent < *limit);
        let urgent = crossed
            .clone()
            .find(|(limit, _)| enabled.is_enabled(*limit) && !self.notified.contains(limit))
            .map(|(limit, _)| *limit);
        if urgent.is_some() {
            // A large drop marks every crossed level, even muted ones, so
            // only the most urgent alert is shown.
            for (limit, _) in crossed {
                if !self.notified.contains(limit) {
                    self.notified.push(*limit);
                }
            }
        }
        urgent
    }
}

/// Alerts once when the receiver has been missing for two polls in a row,
/// and only after it was seen working at least once.
#[derive(Debug, Clone, Default)]
pub struct DisconnectAlert {
    seen_online: bool,
    alerted: bool,
    missing_polls: u8,
}

impl DisconnectAlert {
    /// Number of missing polls in a row that confirm a disconnect.
    pub const CONFIRM_POLLS: u8 = 2;

    /// Feed one poll. `connected` means a fresh value arrived;
    /// `receiver_present` means the receiver is plugged in (the mouse may
    /// be asleep). Returns `true` exactly once per confirmed disconnect.
    pub fn evaluate(&mut self, connected: bool, receiver_present: bool) -> bool {
        if connected {
            self.seen_online = true;
            self.missing_polls = 0;
            self.alerted = false;
            return false;
        }
        if receiver_present {
            self.missing_polls = 0;
            return false;
        }
        if self.missing_polls < Self::CONFIRM_POLLS {
            self.missing_polls += 1;
        }
        if !self.seen_online || self.alerted || self.missing_polls < Self::CONFIRM_POLLS {
            return false;
        }
        self.alerted = true;
        true
    }

    /// True when the receiver has been missing long enough to count as
    /// unplugged, whether or not an alert was raised.
    pub fn is_confirmed_missing(&self) -> bool {
        self.missing_polls >= Self::CONFIRM_POLLS
    }
}
