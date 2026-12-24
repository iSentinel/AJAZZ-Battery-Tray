//! Tests for the shared poller with a fake HID system.

use ajazz_core::alerts::Thresholds;
use ajazz_core::monitor::{BatteryState, Event};
use ajazz_hid::aula_l99::ReportDevice;
use ajazz_hid::{DeviceId, FeatureDevice, HidBackend, HidError, InterfaceInfo};
use ajazz_service::Service;
use std::cell::{Cell, RefCell};

/// Fake dock whose reply prefix can be changed between polls.
struct FakeDevice([u8; 8]);

impl FeatureDevice for FakeDevice {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        assert!(ajazz_protocol::apex_request::is_approved_request(report));
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let mut reply = self.0.to_vec();
        reply[0] = report_id;
        reply.resize(length, 0);
        Ok(reply)
    }
}

/// Fake L99 dongle that answers the approved query once.
struct FakeDongle(Option<u8>);

impl ReportDevice for FakeDongle {
    fn write_output(&mut self, report: &[u8]) -> Result<usize, HidError> {
        assert!(ajazz_protocol::aula_l99::is_approved_request(report));
        Ok(report.len())
    }

    fn read_input(&mut self, _: std::time::Duration) -> Result<Option<Vec<u8>>, HidError> {
        let reply = |percent| {
            let mut bytes = vec![0x20, 0x01, 0x00, percent];
            bytes.resize(32, 0);
            bytes
        };
        Ok(self.0.take().map(reply))
    }
}

/// One fake dock: a label that stands for its private system path, and
/// the start of its battery reply.
type Dock = (u8, [u8; 8]);

/// Fake HID system with identical docks plugged in (listed in the order
/// of `docks`), followed by one AULA L99 dongle when `keyboard` holds
/// its answer.
struct FakeHid {
    keyboard: Cell<Option<Option<u8>>>,
    dongle_writes: Cell<usize>,
    docks: RefCell<Vec<Dock>>,
    listing_fails: Cell<bool>,
}

impl HidBackend for FakeHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        if self.listing_fails.get() {
            return Err(HidError::System("busy".into()));
        }
        let dock = |(position, (label, _)): (usize, &Dock)| InterfaceInfo {
            position,
            identity: DeviceId::of(&[*label]),
            vendor_id: 0x3151,
            product_id: 0x5007,
            usage_page: 0xFFFF,
            usage: 0x02,
            interface_number: 2,
            product: None,
        };
        let docks = self.docks.borrow();
        let mut found: Vec<InterfaceInfo> = docks.iter().enumerate().map(dock).collect();
        if self.keyboard.get().is_some() {
            found.push(InterfaceInfo {
                position: found.len(),
                identity: DeviceId::of(b"keyboard"),
                vendor_id: 0x05AC,
                product_id: 0x024F,
                usage_page: 0xFF60,
                usage: 0x61,
                interface_number: 3,
                product: None,
            });
        }
        Ok(found)
    }

    fn open_reports(&self, _position: usize) -> Result<Box<dyn ReportDevice>, HidError> {
        self.dongle_writes.set(self.dongle_writes.get() + 1);
        Ok(Box::new(FakeDongle(self.keyboard.get().flatten())))
    }

    fn open(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        Ok(Box::new(FakeDevice(self.docks.borrow()[position].1)))
    }
}

const AWAKE_60: [u8; 8] = [0, 0, 0, 60, 1, 0, 1, 2];
const ASLEEP_58: [u8; 8] = [0, 0, 0, 58, 1, 1, 1, 2];

/// Reply start of an awake mouse with the given charge.
fn awake(percent: u8) -> [u8; 8] {
    [0, 0, 0, percent, 1, 0, 1, 2]
}

impl FakeHid {
    /// Plug in exactly these docks, in this listing order.
    fn plug(&self, docks: &[Dock]) {
        *self.docks.borrow_mut() = docks.to_vec();
    }
}

/// A fake system with the given number of docks, all awake at 60 %.
fn system(docks: u8) -> FakeHid {
    FakeHid {
        docks: RefCell::new((0..docks).map(|label| (label, AWAKE_60)).collect()),
        listing_fails: Cell::new(false),
        keyboard: Cell::new(None),
        dongle_writes: Cell::new(0),
    }
}

