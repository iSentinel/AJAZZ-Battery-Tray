//! The menu of the icon: the devices and a few quick commands. All
//! settings are in the window; see [`super::pages`].

use super::commands::{CLOCK_NOW_ID, QUIT_ID, REFRESH_ID, WINDOW_ID};
use super::language_of;
use super::pages::{screen_items, Item, Page, Row};
use ajazz_tray::texts::{text, Language, Text};
use ajazz_tray::window_link::Snapshot;
use tray_icon::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};

/// A line with a check mark.
fn check(item: &Item) -> CheckMenuItem {
    CheckMenuItem::with_id(&item.id, &item.label, true, item.on, None)
}

/// A command.
fn command(id: &str, label: &str) -> MenuItem {
    MenuItem::with_id(id, label, true, None)
}

/// One page of settings as a menu of its own.
fn page_menu(page: Page, now: &Snapshot, language: Language) -> Option<Submenu> {
    let menu = Submenu::new(text(language, page.title()), true);
    for row in page.rows(now) {
        let line: Box<dyn IsMenuItem> = match row {
            Row::Title(title) => Box::new(MenuItem::new(title, false, None)),
            Row::Switch(item) | Row::Pick(item) => Box::new(check(&item)),
            Row::Button(item) => Box::new(command(&item.id, &item.label)),
        };
        menu.append(line.as_ref()).ok()?;
    }
    Some(menu)
}

/// The "charge on the dock screen" menu.
fn screen_menu(now: &Snapshot, language: Language) -> Option<Submenu> {
    let menu = Submenu::new(text(language, Text::ScreenMenu), true);
    for item in screen_items(now.settings, language) {
        menu.append(&check(&item)).ok()?;
    }
    Some(menu)
}

/// Build the menu: one gray line per device and per note, then the
/// quick commands.
///
/// `all_settings` adds every page of settings as a menu of its own. It
/// is for systems where the window cannot be opened.
pub(crate) fn build_menu(lines: &[String], now: &Snapshot, all_settings: bool) -> Option<Menu> {
    let language = language_of(now.settings);
    let words = |key| text(language, key);
    let menu = Menu::new();
    for line in lines {
        menu.append(&MenuItem::new(line, false, None)).ok()?;
    }
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    for (id, key) in [
        (WINDOW_ID, Text::OpenWindow),
        (REFRESH_ID, Text::Refresh),
        (CLOCK_NOW_ID, Text::SyncClockNow),
    ] {
        menu.append(&command(id, words(key))).ok()?;
    }
    menu.append(&screen_menu(now, language)?).ok()?;
    if all_settings {
        menu.append(&PredefinedMenuItem::separator()).ok()?;
        for page in Page::ALL {
            menu.append(&page_menu(page, now, language)?).ok()?;
        }
    }
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&command(QUIT_ID, words(Text::Quit))).ok()?;
    Some(menu)
}
