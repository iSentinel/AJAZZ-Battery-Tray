//! Keeps the dock screens in step with the mouse charge.

use ajazz_core::panel::{Panel, AREA};
use ajazz_core::screen::{panel_is_due, screen_action, ScreenAction, ScreenMode};
use ajazz_hid::dock_screen::{show_clock, show_picture};
use ajazz_hid::{DeviceId, HidBackend, HidError};
use ajazz_protocol::dock_screen::{charge_picture, picture, Width};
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
    /// The panel with this charge is on the screen, sent at this time.
    Panel(u8, Duration),
    /// A picture was started but did not go through, so part of it may
    /// be on the screen.
    Unknown,
}

/// The picture width that goes with a choice of the user.
fn width_for(mode: ScreenMode) -> Width {
    // The low charge picture is the narrow one of the Linux app; the
    // permanent one is wider so that "100%" fits.
    match mode {
        ScreenMode::Always | ScreenMode::Panel => Width::Wide,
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

/// Put `panel` on the screen of the dock at `position`.
fn send_panel(
    backend: &dyn HidBackend,
    position: usize,
    panel: &Panel,
    wait: &dyn Fn(Duration),
) -> Result<(), HidError> {
    let messages = picture(AREA, &panel.draw()).ok_or(HidError::NotApproved)?;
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
            // A panel, or a picture that did not go through, is cleared
            // as soon as it is known that no number is wanted.
            Some(Screen::Unknown | Screen::Panel(..)) if wanted == ScreenAction::Nothing => {
                if mode == ScreenMode::Off || dock.fresh.is_some() {
                    ScreenAction::ShowClock
                } else {
                    wanted
                }
            }
            _ => wanted,
        }
    }

    /// Forget the docks that are no longer plugged in.
    fn forget_unplugged(&mut self, docks: &[DockLevel]) {
        let present = |identity: &DeviceId| docks.iter().any(|dock| dock.identity == *identity);
        self.shown.retain(|identity, _| present(identity));
    }

    /// Put the panel on every dock screen that needs a new one.
    ///
    /// `now` is a steady time that only grows. `panel_for` makes the
    /// panel for a dock and its charge; it is called only when a panel is sent. A dock
    /// without a fresh charge is left alone, because it shows a picture
    /// only while its mouse is awake.
    pub fn update_panels(
        &mut self,
        backend: &dyn HidBackend,
        docks: &[DockLevel],
        now: Duration,
        panel_for: &mut dyn FnMut(DeviceId, u8) -> Panel,
        wait: &dyn Fn(Duration),
    ) {
        self.forget_unplugged(docks);
        for dock in docks {
            let shown = match self.shown.get(&dock.identity) {
                Some(Screen::Panel(charge, sent)) => Some((*charge, now.saturating_sub(*sent))),
                _ => None,
            };
            let Some(charge) = dock.fresh.filter(|charge| panel_is_due(*charge, shown)) else {
                continue;
            };
            let sent = send_panel(
                backend,
                dock.position,
                &panel_for(dock.identity, charge),
                wait,
            );
            let screen = match sent {
                Ok(()) => Screen::Panel(charge, now),
                Err(_) => Screen::Unknown,
            };
            self.shown.insert(dock.identity, screen);
        }
    }

    /// Bring every dock screen in line with `mode` after one reading.
    /// [`ScreenMode::Panel`] is the task of [`Self::update_panels`]; here
    /// it is taken as [`ScreenMode::Always`].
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
        self.forget_unplugged(docks);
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
