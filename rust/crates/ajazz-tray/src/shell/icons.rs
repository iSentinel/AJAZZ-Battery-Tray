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

/// One icon in the tray, as far as [`Icons`] needs it. Tests use an icon
/// of their own that can fail.
pub(crate) trait TrayEntry: Sized {
    /// The menu of an icon.
    type Menu;

    /// Put a new, visible icon into the tray.
    fn create(face: &IconFace, color: IconColor, menu: Self::Menu) -> Option<Self>;

    /// Change a visible icon. Returns false when a part of it failed.
    fn change(&self, face: &IconFace, color: IconColor, menu: Self::Menu) -> bool;

    /// Show or hide the icon. Returns false when that failed.
    fn set_visible(&self, visible: bool) -> bool;
}

impl TrayEntry for TrayIcon {
    type Menu = Menu;

    fn create(face: &IconFace, color: IconColor, menu: Menu) -> Option<Self> {
        TrayIconBuilder::new()
            .with_icon(picture(face.badge, color)?)
            .with_menu(Box::new(menu))
            // On Windows an open menu would swallow the double click.
            .with_menu_on_left_click(!cfg!(windows))
            .with_tooltip(&face.tooltip)
            .build()
            .ok()
    }

    fn change(&self, face: &IconFace, color: IconColor, menu: Menu) -> bool {
        let icon = picture(face.badge, color);
        let drawn = icon.is_some_and(|icon| self.set_icon(Some(icon)).is_ok());
        let named = self.set_tooltip(Some(&face.tooltip)).is_ok();
        self.set_menu(Some(Box::new(menu)));
        drawn && named
    }

    fn set_visible(&self, visible: bool) -> bool {
        TrayIcon::set_visible(self, visible).is_ok()
    }
}

/// An icon and whether it is visible now.
struct Placed<T> {
    tray: T,
    visible: bool,
}

/// Every icon of this program in the tray. Dropping an icon removes it
/// from the tray at once.
pub(crate) struct Icons<T = TrayIcon> {
    all: Vec<Placed<T>>,
}

impl<T> Default for Icons<T> {
    fn default() -> Self {
        Self { all: Vec::new() }
    }
}

impl Icons {
    /// Create the first icon with a "starting" look. Returns false when
    /// the system has no place for it.
    pub(crate) fn start(&mut self, settings: Settings) -> bool {
        let language = language_of(settings);
        let first = build_view(&[], Some(text(language, Text::Reading)), language);
        let now = Snapshot::new(&first, settings, None, false);
        let menu = || build_menu(&first.lines, &now, false);
        self.draw(&first.icons(), settings.icon_color, menu);
        !self.all.is_empty()
    }

    /// Show a new view. Does nothing before the start and after "Exit".
    /// Returns false when a part failed and must be drawn again.
    pub(crate) fn show(&mut self, view: &View, now: &Snapshot, all_settings: bool) -> bool {
        let menu = || build_menu(&view.lines, now, all_settings);
        self.all.is_empty() || self.draw(&view.icons(), now.settings.icon_color, menu)
    }
}

impl<T: TrayEntry> Icons<T> {
    /// Make the icons match `faces`: change those that are there, add
    /// missing ones and hide the rest. Each gets a menu from `menu`,
    /// and the color `usual` unless its device has its own.
    /// Returns false when a part failed; drawing again tries it again.
    ///
    /// Hidden icons are kept and used again: on Linux a removed icon
    /// leaves an unused entry behind, and devices come and go often.
    fn draw(
        &mut self,
        faces: &[IconFace],
        usual: IconColor,
        menu: impl Fn() -> Option<T::Menu>,
    ) -> bool {
        // First, because Windows changes only icons that are visible.
        let mut complete = self.show_first(faces.len());
        for (place, face) in faces.iter().enumerate() {
            let color = face.color.unwrap_or(usual);
            let Some(menu) = menu() else {
                return false;
            };
            if let Some(placed) = self.all.get(place) {
                complete &= placed.tray.change(face, color, menu);
            } else if let Some(tray) = T::create(face, color, menu) {
                let visible = true;
                self.all.push(Placed { tray, visible });
            } else {
                // The next ones would get the wrong place.
                return false;
            }
        }
        complete
    }

