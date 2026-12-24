//! What the user can ask for, in the icon menu or in the window. Each
//! line and button has an id; [`choice_of`] says what it means.

use ajazz_core::screen::ScreenMode;
use ajazz_tray::icon::IconColor;
use ajazz_tray::own_choice::OwnChoice;
use ajazz_tray::settings::{Settings, SCREEN_MODES};
use ajazz_tray::texts::Language;

pub(crate) const REFRESH_ID: &str = "refresh";
pub(crate) const QUIT_ID: &str = "quit";
pub(crate) const WINDOW_ID: &str = "open-window";
pub(crate) const CHART_ID: &str = "battery-chart";
pub(crate) const HISTORY_ID: &str = "open-history";
pub(crate) const REPORT_ID: &str = "diagnostic-report";
pub(crate) const NAMES_ID: &str = "device-names";
pub(crate) const API_ID: &str = "local-api";
pub(crate) const COPY_ID: &str = "save-copy";
pub(crate) const RESTORE_ID: &str = "restore-copy";
pub(crate) const UNPLUG_ID: &str = "unplug-alert";
pub(crate) const KEEP_HISTORY_ID: &str = "keep-history";
pub(crate) const DEVICE_ICONS_ID: &str = "device-icons";
pub(crate) const DAILY_ID: &str = "daily-updates";
pub(crate) const UPDATE_ID: &str = "check-updates";
pub(crate) const KEYBOARD_ID: &str = "aula-l99";
pub(crate) const BLUETOOTH_ID: &str = "bluetooth";
pub(crate) const CLOCK_NOW_ID: &str = "dock-clock-now";
pub(crate) const CLOCK_AUTO_ID: &str = "dock-clock-auto";
pub(crate) const STARTUP_ID: &str = "start-with-windows";
/// Start of the id of each "read every N seconds" choice.
pub(crate) const INTERVAL_ID_PREFIX: &str = "interval-";
/// Start of the id of each language choice (`language-auto`, `language-ru`).
pub(crate) const LANGUAGE_ID_PREFIX: &str = "language-";
/// Start of the id of each notification level switch (`alert-25`).
pub(crate) const ALERT_ID_PREFIX: &str = "alert-";
/// Start of the id of each dock screen choice (`dock-screen-low`).
pub(crate) const SCREEN_ID_PREFIX: &str = "dock-screen-";
/// Start of the id of each icon color choice (`icon-color-blue`).
pub(crate) const COLOR_ID_PREFIX: &str = "icon-color-";
/// Language choice "same as the system".
pub(crate) const AUTOMATIC: &str = "auto";

/// Finds one on/off choice in the settings.
type Switch = fn(&mut Settings) -> &mut bool;

/// What a click on a line or a button asks for.
pub(crate) enum Choice {
    /// Read the battery now.
    Refresh,
    /// Close the program.
    Quit,
    /// Open the program window, or bring it to the front.
    OpenWindow,
    /// Open the page with the battery chart.
    ShowChart,
    /// Open the folder with the battery history files.
    OpenHistory,
    /// Save the diagnostic report and open it.
    SaveReport,
    /// Open the file with the user's own device names.
    EditNames,
    /// Use this choice for the device with this usual name.
    Own(String, OwnChoice),
    /// Turn the local API for other programs on or off.
    ToggleApi,
    /// Save a copy of the settings and the device names.
    SaveCopy,
    /// Bring the settings and the device names back from the copy.
    RestoreCopy,
    /// Look for a newer version of this program.
    CheckUpdates,
    /// Turn this choice in the settings on or off.
    Toggle(Switch),
    /// Set the clock on the dock screen now.
    SyncClockNow,
    /// Turn starting together with Windows on or off.
    ToggleStartWithWindows,
    /// Turn notifications below this level (50, 25 or 10) on or off.
    ToggleAlert(u8),
    /// When the dock screen shows the charge.
    Screen(ScreenMode),
    /// Use this color for the icon while the battery is fine.
    Color(IconColor),
    /// Read every this many seconds.
    Interval(u32),
    /// Use this language; `None` means the language of Windows.
    Language(Option<Language>),
}

/// The meaning of a click on the line or button with this id.
pub(crate) fn choice_of(id: &str) -> Option<Choice> {
    if let Some((device, choice)) = OwnChoice::from_line(id) {
        return Some(Choice::Own(device, choice));
    }
    if let Some(seconds) = id.strip_prefix(INTERVAL_ID_PREFIX) {
        return seconds.parse().ok().map(Choice::Interval);
    }
    if let Some(limit) = id.strip_prefix(ALERT_ID_PREFIX) {
        return limit.parse().ok().map(Choice::ToggleAlert);
    }
    if let Some(code) = id.strip_prefix(COLOR_ID_PREFIX) {
        let known = IconColor::ALL.iter().find(|(_, known, _)| *known == code);
        return known.map(|(color, _, _)| Choice::Color(*color));
    }
    if let Some(code) = id.strip_prefix(SCREEN_ID_PREFIX) {
        let known = SCREEN_MODES.iter().find(|(_, known)| *known == code);
        return known.map(|(mode, _)| Choice::Screen(*mode));
    }
    if let Some(code) = id.strip_prefix(LANGUAGE_ID_PREFIX) {
        let known = code == AUTOMATIC || Language::from_code(code).is_some();
        return known.then(|| Choice::Language(Language::from_code(code)));
    }
    match id {
        REFRESH_ID => Some(Choice::Refresh),
        QUIT_ID => Some(Choice::Quit),
        WINDOW_ID => Some(Choice::OpenWindow),
        CHART_ID => Some(Choice::ShowChart),
        HISTORY_ID => Some(Choice::OpenHistory),
        REPORT_ID => Some(Choice::SaveReport),
        NAMES_ID => Some(Choice::EditNames),
        API_ID => Some(Choice::ToggleApi),
        COPY_ID => Some(Choice::SaveCopy),
        RESTORE_ID => Some(Choice::RestoreCopy),
        UPDATE_ID => Some(Choice::CheckUpdates),
        DAILY_ID => Some(Choice::Toggle(|chosen| &mut chosen.daily_updates)),
        UNPLUG_ID => Some(Choice::Toggle(|chosen| &mut chosen.unplug_alert)),
        DEVICE_ICONS_ID => Some(Choice::Toggle(|chosen| &mut chosen.device_icons)),
        KEEP_HISTORY_ID => Some(Choice::Toggle(|chosen| &mut chosen.history)),
        KEYBOARD_ID => Some(Choice::Toggle(|chosen| &mut chosen.aula_l99)),
        BLUETOOTH_ID => Some(Choice::Toggle(|chosen| &mut chosen.bluetooth)),
        CLOCK_NOW_ID => Some(Choice::SyncClockNow),
        CLOCK_AUTO_ID => Some(Choice::Toggle(|chosen| &mut chosen.dock_clock)),
        STARTUP_ID => Some(Choice::ToggleStartWithWindows),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_for_one_device_reaches_the_tray() {
        let sent = OwnChoice::Name("Desk".to_owned());
        let Some(Choice::Own(device, choice)) = choice_of(&sent.to_line("dock #1")) else {
            panic!("the line must ask for a new name");
        };
        assert_eq!((device.as_str(), choice), ("dock #1", sent));
        // A line without a device changes nothing.
        assert!(choice_of("own-name=Desk").is_none());
    }
}
