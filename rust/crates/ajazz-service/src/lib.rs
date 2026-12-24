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

pub mod clock;
pub mod screen;

use ajazz_core::alerts::Thresholds;
use ajazz_core::monitor::{BatteryState, Event, Monitor, PollResult};
use ajazz_hid::aula_l99;
use ajazz_hid::dock_clock;
use ajazz_hid::{
    query_battery, trusted_reading, DeviceId, HidBackend, HidError, InterfaceInfo, ReadOutcome,
};
use ajazz_protocol::Rejection;
use screen::DockLevel;
use std::collections::BTreeMap;
use std::time::Duration;

/// What one poll changed for one device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceUpdate {
    /// Short name, such as `2.4 GHz dock 3151:5007 #1`. A device keeps
    /// its name for as long as it is tracked.
    pub name: String,
    /// Events caused by this poll (may be empty).
    pub events: Vec<Event>,
}

/// One device the service keeps track of.
#[derive(Debug)]
struct Tracked {
    /// Kind of device, such as `2.4 GHz dock 3151:5007`.
    kind: String,
    /// Number that tells devices of the same kind apart in their names.
    number: usize,
    /// Battery state and alert history of this device only.
    monitor: Monitor,
}

impl Tracked {
    /// Name shown to the user, such as `2.4 GHz dock 3151:5007 #1`.
    fn name(&self) -> String {
        format!("{} #{}", self.kind, self.number)
    }
}

/// Polls battery interfaces and keeps one [`Monitor`] per device.
///
/// A device is recognised by its [`DeviceId`], never by its place in the
/// device list. So when one of two identical receivers is unplugged, or
/// the system lists them in another order, each keeps its own battery
/// value, alert history and name. The identity is used only inside the
/// service; names contain a plain number instead.
#[derive(Debug, Default)]
pub struct Service {
    devices: BTreeMap<DeviceId, Tracked>,
    thresholds: Thresholds,
    /// Alert levels of single devices, by device name; they come
    /// before the levels for every device.
    own_thresholds: BTreeMap<String, Thresholds>,
    aula_l99: bool,
    docks: Vec<DockLevel>,
}

/// Kind of every AULA L99 dongle; the names of these devices start
/// with it.
pub const AULA_KIND: &str = "AULA L99 dongle 05AC:024F";

