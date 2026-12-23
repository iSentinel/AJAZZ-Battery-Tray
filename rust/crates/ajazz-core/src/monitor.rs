//! Turns a stream of poll results into the state to show and the events
//! to announce.

use crate::alerts::{DisconnectAlert, LowBatteryAlert, Thresholds};

/// What one poll of one receiver found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollResult {
    /// A trusted battery value, 1..=100. A value outside that range is
    /// not believed: the monitor treats the poll as [`PollResult::NoValue`].
    Fresh(u8),
    /// The mouse is asleep or offline. The receiver may still report the
    /// charge the mouse had before it went to sleep.
    Asleep {
        /// Remembered charge from the receiver, if it gave one. A value
        /// outside 1..=100 is ignored, as if none was given.
        last_known: Option<u8>,
    },
    /// The receiver is plugged in but gave no usable value.
    NoValue,
    /// The receiver is not in the device list.
    ReceiverMissing,
    /// The device list itself could not be read. This says nothing about
    /// the receiver, so it never counts as a disconnect. It also does not
    /// reset the count of missing polls: "missing, unknown, missing"
    /// confirms a disconnect just like two missing polls in a row. The
    /// Windows app behaves the same way (it skips such a poll).
    PresenceUnknown,
}

/// What a front end should show for one receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BatteryState {
    /// No value has been seen yet. Show no number.
    #[default]
    Unknown,
    /// A value measured by the latest poll.
    Fresh {
        /// Battery level, 1..=100.
        percent: u8,
    },
    /// An older value. Show it as "last known", never as current.
    Cached {
        /// Last known battery level, 1..=100.
        percent: u8,
    },
    /// The receiver was unplugged (confirmed by two polls). Show no number.
    Disconnected,
}

/// Something worth telling the user, produced by [`Monitor::apply`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The state to show changed.
    StateChanged(BatteryState),
    /// A fresh value fell below this level (10, 25 or 50).
    LowBattery {
        /// The level that was crossed.
        below: u8,
    },
    /// The receiver was unplugged after having worked.
    ReceiverDisconnected,
}

/// Lowest and highest battery level that can be shown.
const VALID_PERCENT: std::ops::RangeInclusive<u8> = 1..=100;

/// The value, if it is a possible battery level (1..=100).
fn valid_percent(percent: u8) -> Option<u8> {
    VALID_PERCENT.contains(&percent).then_some(percent)
}

/// Replace values that cannot be battery levels, so that nothing outside
/// 1..=100 can ever reach the shown state or raise an alert, whatever a
/// caller passes in.
fn checked(result: PollResult) -> PollResult {
    match result {
        PollResult::Fresh(percent) => {
            valid_percent(percent).map_or(PollResult::NoValue, PollResult::Fresh)
        }
        PollResult::Asleep { last_known } => PollResult::Asleep {
            last_known: last_known.and_then(valid_percent),
        },
        other => other,
    }
}

/// Tracks one receiver across polls.
#[derive(Debug, Clone, Default)]
pub struct Monitor {
    state: BatteryState,
    low_battery: LowBatteryAlert,
    disconnect: DisconnectAlert,
}

impl Monitor {
    /// The state to show right now.
    pub fn state(&self) -> BatteryState {
        self.state
    }

    /// The last value that can still be shown as "last known".
    fn remembered(&self) -> Option<u8> {
        match self.state {
            BatteryState::Fresh { percent } | BatteryState::Cached { percent } => Some(percent),
            BatteryState::Unknown | BatteryState::Disconnected => None,
        }
    }

    /// State for a poll where the receiver is present but gave no fresh
    /// value: keep a value as cached, preferring the receiver's own.
    fn stale_state(&self, last_known: Option<u8>) -> BatteryState {
        match last_known.or(self.remembered()) {
            Some(percent) => BatteryState::Cached { percent },
            None => BatteryState::Unknown,
        }
    }

    /// Feed one poll result and get the events it caused.
    ///
    /// Values outside 1..=100 are never shown and never alert: such a
    /// fresh value counts as no value, such a remembered value is dropped.
    /// Only [`PollResult::Fresh`] can raise a low-battery alert. A missing
    /// receiver keeps the previous state until two polls in a row confirm
    /// it; then the remembered value is dropped.
    pub fn apply(&mut self, result: PollResult, thresholds: Thresholds) -> Vec<Event> {
        let mut events = Vec::new();
        let next = match checked(result) {
            PollResult::Fresh(percent) => {
                self.disconnect.evaluate(true, true);
                if let Some(below) = self.low_battery.evaluate(percent, thresholds) {
                    events.push(Event::LowBattery { below });
                }
                BatteryState::Fresh { percent }
            }
            PollResult::Asleep { last_known } => {
                self.disconnect.evaluate(false, true);
                self.stale_state(last_known)
            }
            PollResult::NoValue => {
                self.disconnect.evaluate(false, true);
                self.stale_state(None)
            }
            PollResult::ReceiverMissing => self.apply_missing(&mut events),
            PollResult::PresenceUnknown => self.state,
        };
        if next != self.state {
            self.state = next;
            events.insert(0, Event::StateChanged(next));
        }
        events
    }

    /// Handle a poll where the receiver is not listed.
    fn apply_missing(&mut self, events: &mut Vec<Event>) -> BatteryState {
        if self.disconnect.evaluate(false, false) {
            events.push(Event::ReceiverDisconnected);
        }
        if self.disconnect.is_confirmed_missing() {
            BatteryState::Disconnected
        } else {
            self.state
        }
    }
}