    /// Show the first `count` icons and hide the others. An icon that
    /// could not be changed counts as it was, so it is tried again.
    fn show_first(&mut self, count: usize) -> bool {
        let mut complete = true;
        for (place, placed) in self.all.iter_mut().enumerate() {
            let wanted = place < count;
            // Only where something changes, so no icon flickers.
            if placed.visible == wanted {
                continue;
            }
            if placed.tray.set_visible(wanted) {
                placed.visible = wanted;
            } else {
                complete = false;
            }
        }
        complete
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    thread_local! {
        /// What fails now: "create", "change", "visible" or nothing.
        static BROKEN: Cell<&'static str> = const { Cell::new("") };
    }

    /// Run `action` while the part named `part` fails.
    fn while_broken<R>(part: &'static str, action: impl FnOnce() -> R) -> R {
        BROKEN.set(part);
        let result = action();
        BROKEN.set("");
        result
    }

    /// An icon that remembers what it shows.
    struct Fake {
        tooltip: RefCell<String>,
        visible: Cell<bool>,
    }

    impl TrayEntry for Fake {
        type Menu = ();

        fn create(face: &IconFace, _color: IconColor, (): ()) -> Option<Self> {
            (BROKEN.get() != "create").then(|| Self {
                tooltip: RefCell::new(face.tooltip.clone()),
                visible: Cell::new(true),
            })
        }

        fn change(&self, face: &IconFace, _color: IconColor, (): ()) -> bool {
            let works = BROKEN.get() != "change";
            if works {
                self.tooltip.replace(face.tooltip.clone());
            }
            works
        }

        fn set_visible(&self, visible: bool) -> bool {
            let works = BROKEN.get() != "visible";
            if works {
                self.visible.set(visible);
            }
            works
        }
    }

    /// Draw one icon for each name.
    fn draw(icons: &mut Icons<Fake>, names: &[&str]) -> bool {
        let face = |name: &&str| IconFace {
            badge: Badge::Unknown,
            tooltip: (*name).to_owned(),
            color: None,
        };
        let faces: Vec<IconFace> = names.iter().map(face).collect();
        icons.draw(&faces, IconColor::Green, || Some(()))
    }

    /// The names of the icons that are visible.
    fn visible(icons: &Icons<Fake>) -> Vec<String> {
        let shown = icons.all.iter().filter(|placed| placed.tray.visible.get());
        shown
            .map(|placed| placed.tray.tooltip.borrow().clone())
            .collect()
    }

    #[test]
    fn a_hidden_icon_is_used_again() {
        let mut icons = Icons::default();
        assert!(draw(&mut icons, &["a", "b"]));
        assert!(draw(&mut icons, &["a"]));
        assert_eq!(visible(&icons), ["a"]);
        assert!(draw(&mut icons, &["a", "c"]));
        assert_eq!(visible(&icons), ["a", "c"]);
        assert_eq!(icons.all.len(), 2);
    }

    #[test]
    fn hiding_and_showing_are_tried_again_after_a_failure() {
        let mut icons = Icons::default();
        assert!(draw(&mut icons, &["a", "b"]));
        assert!(!while_broken("visible", || draw(&mut icons, &["a"])));
        assert_eq!(visible(&icons), ["a", "b"]);
        assert!(draw(&mut icons, &["a"]));
        assert_eq!(visible(&icons), ["a"]);
        assert!(!while_broken("visible", || draw(&mut icons, &["a", "b"])));
        assert_eq!(visible(&icons), ["a"]);
        assert!(draw(&mut icons, &["a", "b"]));
        assert_eq!(visible(&icons), ["a", "b"]);
    }

    #[test]
    fn creating_and_changing_are_tried_again_after_a_failure() {
        let mut icons = Icons::default();
        assert!(!while_broken("create", || draw(&mut icons, &["a", "b"])));
        assert!(icons.all.is_empty());
        assert!(draw(&mut icons, &["a", "b"]));
        assert!(!while_broken("change", || draw(&mut icons, &["c", "d"])));
        assert_eq!(visible(&icons), ["a", "b"]);
        assert!(draw(&mut icons, &["c", "d"]));
        assert_eq!(visible(&icons), ["c", "d"]);
        // A menu that cannot be built is a failure too.
        let face = IconFace {
            badge: Badge::Unknown,
            tooltip: "e".to_owned(),
            color: None,
        };
        assert!(!icons.draw(&[face], IconColor::Green, || None));
    }
}
