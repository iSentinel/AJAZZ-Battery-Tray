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
    shown: BTreeMap<DeviceId, Screen>,
}

/// What this program knows about one dock screen it has written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    /// This number is on the screen, in a picture of this width.
    Number(u8, Width),
    /// A picture was started but did not go through, so part of it may
    /// be on the screen.
    Unknown,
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
    /// True when no dock screen is known or suspected to show a
    /// picture of this program: every dock shows its own clock.
    pub fn is_clear(&self) -> bool {
        self.shown.is_empty()
    }

    /// The number this program put on the screen of a dock, if any.
    pub fn shown(&self, identity: DeviceId) -> Option<u8> {
        match self.shown.get(&identity) {
            Some(Screen::Number(percent, _)) => Some(*percent),
            _ => None,
        }
    }

    /// What to do with the screen of `dock` now.
    ///
    /// A picture of the other width (left from the other way of
    /// showing) is first replaced by the clock, because a narrower
    /// picture would not cover it. The new picture follows after the
    /// next reading. A screen left in an unknown state by a picture
    /// that did not go through gets its clock back when no number is
    /// wanted any more.
    fn action(&self, dock: &DockLevel, mode: ScreenMode) -> ScreenAction {
        let wanted = screen_action(mode, dock.fresh, self.shown(dock.identity));
        match self.shown.get(&dock.identity) {
            Some(Screen::Number(_, width)) if *width != width_for(mode) => {
                if mode == ScreenMode::Off {
                    wanted
                } else {
                    ScreenAction::ShowClock
                }
            }
            // A picture that did not go through is cleared as soon as
            // it is known that no number is wanted.
            Some(Screen::Unknown) if wanted == ScreenAction::Nothing => {
                if mode == ScreenMode::Off || dock.fresh.is_some() {
                    ScreenAction::ShowClock
                } else {
                    wanted
                }
            }
            _ => wanted,
        }
    }

    /// Bring every dock screen in line with `mode` after one reading.
    ///
    /// A dock that is no longer plugged in is forgotten (it shows its
    /// clock again by itself after power-on). A picture that fails,
    /// also in the middle, leaves the screen marked as unknown: the
    /// whole picture is sent again after the next reading, or the clock
    /// is brought back if no number is wanted by then.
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
                    let sent = send_charge(backend, dock.position, percent, mode, wait);
                    let screen = match sent {
                        Ok(()) => Screen::Number(percent, width_for(mode)),
                        Err(_) => Screen::Unknown,
                    };
                    self.shown.insert(dock.identity, screen);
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
