//! One place that polls the battery interfaces and remembers their state.
//!
//! [`Service::poll`] reads every supported dock or cabled mouse once,
//! feeds the results to the rules in `ajazz-core` and returns what
//! changed. The command line `watch` command and the tray both use it,
//! so they always agree on what to show and when to alert.
//!
//! The AULA L99 keyboard dongle is polled only after
//! [`Service::set_aula_l99`] turned it on, because other AULA keyboards
//! share its USB IDs.
//!
//! Only the approved battery status requests are sent (through
//! `ajazz-hid`). Names contain no serial number and no device path.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use ajazz_core::alerts::Thresholds;
use ajazz_core::monitor::{BatteryState, Event, Monitor, PollResult};
use ajazz_hid::aula_l99;
use ajazz_hid::{query_battery, trusted_reading, HidBackend, HidError, InterfaceInfo, ReadOutcome};
use ajazz_protocol::Rejection;
use std::collections::BTreeMap;
use std::time::Duration;

/// What one poll changed for one device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceUpdate {
    /// Stable short name, such as `2.4 GHz dock 3151:5007 #1`.
    pub name: String,
    /// Events caused by this poll (may be empty).
    pub events: Vec<Event>,
}

/// Polls battery interfaces and keeps one [`Monitor`] per device.
#[derive(Debug, Default)]
pub struct Service {
    monitors: BTreeMap<String, Monitor>,
    thresholds: Thresholds,
    aula_l99: bool,
}

/// Start of the name of every AULA L99 dongle.
const AULA_NAME: &str = "AULA L99 dongle 05AC:024F";

/// Give every battery interface a short name that stays the same between
/// polls, such as `2.4 GHz dock 3151:5007 #1`. No serial or path.
fn named_endpoints(interfaces: &[InterfaceInfo]) -> Vec<(String, &InterfaceInfo)> {
    let mut seen: BTreeMap<(u16, u16), usize> = BTreeMap::new();
    let endpoints = interfaces.iter().filter(|info| info.is_battery_endpoint());
    endpoints
        .map(|info| {
            let number = seen.entry((info.vendor_id, info.product_id)).or_insert(0);
            *number += 1;
            let connection = info.connection().unwrap_or("device");
            let name = format!(
                "{connection} {:04X}:{:04X} #{number}",
                info.vendor_id, info.product_id
            );
            (name, info)
        })
        .collect()
}

/// Poll one battery interface and sum the outcome up for the monitor.
fn poll_endpoint(
    backend: &dyn HidBackend,
    info: &InterfaceInfo,
    wait: &dyn Fn(Duration),
) -> PollResult {
    let Ok(mut device) = backend.open(info.position) else {
        return PollResult::NoValue;
    };
    let attempts = query_battery(device.as_mut(), wait);
    if let Some(reading) = trusted_reading(&attempts) {
        return PollResult::Fresh(reading.percent);
    }
    let asleep = attempts.iter().find_map(|attempt| match &attempt.outcome {
        ReadOutcome::Decoded {
            result: Err(Rejection::F7AsleepOrOffline { last_known }),
            ..
        } => Some(*last_known),
        _ => None,
    });
    match asleep {
        Some(last_known) => PollResult::Asleep { last_known },
        None => PollResult::NoValue,
    }
}

/// Poll every AULA L99 dongle once. A sleeping keyboard gives no reply;
/// that counts as "no value", so an earlier value stays as last known.
fn poll_aula(backend: &dyn HidBackend, interfaces: &[InterfaceInfo]) -> Vec<(String, PollResult)> {
    let dongles = interfaces
        .iter()
        .filter(|info| aula_l99::is_battery_endpoint(info));
    let poll_one = |(index, info): (usize, &InterfaceInfo)| {
        let percent = backend
            .open_reports(info.position)
            .ok()
            .and_then(|mut device| aula_l99::query_battery(device.as_mut()).percent());
        let result = percent.map_or(PollResult::NoValue, PollResult::Fresh);
        (format!("{AULA_NAME} #{}", index + 1), result)
    };
    dongles.enumerate().map(poll_one).collect()
}

impl Service {
    /// A service with the default alert levels (50, 25 and 10 %).
    /// The AULA L99 dongle is not polled until it is turned on.
    pub fn new() -> Self {
        Self::default()
    }

    /// Turn polling of the AULA L99 keyboard dongle on or off. Turning
    /// it off forgets the keyboard, so it is not reported as unplugged.
    pub fn set_aula_l99(&mut self, enabled: bool) {
        self.aula_l99 = enabled;
        if !enabled {
            self.monitors.retain(|name, _| !name.starts_with(AULA_NAME));
        }
    }

    /// Current state of every device seen so far, sorted by name.
    pub fn states(&self) -> Vec<(String, BatteryState)> {
        let states = self.monitors.iter();
        states
            .map(|(name, monitor)| (name.clone(), monitor.state()))
            .collect()
    }

    /// Feed one result per device to the monitors.
    fn apply(&mut self, results: Vec<(String, PollResult)>) -> Vec<DeviceUpdate> {
        let thresholds = self.thresholds;
        let apply_one = |(name, result): (String, PollResult)| {
            let monitor = self.monitors.entry(name.clone()).or_default();
            let events = monitor.apply(result, thresholds);
            DeviceUpdate { name, events }
        };
        results.into_iter().map(apply_one).collect()
    }

    /// Read every battery interface once and return what changed.
    ///
    /// A device seen before but absent now counts as a missing receiver
    /// (confirmed after two polls). When the device list itself cannot be
    /// read, the error is returned and no device is treated as unplugged.
    pub fn poll(
        &mut self,
        backend: &dyn HidBackend,
        wait: &dyn Fn(Duration),
    ) -> Result<Vec<DeviceUpdate>, HidError> {
        let known: Vec<String> = self.monitors.keys().cloned().collect();
        let interfaces = match backend.interfaces() {
            Ok(interfaces) => interfaces,
            Err(error) => {
                let unknown = |name| (name, PollResult::PresenceUnknown);
                self.apply(known.into_iter().map(unknown).collect());
                return Err(error);
            }
        };
        let mut results: Vec<(String, PollResult)> = named_endpoints(&interfaces)
            .into_iter()
            .map(|(name, info)| (name, poll_endpoint(backend, info, wait)))
            .collect();
        if self.aula_l99 {
            results.extend(poll_aula(backend, &interfaces));
        }
        let is_missing = |name: &String| !results.iter().any(|(polled, _)| polled == name);
        let missing: Vec<String> = known.into_iter().filter(is_missing).collect();
        let missing = missing.into_iter();
        results.extend(missing.map(|name| (name, PollResult::ReceiverMissing)));
        Ok(self.apply(results))
    }
}
