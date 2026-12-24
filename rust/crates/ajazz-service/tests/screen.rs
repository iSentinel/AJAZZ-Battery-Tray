//! Tests for keeping the dock screen in step with the charge, with a
//! fake dock that records what it is sent.

use ajazz_core::panel::{Panel, AREA};
use ajazz_core::screen::ScreenMode;
use ajazz_hid::dock_screen::ScreenOnly;
use ajazz_hid::{DeviceId, FeatureDevice, HidBackend, HidError, InterfaceInfo};
use ajazz_protocol::dock_screen::{charge_picture, picture, show_clock_request, Width};
use ajazz_service::screen::{DockLevel, ScreenKeeper};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// What the fake dock shares with the test.
#[derive(Default)]
struct Wire {
    /// Every report that reached the dock.
    sent: RefCell<Vec<Vec<u8>>>,
    /// When true, the dock does not confirm anything.
    silent: Cell<bool>,
    /// When set, sending fails once this many reports arrived.
    breaks_after: Cell<Option<usize>>,
}

/// A fake dock that confirms the last message like the real one.
struct FakeDock(Rc<Wire>);

impl FeatureDevice for FakeDock {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        let broken = |limit| self.0.sent.borrow().len() >= limit;
        if self.0.breaks_after.get().is_some_and(broken) {
            return Err(HidError::System("unplugged".into()));
        }
        self.0.sent.borrow_mut().push(report.to_vec());
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let mut reply = vec![0u8; length];
        reply[0] = report_id;
        let last = self.0.sent.borrow().last().cloned().unwrap_or_default();
        if !self.0.silent.get() && report_id == 0 {
            reply[1] = last[1];
            reply[2] = 1;
        }
        Ok(reply)
    }
}

/// Fake HID system with one dock; uses the real "screen messages only"
/// wrapper, as the real system does.
struct FakeHid(Rc<Wire>);

impl HidBackend for FakeHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        Ok(Vec::new())
    }

    fn open(&self, _position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        panic!("the screen must not use the battery device");
    }

    fn open_screen(&self, _position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        Ok(Box::new(ScreenOnly::new(FakeDock(self.0.clone()))))
    }
}

/// The dock with the given fresh charge.
fn dock(fresh: Option<u8>) -> DockLevel {
    DockLevel {
        identity: DeviceId::of(b"dock"),
        position: 0,
        fresh,
    }
}

/// One reading: update the keeper and return what was sent because of it.
fn reading(
    keeper: &mut ScreenKeeper,
    wire: &Rc<Wire>,
    fresh: Option<u8>,
    mode: ScreenMode,
) -> Vec<Vec<u8>> {
    let hid = FakeHid(wire.clone());
    keeper.update(&hid, &[dock(fresh)], mode, &|_| {});
    wire.sent.borrow_mut().drain(..).collect()
}

#[test]
fn a_low_charge_is_shown_once_and_the_clock_comes_back_after_charging() {
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    let low = ScreenMode::Low;
    assert!(reading(&mut keeper, &wire, Some(40), low).is_empty());
    let sent = reading(&mut keeper, &wire, Some(25), low);
    assert_eq!(sent, charge_picture(25, Width::Narrow).unwrap());
    assert!(reading(&mut keeper, &wire, Some(25), low).is_empty());
    // Asleep: nothing is sent and the number stays.
    assert!(reading(&mut keeper, &wire, None, low).is_empty());
    assert_eq!(keeper.shown(dock(None).identity), Some(25));
    let sent = reading(&mut keeper, &wire, Some(60), low);
    assert_eq!(sent, vec![show_clock_request()]);
    assert_eq!(keeper.shown(dock(None).identity), None);
}

#[test]
fn the_permanent_number_is_wide_and_turning_it_off_restores_the_clock() {
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    let sent = reading(&mut keeper, &wire, Some(100), ScreenMode::Always);
    assert_eq!(sent, charge_picture(100, Width::Wide).unwrap());
    let sent = reading(&mut keeper, &wire, Some(99), ScreenMode::Always);
    assert_eq!(sent, charge_picture(99, Width::Wide).unwrap());
    let sent = reading(&mut keeper, &wire, Some(99), ScreenMode::Off);
    assert_eq!(sent, vec![show_clock_request()]);
    assert!(reading(&mut keeper, &wire, Some(99), ScreenMode::Off).is_empty());
}

