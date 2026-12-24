//! The tray menu: its lines and the meaning of a click on each.

use super::language_of;
use super::system::{CAN_NOTIFY, CAN_READ_BLUETOOTH, START_TEXT};
use ajazz_core::alerts::Thresholds;
use ajazz_core::schedule::ALLOWED_INTERVALS;
use ajazz_core::screen::ScreenMode;
use ajazz_tray::icon::IconColor;
use ajazz_tray::settings::{Settings, SCREEN_MODES};
use ajazz_tray::texts::{text, with_number, Language, Text, COLOR_TEXTS};
use ajazz_tray::view::View;
use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

const REFRESH_ID: &str = "refresh";
const QUIT_ID: &str = "quit";
const CHART_ID: &str = "battery-chart";
const HISTORY_ID: &str = "open-history";
const REPORT_ID: &str = "diagnostic-report";
const NAMES_ID: &str = "device-names";
const API_ID: &str = "local-api";
const COPY_ID: &str = "save-copy";
const RESTORE_ID: &str = "restore-copy";
const UNPLUG_ID: &str = "unplug-alert";
const KEEP_HISTORY_ID: &str = "keep-history";
const DAILY_ID: &str = "daily-updates";
const UPDATE_ID: &str = "check-updates";

/// The plain commands at the end of the menu, in their order.
const COMMANDS: [(&str, Text); 9] = [
    (REFRESH_ID, Text::Refresh),
    (NAMES_ID, Text::EditNames),
    (CHART_ID, Text::ShowChart),
    (HISTORY_ID, Text::OpenHistory),
    (REPORT_ID, Text::SaveReport),
    (COPY_ID, Text::SaveCopy),
    (RESTORE_ID, Text::RestoreCopy),
    (UPDATE_ID, Text::CheckUpdates),
    (QUIT_ID, Text::Quit),
];
const KEYBOARD_ID: &str = "aula-l99";
const BLUETOOTH_ID: &str = "bluetooth";
const CLOCK_NOW_ID: &str = "dock-clock-now";
const CLOCK_AUTO_ID: &str = "dock-clock-auto";
const STARTUP_ID: &str = "start-with-windows";
/// Start of the id of each "read every N seconds" choice.
const INTERVAL_ID_PREFIX: &str = "interval-";
/// Start of the id of each language choice (`language-auto`, `language-ru`).
const LANGUAGE_ID_PREFIX: &str = "language-";
/// Start of the id of each notification level switch (`alert-25`).
const ALERT_ID_PREFIX: &str = "alert-";
/// Start of the id of each dock screen choice (`dock-screen-low`).
const SCREEN_ID_PREFIX: &str = "dock-screen-";
const COLOR_ID_PREFIX: &str = "icon-color-";
const AUTOMATIC: &str = "auto";

/// Finds one on/off choice in the settings.
type Switch = fn(&mut Settings) -> &mut bool;

/// What a click on a menu line asks for.
pub(crate) enum Choice {
    /// Read the battery now.
    Refresh,
    /// Close the program.
    Quit,
    /// Open the page with the battery chart.
    ShowChart,
    /// Open the folder with the battery history files.
    OpenHistory,
    /// Save the diagnostic report and open it.
    SaveReport,
    /// Open the file with the user's own device names.
    EditNames,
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

/// The meaning of a click on the menu line with this id.
pub(crate) fn choice_of(id: &str) -> Option<Choice> {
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
        KEEP_HISTORY_ID => Some(Choice::Toggle(|chosen| &mut chosen.history)),
        KEYBOARD_ID => Some(Choice::Toggle(|chosen| &mut chosen.aula_l99)),
        BLUETOOTH_ID => Some(Choice::Toggle(|chosen| &mut chosen.bluetooth)),
        CLOCK_NOW_ID => Some(Choice::SyncClockNow),
        CLOCK_AUTO_ID => Some(Choice::Toggle(|chosen| &mut chosen.dock_clock)),
        STARTUP_ID => Some(Choice::ToggleStartWithWindows),
        _ => None,
    }
}

/// Add one line with a check mark.
fn append_check(menu: &Menu, id: &str, label: &str, checked: bool) -> Option<()> {
    menu.append(&CheckMenuItem::with_id(id, label, true, checked, None))
        .ok()
}

/// Add the "icon color" menu with its six choices.
fn append_colors(menu: &Menu, settings: Settings) -> Option<()> {
    let language = language_of(settings);
    let colors = Submenu::new(text(language, Text::ColorMenu), true);
    for ((color, code, _), label) in IconColor::ALL.into_iter().zip(COLOR_TEXTS) {
        let id = format!("{COLOR_ID_PREFIX}{code}");
        let chosen = settings.icon_color == color;
        let line = CheckMenuItem::with_id(id, text(language, label), true, chosen, None);
        colors.append(&line).ok()?;
    }
    menu.append(&colors).ok()
}

/// Add the "charge on the dock screen" menu with its choices.
fn append_screen_modes(menu: &Menu, settings: Settings) -> Option<()> {
    let language = language_of(settings);
    let modes = Submenu::new(text(language, Text::ScreenMenu), true);
    let labels = [
        Text::ScreenOff,
        Text::ScreenLow,
        Text::ScreenAlways,
        Text::ScreenPanel,
    ];
    for ((mode, code), label) in SCREEN_MODES.into_iter().zip(labels) {
        let id = format!("{SCREEN_ID_PREFIX}{code}");
        let chosen = settings.dock_screen == mode;
        let line = CheckMenuItem::with_id(id, text(language, label), true, chosen, None);
        modes.append(&line).ok()?;
    }
    menu.append(&modes).ok()
}

