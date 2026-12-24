//! Rules shared by every front end: what battery state to show, when to
//! alert and when to poll.
//!
//! This crate has no device I/O, no clock and no user interface. Callers
//! pass in poll results and the current time, which makes every rule easy
//! to test. The rules follow the Windows app (`AlertPolicy.cs`,
//! `ConnectionAlertPolicy.cs`, `DevicePollSchedule.cs`) so both behave
//! the same.
//!
//! ```
//! use ajazz_core::monitor::{BatteryState, Event, Monitor, PollResult};
//! use ajazz_core::alerts::Thresholds;
//!
//! let mut monitor = Monitor::default();
//! let events = monitor.apply(PollResult::Fresh(49), Thresholds::default());
//! assert_eq!(monitor.state(), BatteryState::Fresh { percent: 49 });
//! assert!(events.contains(&Event::LowBattery { below: 50 }));
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod alerts;
pub mod history;
pub mod monitor;
pub mod panel;
pub mod schedule;
pub mod screen;
