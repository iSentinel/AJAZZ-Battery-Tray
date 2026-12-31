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
//! `ajazz-hid`), and, after [`Service::set_ask_models`], the question
//! which mouse is behind a dock. Names contain no serial number and no device path.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod clock;
pub mod load;
mod model;
pub mod screen;

use ajazz_core::alerts::Thresholds;
use ajazz_core::monitor::{BatteryState, Event, Monitor, PollResult};
use ajazz_hid::aula_l99;
use ajazz_hid::dock_clock;
use ajazz_hid::mouse_model::query_model;
use ajazz_hid::{
    query_battery, trusted_reading, DeviceId, HidBackend, HidError, InterfaceInfo, ReadOutcome,
};
use ajazz_protocol::Rejection;
use model::MouseModel;
use screen::DockLevel;
use std::collections::{BTreeMap, BTreeSet};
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
    /// When the device was last read, on the clock of `Service::now`.
    last_read: Option<Duration>,
    /// Which mouse is behind this dock, as far as it is known.
    model: MouseModel,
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
    /// Whether mice are asked for their model.
    ask_models: bool,
    docks: Vec<DockLevel>,
    /// Reading intervals of single devices, by device name.
    own_intervals: BTreeMap<String, Duration>,
    /// The time of the poll that is running, counted from any fixed
    /// moment; `None` when the caller gave none.
    now: Option<Duration>,
    /// The devices the latest poll left alone because of their interval.
    rested: BTreeSet<DeviceId>,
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

    /// Give single devices their own reading interval, by device name.
    /// Such a device is read only when at least that much time passed
    /// since it was last read; in the polls between it keeps its state.
    /// This works only for polls made with [`Service::poll_at`].
    pub fn set_device_intervals(&mut self, own: BTreeMap<String, Duration>) {
        self.own_intervals = own;
    }

    /// The names of the devices the latest poll left alone because of
    /// their own interval. Their value was not measured by that poll.
    pub fn rested(&self) -> Vec<String> {
        let names = self.rested.iter().filter_map(|id| self.devices.get(id));
        names.map(Tracked::name).collect()
    }

    /// Turn polling of the AULA L99 keyboard dongle on or off. Turning
    /// it off forgets the keyboard, so it is not reported as unplugged.
    pub fn set_aula_l99(&mut self, enabled: bool) {
        self.aula_l99 = enabled;
        if !enabled {
            self.devices.retain(|_, device| device.kind != AULA_KIND);
        }
    }

    /// Choose whether a mouse behind a dock is asked for its model. It
    /// is off at first, so that only battery requests are sent.
    pub fn set_ask_models(&mut self, enabled: bool) {
        self.ask_models = enabled;
    }

    /// The mouse models known so far, by device name. The model is not a
    /// part of the device name, because settings and history files
    /// belong to that name.
    pub fn models(&self) -> BTreeMap<String, String> {
        let known = |device: &Tracked| Some((device.name(), device.model.name()?.to_owned()));
        self.devices.values().filter_map(known).collect()
    }

    /// The model of the mouse behind one dock, if the mouse has told it.
    pub fn model_of(&self, dock: DeviceId) -> Option<&str> {
        self.devices.get(&dock)?.model.name()
    }

    /// Let the reading `result` of a dock decide whether its mouse is
    /// asked for the model now (see [`MouseModel`]).
    fn learn_model(
        &mut self,
        backend: &dyn HidBackend,
        info: &InterfaceInfo,
        wait: &dyn Fn(Duration),
        result: PollResult,
    ) {
        let ask = || {
            let mut opened = backend.open_model(info.position).ok()?;
            query_model(opened.as_mut(), wait).ok().flatten()
        };
        if let Some(device) = self.devices.get_mut(&info.identity) {
            device.model.after_reading(result, ask);
        }
    }

    /// The name of one device, if it is being tracked.
    pub fn name_of(&self, device: DeviceId) -> Option<String> {
        self.devices.get(&device).map(Tracked::name)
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
            last_read: None,
            model: MouseModel::default(),
        };
        self.devices.insert(identity, device);
    }

    /// Give every battery interface that is plugged in now its name,
    /// without reading it. So choices that belong to a name can be made
    /// before the first reading, which may already raise an alert.
    pub fn find_devices(&mut self, backend: &dyn HidBackend) -> Result<(), HidError> {
        for info in backend.interfaces()? {
            if info.is_battery_endpoint() {
                self.track(info.identity, apex_kind(&info));
            } else if self.aula_l99 && aula_l99::is_battery_endpoint(&info) {
                self.track(info.identity, AULA_KIND.to_owned());
            }
        }
        Ok(())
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

    /// True when the device has its own interval and was read less than
    /// that long ago, so it is left alone this time.
    fn rests(&self, identity: DeviceId) -> bool {
        let (Some(now), Some(device)) = (self.now, self.devices.get(&identity)) else {
            return false;
        };
        let since_read = device.last_read.and_then(|read| now.checked_sub(read));
        let interval = self.own_intervals.get(&device.name());
        since_read
            .zip(interval)
            .is_some_and(|(age, interval)| age < *interval)
    }

    /// Note that the device was read at the current time.
    fn mark_read(&mut self, identity: DeviceId) {
        if let Some(device) = self.devices.get_mut(&identity) {
            device.last_read = self.now;
        }
    }

    /// Poll one dock or cabled mouse, unless it rests. `None` means it
    /// rested: its state stays as it is.
    fn poll_apex(
        &mut self,
        backend: &dyn HidBackend,
        info: &InterfaceInfo,
        wait: &dyn Fn(Duration),
    ) -> Option<PollResult> {
        self.track(info.identity, apex_kind(info));
        let rests = self.rests(info.identity);
        // A resting dock is still plugged in; it just has no new value.
        let result = if rests {
            PollResult::NoValue
        } else {
            self.mark_read(info.identity);
            poll_endpoint(backend, info, wait)
        };
        if dock_clock::is_clock_endpoint(info) {
            self.docks.push(dock_level(info, result));
            if self.ask_models && !rests {
                self.learn_model(backend, info, wait, result);
            }
        }
        (!rests).then_some(result)
    }

    /// Poll one AULA L99 dongle, unless it rests (`None`).
    fn poll_aula(&mut self, backend: &dyn HidBackend, info: &InterfaceInfo) -> Option<PollResult> {
        self.track(info.identity, AULA_KIND.to_owned());
        if self.rests(info.identity) {
            return None;
        }
        self.mark_read(info.identity);
        Some(poll_dongle(backend, info))
    }

    /// Keep the outcome for one device: its result, or the note that
    /// it rested.
    fn keep(
        &mut self,
        identity: DeviceId,
        result: Option<PollResult>,
        results: &mut Vec<(DeviceId, PollResult)>,
    ) {
        match result {
            Some(result) => results.push((identity, result)),
            None => {
                self.rested.insert(identity);
            }
        }
    }

    /// Poll every listed battery interface once, in listing order.
    /// Devices that rest get no result and are remembered as rested.
    fn poll_listed(
        &mut self,
        backend: &dyn HidBackend,
        interfaces: &[InterfaceInfo],
        wait: &dyn Fn(Duration),
    ) -> Vec<(DeviceId, PollResult)> {
        let mut results = Vec::new();
        self.docks.clear();
        self.rested.clear();
        for info in interfaces.iter().filter(|info| info.is_battery_endpoint()) {
            let result = self.poll_apex(backend, info, wait);
            self.keep(info.identity, result, &mut results);
        }
        let is_dongle = |info: &&InterfaceInfo| aula_l99::is_battery_endpoint(info);
        for info in interfaces.iter().filter(is_dongle) {
            if self.aula_l99 {
                let result = self.poll_aula(backend, info);
                self.keep(info.identity, result, &mut results);
            }
        }
        results
    }

    /// Like [`Service::poll`], at the time `now` (counted from any
    /// fixed moment, for example the start of the program). The time is
    /// what makes the devices' own reading intervals work.
    pub fn poll_at(
        &mut self,
        backend: &dyn HidBackend,
        wait: &dyn Fn(Duration),
        now: Duration,
    ) -> Result<Vec<DeviceUpdate>, HidError> {
        self.now = Some(now);
        self.poll_once(backend, wait)
    }

    /// Read every battery interface once and return what changed.
    ///
    /// A device seen before but absent now counts as a missing receiver
    /// (confirmed after two polls). When the device list itself cannot be
    /// read, the error is returned and no device is treated as unplugged.
    ///
    /// This reading has no time, so every device is read, also one with
    /// its own interval, even after earlier calls of [`Service::poll_at`].
    pub fn poll(
        &mut self,
        backend: &dyn HidBackend,
        wait: &dyn Fn(Duration),
    ) -> Result<Vec<DeviceUpdate>, HidError> {
        self.now = None;
        self.poll_once(backend, wait)
    }

    /// One reading at the time kept in `self.now`; shared by
    /// [`Service::poll`] and [`Service::poll_at`].
    fn poll_once(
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
        let was_read = |id: &DeviceId| results.iter().any(|(polled, _)| polled == id);
        let is_missing = |id: &DeviceId| !was_read(id) && !self.rested.contains(id);
        let missing: Vec<DeviceId> = known.into_iter().filter(is_missing).collect();
        for id in &missing {
            // Another mouse may come back with the dock: ask it again.
            if let Some(device) = self.devices.get_mut(id) {
                device.model = MouseModel::default();
            }
        }
        let missing = missing.into_iter();
        results.extend(missing.map(|id| (id, PollResult::ReceiverMissing)));
        Ok(self.apply(results))
    }
}