#[test]
fn a_dock_that_does_not_confirm_gets_no_picture_data_and_is_retried() {
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    wire.silent.set(true);
    let sent = reading(&mut keeper, &wire, Some(9), ScreenMode::Low);
    // Only the header went out; no data frame followed.
    assert_eq!(sent.len(), 1);
    assert_eq!(keeper.shown(dock(None).identity), None);
    wire.silent.set(false);
    let sent = reading(&mut keeper, &wire, Some(9), ScreenMode::Low);
    assert_eq!(sent, charge_picture(9, Width::Narrow).unwrap());
}

#[test]
fn an_unplugged_dock_is_forgotten() {
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    reading(&mut keeper, &wire, Some(9), ScreenMode::Low);
    keeper.update(&FakeHid(wire.clone()), &[], ScreenMode::Low, &|_| {});
    assert_eq!(keeper.shown(dock(None).identity), None);
    // Plugged in again: the number is sent again.
    assert_eq!(
        reading(&mut keeper, &wire, Some(9), ScreenMode::Low).len(),
        69
    );
}

#[test]
fn a_picture_that_breaks_off_in_the_middle_is_sent_again_in_full() {
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    wire.breaks_after.set(Some(5));
    let sent = reading(&mut keeper, &wire, Some(9), ScreenMode::Low);
    assert_eq!(sent.len(), 5);
    // The number does not count as shown.
    assert_eq!(keeper.shown(dock(None).identity), None);
    wire.breaks_after.set(None);
    let sent = reading(&mut keeper, &wire, Some(9), ScreenMode::Low);
    assert_eq!(sent, charge_picture(9, Width::Narrow).unwrap());
    assert_eq!(keeper.shown(dock(None).identity), Some(9));
}

#[test]
fn changing_the_way_of_showing_replaces_the_picture_of_the_other_width() {
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    let (low, always) = (ScreenMode::Low, ScreenMode::Always);
    let sent = reading(&mut keeper, &wire, Some(20), always);
    assert_eq!(sent, charge_picture(20, Width::Wide).unwrap());
    // Same number, other choice: the wide picture is cleared first ...
    let sent = reading(&mut keeper, &wire, Some(20), low);
    assert_eq!(sent, vec![show_clock_request()]);
    // ... and the narrow one follows after the next reading.
    let sent = reading(&mut keeper, &wire, Some(20), low);
    assert_eq!(sent, charge_picture(20, Width::Narrow).unwrap());
    assert!(reading(&mut keeper, &wire, Some(20), low).is_empty());
    // And back again.
    let sent = reading(&mut keeper, &wire, Some(20), always);
    assert_eq!(sent, vec![show_clock_request()]);
    let sent = reading(&mut keeper, &wire, Some(20), always);
    assert_eq!(sent, charge_picture(20, Width::Wide).unwrap());
}

#[test]
fn a_first_picture_that_broke_off_is_cleared_when_no_number_is_wanted() {
    let low = ScreenMode::Low;
    // Broke off, then the user chose "Off".
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    wire.breaks_after.set(Some(5));
    assert_eq!(reading(&mut keeper, &wire, Some(9), low).len(), 5);
    wire.breaks_after.set(None);
    let sent = reading(&mut keeper, &wire, Some(9), ScreenMode::Off);
    assert_eq!(sent, vec![show_clock_request()]);
    assert!(reading(&mut keeper, &wire, Some(9), ScreenMode::Off).is_empty());

    // Broke off, then the charge went above the low level.
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    wire.breaks_after.set(Some(5));
    assert_eq!(reading(&mut keeper, &wire, Some(9), low).len(), 5);
    wire.breaks_after.set(None);
    // Asleep: not known yet whether a number is wanted.
    assert!(reading(&mut keeper, &wire, None, low).is_empty());
    let sent = reading(&mut keeper, &wire, Some(60), low);
    assert_eq!(sent, vec![show_clock_request()]);
    assert!(reading(&mut keeper, &wire, Some(60), low).is_empty());
}

