//! The icons in the tray: one for all devices, or one for each.

use super::language_of;
use super::menu::build_menu;
use ajazz_tray::icon::{render, IconColor, SIZE};
use ajazz_tray::settings::Settings;
use ajazz_tray::texts::{text, Text};
use ajazz_tray::view::{build_view, Badge, IconFace, View};
use ajazz_tray::window_link::Snapshot;
use tray_icon::menu::Menu;
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// The icon picture for a badge.
fn picture(badge: Badge, color: IconColor) -> Option<Icon> {
    let side = u32::try_from(SIZE).ok()?;
    Icon::from_rgba(render(badge, color), side, side).ok()
}

/// Put a new icon into the tray.
fn create(face: &IconFace, color: IconColor, menu: Menu) -> Option<TrayIcon> {
    TrayIconBuilder::new()
        .with_icon(picture(face.badge, color)?)
        .with_menu(Box::new(menu))
        // On Windows an open menu would swallow the double click.
        .with_menu_on_left_click(!cfg!(windows))
        .with_tooltip(&face.tooltip)
        .build()
        .ok()
}

/// Change an icon that is in the tray. Parts that fail are left as they
/// were; the next update tries again.
fn change(tray: &TrayIcon, face: &IconFace, color: IconColor, menu: Menu) {
    if let Some(icon) = picture(face.badge, color) {
        let _ = tray.set_icon(Some(icon));
    }
    let _ = tray.set_tooltip(Some(&face.tooltip));
    tray.set_menu(Some(Box::new(menu)));
}

/// Every icon of this program in the tray. Dropping an icon removes it
/// from the tray at once.
#[derive(Default)]
pub(crate) struct Icons {
    all: Vec<TrayIcon>,
    /// How many of them, from the first on, are visible.
    visible: usize,
}

impl Icons {
    /// Create the first icon with a "starting" look. Returns false when
    /// the system has no place for it.
    pub(crate) fn start(&mut self, settings: Settings) -> bool {
        let language = language_of(settings);
        let first = build_view(&[], Some(text(language, Text::Reading)), language);
        let now = Snapshot::new(&first, settings, None, false);
        self.draw(&first, &now, false);
        !self.all.is_empty()
    }

    /// Show a new view. Does nothing before the start and after "Exit".
    pub(crate) fn show(&mut self, view: &View, now: &Snapshot, all_settings: bool) {
        if !self.all.is_empty() {
            self.draw(view, now, all_settings);
        }
    }

    /// Make the icons match `view`: change those that are there, add
    /// missing ones and hide the rest. Each has the same menu.
    ///
    /// Hidden icons are kept and used again: on Linux a removed icon
    /// leaves an unused entry behind, and devices come and go often.
    fn draw(&mut self, view: &View, now: &Snapshot, all_settings: bool) {
        let faces = view.icons();
        // First, because Windows changes only icons that are visible.
        self.show_first(faces.len());
        for (place, face) in faces.iter().enumerate() {
            let Some(menu) = build_menu(&view.lines, now, all_settings) else {
                continue;
            };
            let color = face.color.unwrap_or(now.settings.icon_color);
            match self.all.get(place) {
                Some(tray) => change(tray, face, color, menu),
                None => {
                    self.all.extend(create(face, color, menu));
                    // A new icon is visible from the start.
                    self.visible = self.all.len();
                }
            }
        }
    }

    /// Show the first `count` icons and hide the others.
    fn show_first(&mut self, count: usize) {
        let count = count.min(self.all.len());
        for (place, tray) in self.all.iter().enumerate() {
            // Only where something changes, so no icon flickers.
            if (place < count) != (place < self.visible) {
                let _ = tray.set_visible(place < count);
            }
        }
        self.visible = count;
    }
}