/// Add the dock lines: "set the clock now", the automatic clock update
/// and the charge on the dock screen. All are off by default, because
/// they are the only things that change what the dock shows.
fn append_clock(menu: &Menu, settings: Settings) -> Option<()> {
    let language = language_of(settings);
    let now = MenuItem::with_id(CLOCK_NOW_ID, text(language, Text::SyncClockNow), true, None);
    menu.append(&now).ok()?;
    let auto_clock = text(language, Text::AutoClock);
    append_check(menu, CLOCK_AUTO_ID, auto_clock, settings.dock_clock)?;
    append_screen_modes(menu, settings)?;
    menu.append(&PredefinedMenuItem::separator()).ok()
}

/// Add the choices that are remembered: keyboard, interval and, where
/// this system can show notifications, the notification levels.
fn append_settings(menu: &Menu, settings: Settings) -> Option<()> {
    let language = language_of(settings);
    // Off by default: other AULA keyboards share the dongle's USB IDs.
    let keyboard = text(language, Text::ReadKeyboard);
    append_check(menu, KEYBOARD_ID, keyboard, settings.aula_l99)?;
    if CAN_READ_BLUETOOTH {
        let bluetooth = text(language, Text::ReadBluetooth);
        append_check(menu, BLUETOOTH_ID, bluetooth, settings.bluetooth)?;
    }
    for seconds in ALLOWED_INTERVALS {
        let id = format!("{INTERVAL_ID_PREFIX}{seconds}");
        let label = with_number(language, Text::ReadEvery, seconds);
        append_check(menu, &id, &label, settings.interval == seconds)?;
    }
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    append_clock(menu, settings)?;
    if !CAN_NOTIFY {
        // No notifications on this system yet, so their switches would
        // do nothing. The saved choice is kept as it is.
        return Some(());
    }
    for limit in Thresholds::LIMITS {
        let id = format!("{ALERT_ID_PREFIX}{limit}");
        let label = with_number(language, Text::NotifyBelow, limit.into());
        append_check(menu, &id, &label, settings.alerts.is_enabled(limit))?;
    }
    let unplugged = text(language, Text::NotifyUnplugged);
    append_check(menu, UNPLUG_ID, unplugged, settings.unplug_alert)?;
    menu.append(&PredefinedMenuItem::separator()).ok()
}

/// Add the language menu: "Automatic" and one line per language.
fn append_languages(menu: &Menu, settings: Settings) -> Option<()> {
    let language = language_of(settings);
    let languages = Submenu::new(text(language, Text::LanguageMenu), true);
    let automatic = CheckMenuItem::with_id(
        format!("{LANGUAGE_ID_PREFIX}{AUTOMATIC}"),
        text(language, Text::Automatic),
        true,
        settings.language.is_none(),
        None,
    );
    languages.append(&automatic).ok()?;
    for choice in Language::ALL {
        let id = format!("{LANGUAGE_ID_PREFIX}{}", choice.code());
        let chosen = settings.language == Some(choice);
        let line = CheckMenuItem::with_id(id, choice.name(), true, chosen, None);
        languages.append(&line).ok()?;
    }
    menu.append(&languages).ok()
}

/// Add the plain commands of [`COMMANDS`].
fn append_commands(menu: &Menu, language: Language) -> Option<()> {
    for (id, label) in COMMANDS {
        let line = MenuItem::with_id(id, text(language, label), true, None);
        menu.append(&line).ok()?;
    }
    Some(())
}

/// Build the menu: one gray line per device, the settings, the commands.
///
/// `starts_at_sign_in` is the state of the start-up switch, or `None`
/// where this system has no such switch yet (the line is then left out).
/// `api_on` says whether the local API is running now.
pub(crate) fn build_menu(
    view: &View,
    settings: Settings,
    starts_at_sign_in: Option<bool>,
    api_on: bool,
) -> Option<Menu> {
    let language = language_of(settings);
    let menu = Menu::new();
    for line in &view.lines {
        menu.append(&MenuItem::new(line, false, None)).ok()?;
    }
    let version = env!("CARGO_PKG_VERSION");
    let about = format!(
        "ajazz-tray {version} ({})",
        text(language, Text::Experiment)
    );
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&MenuItem::new(about, false, None)).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    append_settings(&menu, settings)?;
    if let Some(enabled) = starts_at_sign_in {
        let startup = text(language, START_TEXT);
        append_check(&menu, STARTUP_ID, startup, enabled)?;
    }
    append_languages(&menu, settings)?;
    append_colors(&menu, settings)?;
    append_check(&menu, API_ID, text(language, Text::LocalApi), api_on)?;
    let keep = text(language, Text::KeepHistory);
    append_check(&menu, KEEP_HISTORY_ID, keep, settings.history)?;
    let daily = text(language, Text::DailyUpdates);
    append_check(&menu, DAILY_ID, daily, settings.daily_updates)?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    append_commands(&menu, language)?;
    Some(menu)
}
