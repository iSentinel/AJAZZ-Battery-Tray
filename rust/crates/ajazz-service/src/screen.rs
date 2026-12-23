//! Keeps the dock screens in step with the mouse charge.

use ajazz_core::screen::{screen_action, ScreenAction, ScreenMode};
use ajazz_hid::dock_screen::{show_clock, show_picture};
use ajazz_hid::{DeviceId, HidBackend, HidError};
use ajazz_protocol::dock_screen::{charge_picture, Width};
use std::collections::BTreeMap;
use std::time::Duration;

/// One plugged-in dock after a battery reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DockLevel {
    /// Which dock this is.
    pub identity: DeviceId,
    /// Its position in the latest device listing.
    pub position: usize,
    /// The charge just read from an awake mouse, if any.
    pub fresh: Option<u8>,
}

/// Remembers what this program put on each dock screen.
#[derive(Debug, Default)]
pub struct ScreenKeeper {
    shown: BTreeMap<DeviceId, u8>,
}

/// Put `percent` on the screen of the dock at `position`.
fn send_charge(
    backend: &dyn HidBackend,
    position: usize,
    percent: u8,
    mode: ScreenMode,
    wait: &dyn Fn(Duration),
) -> Result<(), HidError> {
    // The low charge picture is the narrow one of the Linux app; the
    // permanent one is wider so that "100%" fits.
    let width = match mode {
        ScreenMode::Always => Width::Wide,
        _ => Width::Narrow,
    };
    let messages = charge_picture(percent, width).ok_or(HidError::NotApproved)?;
    let mut device = backend.open_screen(position)?;
    show_picture(device.as_mut(), &messages, wait)
}

impl ScreenKeeper {
    /// The number this program put on the screen of a dock, if any.
    pub fn shown(&self, identity: DeviceId) -> Option<u8> {
        self.shown.get(&identity).copied()
    }

    /// Bring every dock screen in line with `mode` after one reading.
    ///
    /// A dock that is no longer plugged in is forgotten (it shows its
    /// clock again by itself after power-on). A message that fails
    /// changes nothing here, so it is tried again after the next
    /// reading.
    pub fn update(
        &mut self,
        backend: &dyn HidBackend,
        docks: &[DockLevel],
        mode: ScreenMode,
        wait: &dyn Fn(Duration),
    ) {
        let present = |identity: &DeviceId| docks.iter().any(|dock| dock.identity == *identity);
        self.shown.retain(|identity, _| present(identity));
        for dock in docks {
            match screen_action(mode, dock.fresh, self.shown(dock.identity)) {
                ScreenAction::Nothing => {}
                ScreenAction::Show(percent) => {
                    if send_charge(backend, dock.position, percent, mode, wait).is_ok() {
                        self.shown.insert(dock.identity, percent);
                    }
                }
                ScreenAction::ShowClock => {
                    let opened = backend.open_screen(dock.position);
                    if opened.is_ok_and(|mut device| show_clock(device.as_mut(), wait).is_ok()) {
                        self.shown.remove(&dock.identity);
                    }
                }
            }
        }
    }
}
