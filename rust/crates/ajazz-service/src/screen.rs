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
    /// The number and the width of the picture on each dock screen.
    shown: BTreeMap<DeviceId, (u8, Width)>,
}

/// The picture width that goes with a choice of the user.
fn width_for(mode: ScreenMode) -> Width {
    // The low charge picture is the narrow one of the Linux app; the
    // permanent one is wider so that "100%" fits.
    match mode {
        ScreenMode::Always => Width::Wide,
        _ => Width::Narrow,
    }
}

/// Put `percent` on the screen of the dock at `position`.
fn send_charge(
    backend: &dyn HidBackend,
    position: usize,
    percent: u8,
    mode: ScreenMode,
    wait: &dyn Fn(Duration),
) -> Result<(), HidError> {
    let messages = charge_picture(percent, width_for(mode)).ok_or(HidError::NotApproved)?;
    let mut device = backend.open_screen(position)?;
    show_picture(device.as_mut(), &messages, wait)
}

impl ScreenKeeper {
    /// The number this program put on the screen of a dock, if any.
    pub fn shown(&self, identity: DeviceId) -> Option<u8> {
        self.shown.get(&identity).map(|(percent, _)| *percent)
    }

    /// What to do with the screen of `dock` now.
    ///
    /// A picture of the other width (left from the other way of
    /// showing) is first replaced by the clock, because a narrower
    /// picture would not cover it. The new picture follows after the
    /// next reading.
    fn action(&self, dock: &DockLevel, mode: ScreenMode) -> ScreenAction {
        let shown = self.shown.get(&dock.identity);
        let other_width = shown.is_some_and(|(_, width)| *width != width_for(mode));
        if other_width && mode != ScreenMode::Off {
            return ScreenAction::ShowClock;
        }
        screen_action(mode, dock.fresh, self.shown(dock.identity))
    }

    /// Bring every dock screen in line with `mode` after one reading.
    ///
    /// A dock that is no longer plugged in is forgotten (it shows its
    /// clock again by itself after power-on). A message that fails,
    /// also in the middle of a picture, changes nothing here, so the
    /// whole picture is sent again after the next reading.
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
            match self.action(dock, mode) {
                ScreenAction::Nothing => {}
                ScreenAction::Show(percent) => {
                    if send_charge(backend, dock.position, percent, mode, wait).is_ok() {
                        self.shown.insert(dock.identity, (percent, width_for(mode)));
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