#[test]
fn a_clock_that_cannot_be_brought_back_is_not_counted_as_clear() {
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    assert!(keeper.is_clear());
    reading(&mut keeper, &wire, Some(9), ScreenMode::Low);
    assert!(!keeper.is_clear());
    // The dock does not confirm "show your clock again".
    wire.silent.set(true);
    let sent = reading(&mut keeper, &wire, Some(9), ScreenMode::Off);
    assert_eq!(sent, vec![show_clock_request()]);
    assert!(!keeper.is_clear());
    // It works at the next try.
    wire.silent.set(false);
    reading(&mut keeper, &wire, Some(9), ScreenMode::Off);
    assert!(keeper.is_clear());
}

/// One reading with the panel chosen, `seconds` after the start.
fn panel_reading(
    keeper: &mut ScreenKeeper,
    wire: &Rc<Wire>,
    fresh: Option<u8>,
    seconds: u64,
) -> Vec<Vec<u8>> {
    let hid = FakeHid(wire.clone());
    let now = Duration::from_secs(seconds);
    keeper.update_panels(
        &hid,
        &[dock(fresh)],
        now,
        &mut |_, charge| panel(charge),
        &|_| {},
    );
    wire.sent.borrow_mut().drain(..).collect()
}

/// The panel for a charge, always with the same date and load.
fn panel(charge: u8) -> Panel {
    Panel {
        date: "TH 24.12".into(),
        label: "Mouse".into(),
        charge,
        load: Some((7, 41)),
    }
}

/// The messages that put the panel for a charge on the screen.
fn panel_messages(charge: u8) -> Vec<Vec<u8>> {
    picture(AREA, &panel(charge).draw()).unwrap()
}

#[test]
fn the_panel_is_sent_for_a_new_charge_and_otherwise_every_ten_minutes() {
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    // Asleep: a picture would not be visible.
    assert!(panel_reading(&mut keeper, &wire, None, 0).is_empty());
    let sent = panel_reading(&mut keeper, &wire, Some(87), 30);
    assert_eq!(sent, panel_messages(87));
    assert!(panel_reading(&mut keeper, &wire, Some(87), 629).is_empty());
    let sent = panel_reading(&mut keeper, &wire, Some(86), 60);
    assert_eq!(sent, panel_messages(86));
    let sent = panel_reading(&mut keeper, &wire, Some(86), 660);
    assert_eq!(sent, panel_messages(86));
}

#[test]
fn a_panel_that_breaks_off_is_sent_again_in_full() {
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    wire.breaks_after.set(Some(5));
    assert_eq!(panel_reading(&mut keeper, &wire, Some(87), 0).len(), 5);
    assert!(!keeper.is_clear());
    wire.breaks_after.set(None);
    let sent = panel_reading(&mut keeper, &wire, Some(87), 30);
    assert_eq!(sent, panel_messages(87));
}

#[test]
fn leaving_the_panel_brings_the_number_or_the_clock() {
    let (wire, mut keeper) = (Rc::new(Wire::default()), ScreenKeeper::default());
    panel_reading(&mut keeper, &wire, Some(87), 0);
    let sent = reading(&mut keeper, &wire, Some(87), ScreenMode::Always);
    assert_eq!(sent, charge_picture(87, Width::Wide).unwrap());
    // From the number to the panel, then to "low": the clock is back.
    let sent = panel_reading(&mut keeper, &wire, Some(87), 60);
    assert_eq!(sent, panel_messages(87));
    let sent = reading(&mut keeper, &wire, Some(87), ScreenMode::Low);
    assert_eq!(sent, vec![show_clock_request()]);
    // Off works while the mouse is asleep, too.
    panel_reading(&mut keeper, &wire, Some(87), 90);
    let sent = reading(&mut keeper, &wire, None, ScreenMode::Off);
    assert_eq!(sent, vec![show_clock_request()]);
    assert!(keeper.is_clear());
}
