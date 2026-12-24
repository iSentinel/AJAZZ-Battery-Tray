//! The settings and commands of the program, sorted into pages.
//!
//! The window shows them as its pages. The icon menu shows the same
//! pages when the window cannot be opened. A new setting is added here
//! once, together with its meaning in [`super::commands`].

use super::commands::*;
use super::language_of;
use super::system::{CAN_NOTIFY, CAN_READ_BLUETOOTH, START_TEXT};
use ajazz_core::alerts::Thresholds;
use ajazz_core::schedule::ALLOWED_INTERVALS;
use ajazz_tray::icon::IconColor;
use ajazz_tray::settings::{Settings, SCREEN_MODES};
use ajazz_tray::texts::{text, with_number, Language, Text, COLOR_TEXTS, SCREEN_TEXTS};
use ajazz_tray::window_link::Snapshot;

/// One line of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Row {
    /// A heading above the lines that follow.
    Title(&'static str),
    /// A choice that is on or off.
    Switch(Item),
    /// One of several choices; exactly one of them is on.
    Pick(Item),
    /// A command.
    Button(Item),
}

/// What can be clicked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Item {
    /// The id that [`choice_of`] understands.
    pub(crate) id: String,
    /// The text beside or on it.
    pub(crate) label: String,
    /// Whether it is on now (never for a command).
    pub(crate) on: bool,
}

/// Put one item together.
fn item(id: impl Into<String>, label: impl Into<String>, on: bool) -> Item {
    let (id, label) = (id.into(), label.into());
    Item { id, label, on }
}

/// A command with the given text.
fn button(id: &str, label: &str) -> Row {
    Row::Button(item(id, label, false))
}

/// The pages, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Page {
    /// Devices and how they are read.
    Battery,
    /// Clock and screen of the dock.
    Dock,
    /// Notifications.
    Alerts,
    /// The program itself.
    Program,
}

impl Page {
    /// Every page, in the order they are shown.
    pub(crate) const ALL: [Page; 4] = [Self::Battery, Self::Dock, Self::Alerts, Self::Program];

    /// The name of the page.
    pub(crate) fn title(self) -> Text {
        match self {
            Self::Battery => Text::PageBattery,
            Self::Dock => Text::PageDock,
            Self::Alerts => Text::PageAlerts,
            Self::Program => Text::PageProgram,
        }
    }

    /// The lines of the page.
    pub(crate) fn rows(self, now: &Snapshot) -> Vec<Row> {
        let language = language_of(now.settings);
        let words = |key| text(language, key);
        match self {
            Self::Battery => battery_rows(now.settings, language),
            Self::Dock => dock_rows(now.settings, language),
            Self::Alerts => alert_rows(now.settings, language),
            Self::Program => program_rows(now, &words),
        }
    }
}

/// How the devices are read, and the history of their charge.
fn battery_rows(settings: Settings, language: Language) -> Vec<Row> {
    let words = |key| text(language, key);
    let switch = |id: &str, key, on| Row::Switch(item(id, words(key), on));
    let mut rows = vec![
        button(REFRESH_ID, words(Text::Refresh)),
        button(CHART_ID, words(Text::ShowChart)),
        Row::Title(words(Text::IntervalTitle)),
    ];
    rows.extend(ALLOWED_INTERVALS.into_iter().map(|seconds| {
        let label = with_number(language, Text::ReadEvery, seconds);
        let id = format!("{INTERVAL_ID_PREFIX}{seconds}");
        Row::Pick(item(id, label, settings.interval == seconds))
    }));
    rows.push(Row::Title(words(Text::DevicesTitle)));
    // Off by default: other AULA keyboards share the dongle's USB IDs.
    rows.push(switch(KEYBOARD_ID, Text::ReadKeyboard, settings.aula_l99));
    if CAN_READ_BLUETOOTH {
        rows.push(switch(
            BLUETOOTH_ID,
            Text::ReadBluetooth,
            settings.bluetooth,
        ));
    }
    rows.push(button(NAMES_ID, words(Text::EditNames)));
    rows.push(Row::Title(words(Text::ChartTitle)));
    rows.push(switch(KEEP_HISTORY_ID, Text::KeepHistory, settings.history));
    rows.push(button(HISTORY_ID, words(Text::OpenHistory)));
    rows
}

/// The choices for the charge on the dock screen.
pub(crate) fn screen_items(settings: Settings, language: Language) -> Vec<Item> {
    let modes = SCREEN_MODES.into_iter().zip(SCREEN_TEXTS);
    modes
        .map(|((mode, code), label)| {
            let id = format!("{SCREEN_ID_PREFIX}{code}");
            item(id, text(language, label), settings.dock_screen == mode)
        })
        .collect()
}

/// The clock and the screen of the dock. All are off by default, because
/// they are the only things that change what the dock shows.
fn dock_rows(settings: Settings, language: Language) -> Vec<Row> {
    let words = |key| text(language, key);
    let auto_clock = item(CLOCK_AUTO_ID, words(Text::AutoClock), settings.dock_clock);
    let mut rows = vec![
        Row::Title(words(Text::ClockNote)),
        button(CLOCK_NOW_ID, words(Text::SyncClockNow)),
        Row::Switch(auto_clock),
        Row::Title(words(Text::ScreenMenu)),
    ];
    rows.extend(screen_items(settings, language).into_iter().map(Row::Pick));
    rows
}