#[test]
fn two_identical_docks_get_separate_stable_names() {
    let hid = system(2);
    let mut service = Service::new();
    let updates = service.poll(&hid, &|_| {}).unwrap();
    let names: Vec<&str> = updates.iter().map(|update| update.name.as_str()).collect();
    assert_eq!(
        names,
        ["2.4 GHz dock 3151:5007 #1", "2.4 GHz dock 3151:5007 #2"]
    );
    let fresh = BatteryState::Fresh { percent: 60 };
    assert!(service.states().iter().all(|(_, state)| *state == fresh));
}

#[test]
fn sleep_keeps_the_value_as_last_known() {
    let hid = system(1);
    let mut service = Service::new();
    service.poll(&hid, &|_| {}).unwrap();
    hid.plug(&[(0, ASLEEP_58)]);
    let updates = service.poll(&hid, &|_| {}).unwrap();
    let cached = BatteryState::Cached { percent: 58 };
    assert_eq!(updates[0].events, vec![Event::StateChanged(cached)]);
    assert_eq!(service.states()[0].1, cached);
}

#[test]
fn failed_listing_is_an_error_and_never_an_unplug() {
    let hid = system(1);
    let mut service = Service::new();
    service.poll(&hid, &|_| {}).unwrap();
    hid.listing_fails.set(true);
    for _ in 0..3 {
        assert!(service.poll(&hid, &|_| {}).is_err());
    }
    assert_eq!(service.states()[0].1, BatteryState::Fresh { percent: 60 });
}

#[test]
fn unplugged_dock_is_confirmed_by_the_second_poll() {
    let hid = system(1);
    let mut service = Service::new();
    service.poll(&hid, &|_| {}).unwrap();
    hid.plug(&[]);
    assert!(service.poll(&hid, &|_| {}).unwrap()[0].events.is_empty());
    let events = &service.poll(&hid, &|_| {}).unwrap()[0].events;
    assert!(events.contains(&Event::ReceiverDisconnected));
    assert_eq!(service.states()[0].1, BatteryState::Disconnected);
}

#[test]
fn keyboard_is_polled_only_after_it_is_turned_on() {
    let hid = system(1);
    hid.keyboard.set(Some(Some(57)));
    let mut service = Service::new();
    service.poll(&hid, &|_| {}).unwrap();
    assert_eq!((service.states().len(), hid.dongle_writes.get()), (1, 0));

    service.set_aula_l99(true);
    service.poll(&hid, &|_| {}).unwrap();
    let states = service.states();
    assert_eq!(states[1].0, "AULA L99 dongle 05AC:024F #1");
    assert_eq!(states[1].1, BatteryState::Fresh { percent: 57 });
}

#[test]
fn sleeping_keyboard_keeps_its_value_and_turning_off_forgets_it() {
    let hid = system(0);
    hid.keyboard.set(Some(Some(57)));
    let mut service = Service::new();
    service.set_aula_l99(true);
    service.poll(&hid, &|_| {}).unwrap();
    hid.keyboard.set(Some(None));
    service.poll(&hid, &|_| {}).unwrap();
    assert_eq!(service.states()[0].1, BatteryState::Cached { percent: 57 });

    service.set_aula_l99(false);
    let updates = service.poll(&hid, &|_| {}).unwrap();
    assert!(updates.is_empty() && service.states().is_empty());
}

/// Dock A at 80 % and dock B at 20 %, each polled once. B has already
/// raised its low battery alerts.
fn two_docks() -> (FakeHid, Service) {
    let hid = system(0);
    hid.plug(&[(b'A', awake(80)), (b'B', awake(20))]);
    let mut service = Service::new();
    service.poll(&hid, &|_| {}).unwrap();
    (hid, service)
}

/// The update for the device with this name ending, such as `#2`.
fn update_of<'a>(updates: &'a [ajazz_service::DeviceUpdate], end: &str) -> &'a [Event] {
    let found = updates.iter().find(|update| update.name.ends_with(end));
    &found
        .unwrap_or_else(|| panic!("no update for {end}"))
        .events
}

#[test]
fn another_listing_order_changes_nothing() {
    let (hid, mut service) = two_docks();
    let before = service.states();
    hid.plug(&[(b'B', awake(20)), (b'A', awake(80))]);
    let updates = service.poll(&hid, &|_| {}).unwrap();
    assert!(updates.iter().all(|update| update.events.is_empty()));
    assert_eq!(service.states(), before);
    assert_eq!(before[0].1, BatteryState::Fresh { percent: 80 });
    assert_eq!(before[1].1, BatteryState::Fresh { percent: 20 });
}

