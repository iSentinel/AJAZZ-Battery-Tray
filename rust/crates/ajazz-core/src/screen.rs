//! When the dock screen shows the mouse charge instead of its clock.

use std::time::Duration;

/// Charge (percent) at and below which the number is shown in
/// [`ScreenMode::Low`].
pub const LOW_CHARGE: u8 = 25;

/// What the user chose for the dock screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenMode {
    /// Never touch the dock screen.
    #[default]
    Off,
    /// Show the charge only while it is 25 % or lower.
    Low,
    /// Show the charge all the time.
    Always,
    /// Show the panel (see [`crate::panel`]) all the time.
    Panel,
}

/// Shortest time between two panels that differ only in the date or the
/// load of the computer. The dock seems to keep a picture in permanent
/// memory, so it is not written more often than useful.
pub const PANEL_REFRESH: Duration = Duration::from_secs(600);

/// True when a new panel must be sent. `charge` is the fresh charge;
/// `shown` is the charge on the panel now on the screen and its age, or
/// `None` when the dock shows something else.
pub fn panel_is_due(charge: u8, shown: Option<(u8, Duration)>) -> bool {
    shown.is_none_or(|(old, age)| old != charge || age >= PANEL_REFRESH)
}

/// What to do with one dock screen after a battery reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenAction {
    /// Leave the screen as it is.
    Nothing,
    /// Put this charge (percent) on the screen.
    Show(u8),
    /// Bring back the dock's own date and time.
    ShowClock,
}

/// Decide what to do with a dock screen.
///
/// `fresh` is the charge just read from an awake mouse, or `None` when
/// there is no fresh value (mouse asleep, no answer); then nothing is
/// sent, because only a fresh value may be shown. `shown` is the number
/// this program put on the screen, or `None` when the dock shows its
/// clock. The same number is never sent twice: every new picture makes
/// the dock show a progress bar.
pub fn screen_action(mode: ScreenMode, fresh: Option<u8>, shown: Option<u8>) -> ScreenAction {
    let wanted = match (mode, fresh) {
        (ScreenMode::Off, _) => None,
        (_, None) => return ScreenAction::Nothing,
        (ScreenMode::Low, Some(percent)) => (percent <= LOW_CHARGE).then_some(percent),
        (ScreenMode::Always | ScreenMode::Panel, Some(percent)) => Some(percent),
    };
    match (wanted, shown) {
        (Some(percent), shown) if shown != Some(percent) => ScreenAction::Show(percent),
        (None, Some(_)) => ScreenAction::ShowClock,
        _ => ScreenAction::Nothing,
    }
}