/// The notifications; no lines where this system cannot show any.
fn alert_rows(settings: Settings, language: Language) -> Vec<Row> {
    if !CAN_NOTIFY {
        return Vec::new();
    }
    let level = |limit: u8| {
        let label = with_number(language, Text::NotifyBelow, limit.into());
        let id = format!("{ALERT_ID_PREFIX}{limit}");
        Row::Switch(item(id, label, settings.alerts.is_enabled(limit)))
    };
    let mut rows: Vec<Row> = Thresholds::LIMITS.into_iter().map(level).collect();
    let unplugged = text(language, Text::NotifyUnplugged);
    rows.push(Row::Switch(item(
        UNPLUG_ID,
        unplugged,
        settings.unplug_alert,
    )));
    rows
}

/// The languages: "same as the system" first.
fn language_rows(settings: Settings, automatic: &str) -> Vec<Row> {
    let row = |code: &str, label: &str, on| {
        Row::Pick(item(format!("{LANGUAGE_ID_PREFIX}{code}"), label, on))
    };
    let mut rows = vec![row(AUTOMATIC, automatic, settings.language.is_none())];
    rows.extend(Language::ALL.into_iter().map(|language| {
        let chosen = settings.language == Some(language);
        row(language.code(), language.name(), chosen)
    }));
    rows
}

/// The colors of the icon.
fn color_rows(settings: Settings, words: &dyn Fn(Text) -> &'static str) -> Vec<Row> {
    let colors = IconColor::ALL.into_iter().zip(COLOR_TEXTS);
    colors
        .map(|((color, code, _), label)| {
            let id = format!("{COLOR_ID_PREFIX}{code}");
            Row::Pick(item(id, words(label), settings.icon_color == color))
        })
        .collect()
}

/// Everything about the program itself.
fn program_rows(now: &Snapshot, words: &dyn Fn(Text) -> &'static str) -> Vec<Row> {
    let mut rows = Vec::new();
    if let Some(on) = now.startup {
        rows.push(Row::Title(words(Text::GeneralTitle)));
        rows.push(Row::Switch(item(STARTUP_ID, words(START_TEXT), on)));
    }
    rows.push(Row::Title(words(Text::LanguageMenu)));
    rows.extend(language_rows(now.settings, words(Text::Automatic)));
    rows.push(Row::Title(words(Text::ColorMenu)));
    rows.extend(color_rows(now.settings, words));
    rows.push(Row::Switch(item(
        DEVICE_ICONS_ID,
        words(Text::DeviceIcons),
        now.settings.device_icons,
    )));
    let daily = item(
        DAILY_ID,
        words(Text::DailyUpdates),
        now.settings.daily_updates,
    );
    rows.extend([
        Row::Title(words(Text::UpdatesTitle)),
        button(UPDATE_ID, words(Text::CheckUpdates)),
        Row::Switch(daily),
        Row::Title(words(Text::FilesTitle)),
        button(COPY_ID, words(Text::SaveCopy)),
        button(RESTORE_ID, words(Text::RestoreCopy)),
        button(REPORT_ID, words(Text::SaveReport)),
        Row::Title(words(Text::OtherTitle)),
        Row::Switch(item(API_ID, words(Text::LocalApi), now.api)),
    ]);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every item of every page.
    fn all_items(now: &Snapshot) -> Vec<Item> {
        let rows = Page::ALL.into_iter().flat_map(|page| page.rows(now));
        rows.filter_map(|row| match row {
            Row::Title(_) => None,
            Row::Switch(item) | Row::Pick(item) | Row::Button(item) => Some(item),
        })
        .collect()
    }

    #[test]
    fn every_line_means_something_and_appears_once() {
        let now = Snapshot {
            startup: Some(true),
            ..Snapshot::default()
        };
        let items = all_items(&now);
        for item in &items {
            assert!(choice_of(&item.id).is_some(), "{}", item.id);
            assert!(!item.label.is_empty(), "{}", item.id);
            let same = items.iter().filter(|other| other.id == item.id);
            assert_eq!(same.count(), 1, "{}", item.id);
        }
    }

    #[test]
    fn the_startup_line_is_left_out_where_there_is_no_such_switch() {
        let items = all_items(&Snapshot::default());
        assert!(items.iter().all(|item| item.id != STARTUP_ID));
    }

    #[test]
    fn every_group_of_choices_has_exactly_one_chosen() {
        let now = Snapshot::default();
        for prefix in [
            INTERVAL_ID_PREFIX,
            SCREEN_ID_PREFIX,
            LANGUAGE_ID_PREFIX,
            COLOR_ID_PREFIX,
        ] {
            let items = all_items(&now).into_iter();
            let chosen = items.filter(|item| item.on && item.id.starts_with(prefix));
            assert_eq!(chosen.count(), 1, "{prefix}");
        }
    }
}