#[test]
fn unplugging_the_first_dock_leaves_the_second_untouched() {
    let (hid, mut service) = two_docks();
    hid.plug(&[(b'B', awake(20))]);
    service.poll(&hid, &|_| {}).unwrap();
    let updates = service.poll(&hid, &|_| {}).unwrap();
    // B keeps its name, value and alert history: no new low alert.
    assert!(update_of(&updates, "#2").is_empty());
    assert_eq!(update_of(&updates, "#1").len(), 2);
    assert!(update_of(&updates, "#1").contains(&Event::ReceiverDisconnected));
    let states = service.states();
    assert_eq!(states[0].1, BatteryState::Disconnected);
    assert_eq!(states[1].1, BatteryState::Fresh { percent: 20 });
}

#[test]
fn a_replacement_of_the_same_model_starts_from_nothing() {
    let (hid, mut service) = two_docks();
    // B is swapped for another dock C of the same model, asleep.
    let asleep_without_value = [0, 0, 0, 0, 1, 1, 1, 2];
    hid.plug(&[(b'A', awake(80)), (b'C', asleep_without_value)]);
    service.poll(&hid, &|_| {}).unwrap();
    let names: Vec<String> = service.states().into_iter().map(|state| state.0).collect();
    assert!(names[2].ends_with("#3"), "{names:?}");
    // C shows nothing of B, and B is reported as unplugged.
    assert_eq!(service.states()[2].1, BatteryState::Unknown);
    let updates = service.poll(&hid, &|_| {}).unwrap();
    assert!(update_of(&updates, "#2").contains(&Event::ReceiverDisconnected));
    assert_eq!(service.states()[2].1, BatteryState::Unknown);
}

#[test]
fn a_new_dock_takes_the_number_of_a_confirmed_unplugged_one_only() {
    let (hid, mut service) = two_docks();
    hid.plug(&[(b'A', awake(80))]);
    service.poll(&hid, &|_| {}).unwrap();
    service.poll(&hid, &|_| {}).unwrap();
    // B is confirmed unplugged; C arrives with 15 % and alerts itself.
    hid.plug(&[(b'A', awake(80)), (b'C', awake(15))]);
    let updates = service.poll(&hid, &|_| {}).unwrap();
    assert_eq!(service.states().len(), 2);
    let fresh = Event::StateChanged(BatteryState::Fresh { percent: 15 });
    assert_eq!(update_of(&updates, "#2")[0], fresh);
    assert_eq!(update_of(&updates, "#2").len(), 2);
}

#[test]
fn only_the_chosen_levels_raise_an_alert() {
    let hid = system(0);
    hid.plug(&[(b'A', awake(20))]);
    let mut service = Service::new();
    let none = Thresholds::default().with(50, false).with(25, false);
    service.set_thresholds(none);
    // 20 % is below 50 and 25, but only the 10 % level is on.
    let updates = service.poll(&hid, &|_| {}).unwrap();
    assert_eq!(updates[0].events.len(), 1);
    hid.plug(&[(b'A', awake(9))]);
    let updates = service.poll(&hid, &|_| {}).unwrap();
    assert!(updates[0].events.contains(&Event::LowBattery { below: 10 }));
}

#[test]
fn a_device_with_its_own_levels_ignores_the_levels_for_all() {
    let (hid, mut service) = two_docks();
    let first = service.states()[0].0.clone();
    // The first dock is told to stay silent; the second follows the rest.
    let silent = Thresholds::default()
        .with(50, false)
        .with(25, false)
        .with(10, false);
    service.set_device_thresholds([(first, silent)].into());
    hid.plug(&[(b'A', awake(9)), (b'B', awake(9))]);
    let updates = service.poll(&hid, &|_| {}).unwrap();
    let low = Event::LowBattery { below: 10 };
    assert!(!update_of(&updates, "#1").contains(&low));
    assert!(update_of(&updates, "#2").contains(&low));
    // Taking the own levels away brings the alert back for the first.
    service.set_device_thresholds(Default::default());
    let updates = service.poll(&hid, &|_| {}).unwrap();
    assert!(update_of(&updates, "#1").contains(&low));
}