/// Kind of a dock or cabled mouse, such as `2.4 GHz dock 3151:5007`.
fn apex_kind(info: &InterfaceInfo) -> String {
    let connection = info.connection().unwrap_or("device");
    format!(
        "{connection} {:04X}:{:04X}",
        info.vendor_id, info.product_id
    )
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

/// Sum up one dock for the screen: a value counts as fresh only when it
/// was just read and is a possible battery level.
fn dock_level(info: &InterfaceInfo, result: PollResult) -> DockLevel {
    let fresh = match result {
        PollResult::Fresh(percent) if (1..=100).contains(&percent) => Some(percent),
        _ => None,
    };
    DockLevel {
        identity: info.identity,
        position: info.position,
        fresh,
    }
}

/// Poll one AULA L99 dongle. A sleeping keyboard gives no reply; that
/// counts as "no value", so an earlier value stays as last known.
fn poll_dongle(backend: &dyn HidBackend, info: &InterfaceInfo) -> PollResult {
    let percent = backend
        .open_reports(info.position)
        .ok()
        .and_then(|mut device| aula_l99::query_battery(device.as_mut()).percent());
    percent.map_or(PollResult::NoValue, PollResult::Fresh)
}

impl Service {
    /// A service with the default alert levels (50, 25 and 10 %).
    /// The AULA L99 dongle is not polled until it is turned on.
    pub fn new() -> Self {
        Self::default()
    }

    /// Every dock with a screen that the latest successful poll saw
    /// plugged in, with the charge it just read.
    pub fn dock_levels(&self) -> &[DockLevel] {
        &self.docks
    }

    /// Choose which low battery levels (50, 25, 10 %) raise an alert.
    /// It applies from the next poll on, for every device.
    pub fn set_thresholds(&mut self, thresholds: Thresholds) {
        self.thresholds = thresholds;
    }

    /// Give single devices their own alert levels, by device name
    /// (such as `2.4 GHz dock 3151:5007 #1`). A device that is not
    /// named here uses the levels for every device. It applies from the
    /// next poll on and replaces what was given before.
    pub fn set_device_thresholds(&mut self, own: BTreeMap<String, Thresholds>) {
        self.own_thresholds = own;
    }

    /// Turn polling of the AULA L99 keyboard dongle on or off. Turning
    /// it off forgets the keyboard, so it is not reported as unplugged.
    pub fn set_aula_l99(&mut self, enabled: bool) {
        self.aula_l99 = enabled;
        if !enabled {
            self.devices.retain(|_, device| device.kind != AULA_KIND);
        }
    }

    /// Current state of every device seen so far, sorted by name.
    pub fn states(&self) -> Vec<(String, BatteryState)> {
        let devices = self.devices.values();
        let mut states: Vec<(String, BatteryState)> = devices
            .map(|device| (device.name(), device.monitor.state()))
            .collect();
        states.sort_by(|left, right| left.0.cmp(&right.0));
        states
    }

    /// Start keeping track of a device that was not seen before, with a
    /// fresh battery state and the lowest free number of its kind.
    ///
    /// Devices of the same kind that are confirmed unplugged are
    /// forgotten first, so a receiver moved to another USB port does not
    /// leave a "disconnected" entry behind forever. The new device gets
    /// none of their values or alert history.
    fn track(&mut self, identity: DeviceId, kind: String) {
        if self.devices.contains_key(&identity) {
            return;
        }
        let is_gone = |device: &Tracked| device.monitor.state() == BatteryState::Disconnected;
        self.devices
            .retain(|_, device| device.kind != kind || !is_gone(device));
        let used = |number| {
            let mut same_kind = self.devices.values().filter(|device| device.kind == kind);
            same_kind.any(|device| device.number == number)
        };
        let number = (1..).find(|number| !used(*number)).unwrap_or(1);
        let monitor = Monitor::default();
        let device = Tracked {
            kind,
            number,
            monitor,
        };
        self.devices.insert(identity, device);
    }

    /// Feed one result per tracked device to its monitor.
    fn apply(&mut self, results: Vec<(DeviceId, PollResult)>) -> Vec<DeviceUpdate> {
        let thresholds = self.thresholds;
        let apply_one = |(identity, result): (DeviceId, PollResult)| {
            let device = self.devices.get_mut(&identity)?;
            let name = device.name();
            let own = self.own_thresholds.get(&name).copied();
            let events = device.monitor.apply(result, own.unwrap_or(thresholds));
            Some(DeviceUpdate { name, events })
        };
        results.into_iter().filter_map(apply_one).collect()
    }

    /// Give every tracked device the same result.
    fn apply_to_all(&mut self, result: PollResult) -> Vec<DeviceUpdate> {
        let known: Vec<DeviceId> = self.devices.keys().copied().collect();
        self.apply(known.into_iter().map(|id| (id, result)).collect())
    }

    /// Poll every listed battery interface once, in listing order.
    fn poll_listed(
        &mut self,
        backend: &dyn HidBackend,
        interfaces: &[InterfaceInfo],
        wait: &dyn Fn(Duration),
    ) -> Vec<(DeviceId, PollResult)> {
        let mut results = Vec::new();
        self.docks.clear();
        for info in interfaces.iter().filter(|info| info.is_battery_endpoint()) {
            self.track(info.identity, apex_kind(info));
            let result = poll_endpoint(backend, info, wait);
            if dock_clock::is_clock_endpoint(info) {
                self.docks.push(dock_level(info, result));
            }
            results.push((info.identity, result));
        }
        let is_dongle = |info: &&InterfaceInfo| aula_l99::is_battery_endpoint(info);
        for info in interfaces.iter().filter(is_dongle) {
            if self.aula_l99 {
                self.track(info.identity, AULA_KIND.to_owned());
                results.push((info.identity, poll_dongle(backend, info)));
            }
        }
        results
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
        let interfaces = match backend.interfaces() {
            Ok(interfaces) => interfaces,
            Err(error) => {
                self.apply_to_all(PollResult::PresenceUnknown);
                return Err(error);
            }
        };
        let known: Vec<DeviceId> = self.devices.keys().copied().collect();
        let mut results = self.poll_listed(backend, &interfaces, wait);
        let is_missing = |id: &DeviceId| !results.iter().any(|(polled, _)| polled == id);
        let missing: Vec<DeviceId> = known.into_iter().filter(is_missing).collect();
        let missing = missing.into_iter();
        results.extend(missing.map(|id| (id, PollResult::ReceiverMissing)));
        Ok(self.apply(results))
    }
}