#[test]
fn a_device_with_its_own_interval_rests_between_its_readings() {
    let (hid, mut service) = two_docks();
    let seconds = std::time::Duration::from_secs;
    let first = service.states()[0].0.clone();
    service.set_device_intervals([(first.clone(), seconds(120))].into());
    // The first reading with a clock reads both docks.
    service.poll_at(&hid, &|_| {}, seconds(1000)).unwrap();
    assert!(service.rested().is_empty());
    hid.plug(&[(b'A', awake(70)), (b'B', awake(15))]);
    // 30 seconds later the first dock rests and keeps its state.
    let updates = service.poll_at(&hid, &|_| {}, seconds(1030)).unwrap();
    assert_eq!(service.rested(), vec![first]);
    assert!(updates.iter().all(|update| update.name.ends_with("#2")));
    let percents = |service: &Service| -> Vec<BatteryState> {
        service
            .states()
            .into_iter()
            .map(|(_, state)| state)
            .collect()
    };
    let (old, new) = (
        BatteryState::Fresh { percent: 80 },
        BatteryState::Fresh { percent: 15 },
    );
    assert_eq!(percents(&service), vec![old, new]);
    // Just before two minutes it still rests; at two minutes it is read.
    service.poll_at(&hid, &|_| {}, seconds(1119)).unwrap();
    assert_eq!(service.rested().len(), 1);
    service.poll_at(&hid, &|_| {}, seconds(1120)).unwrap();
    assert!(service.rested().is_empty());
    assert_eq!(percents(&service)[0], BatteryState::Fresh { percent: 70 });
}

#[test]
fn a_resting_device_that_is_unplugged_is_still_noticed() {
    let (hid, mut service) = two_docks();
    let seconds = std::time::Duration::from_secs;
    let first = service.states()[0].0.clone();
    service.set_device_intervals([(first, seconds(3600))].into());
    service.poll_at(&hid, &|_| {}, seconds(0)).unwrap();
    hid.plug(&[(b'B', awake(20))]);
    service.poll_at(&hid, &|_| {}, seconds(30)).unwrap();
    service.poll_at(&hid, &|_| {}, seconds(60)).unwrap();
    assert!(service.rested().is_empty());
    assert_eq!(service.states()[0].1, BatteryState::Disconnected);
}

#[test]
fn without_a_clock_every_device_is_read_every_time() {
    let (hid, mut service) = two_docks();
    let first = service.states()[0].0.clone();
    let hour = std::time::Duration::from_secs(3600);
    service.set_device_intervals([(first, hour)].into());
    hid.plug(&[(b'A', awake(70)), (b'B', awake(20))]);
    service.poll(&hid, &|_| {}).unwrap();
    service.poll(&hid, &|_| {}).unwrap();
    assert!(service.rested().is_empty());
    assert_eq!(service.states()[0].1, BatteryState::Fresh { percent: 70 });
}

#[test]
fn a_reading_without_a_clock_after_one_with_a_clock_reads_everything() {
    let (hid, mut service) = two_docks();
    let seconds = std::time::Duration::from_secs;
    let first = service.states()[0].0.clone();
    service.set_device_intervals([(first, seconds(3600))].into());
    service.poll_at(&hid, &|_| {}, seconds(100)).unwrap();
    service.poll_at(&hid, &|_| {}, seconds(130)).unwrap();
    assert_eq!(service.rested().len(), 1);
    // The old time is forgotten: a plain reading reads both docks,
    // every time.
    for percent in [70, 60] {
        hid.plug(&[(b'A', awake(percent)), (b'B', awake(20))]);
        service.poll(&hid, &|_| {}).unwrap();
        assert!(service.rested().is_empty());
        assert_eq!(service.states()[0].1, BatteryState::Fresh { percent });
    }
    // With a clock again the first dock is read once and then rests.
    service.poll_at(&hid, &|_| {}, seconds(200)).unwrap();
    assert!(service.rested().is_empty());
    service.poll_at(&hid, &|_| {}, seconds(230)).unwrap();
    assert_eq!(service.rested().len(), 1);
}

#[test]
fn docks_with_a_screen_clock_are_counted() {
    let hid = system(2);
    hid.keyboard.set(Some(Some(57)));
    let mut service = Service::new();
    assert_eq!(service.dock_levels().len(), 0);
    service.poll(&hid, &|_| {}).unwrap();
    assert_eq!(service.dock_levels().len(), 2);
    hid.plug(&[]);
    service.poll(&hid, &|_| {}).unwrap();
    assert_eq!(service.dock_levels().len(), 0);
}
