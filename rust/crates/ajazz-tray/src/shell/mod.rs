//! The window system part (Windows tray, macOS menu bar, Linux tray):
//! owns the icon and its menu. What differs between the systems is in
//! `system`.
//!
//! Two threads work together:
//!
//! - the main thread runs the window system loop and updates the icon;
//! - a worker thread ([`worker`]) reads the battery every 30 seconds (or
//!   as often as chosen in the menu), so a slow or stuck device can never
//!   freeze the icon or the menu.
//!
//! The worker sends a ready [`View`] to the main thread. All decisions
//! (what to show) are made by `ajazz-service`, `ajazz-core` and the
//! display rules of this crate, which are tested without Windows.

mod menu;
#[cfg_attr(windows, path = "system_windows.rs")]
#[cfg_attr(target_os = "macos", path = "system_macos.rs")]
#[cfg_attr(target_os = "linux", path = "system_linux.rs")]
mod system;
mod worker;

use ajazz_tray::closing::Closing;
use ajazz_tray::history::History;
use ajazz_tray::icon::{render, IconColor, SIZE};
use ajazz_tray::notice::{save_failed, screen_not_restored, start_failed, ComesBack, Notice};
use ajazz_tray::request::Request;
use ajazz_tray::settings::Settings;
use ajazz_tray::texts::{text, Language, Text};
use ajazz_tray::view::{build_view, View};
use menu::{build_menu, Choice};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Instant;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tray_icon::menu::MenuEvent;
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// Messages delivered to the main thread.
pub(crate) enum Message {
    /// The worker has a new picture of the world.
    Update(View),
    /// Something happened that deserves a pop-up.
    Notify(Notice),
    /// The user picked a menu command.
    Menu(MenuEvent),
    /// The worker has tidied up; the program can close.
    Finished {
        /// False when a dock screen may still show the charge.
        restored: bool,
    },
}

/// The language to use: the chosen one, or the language of the system
/// (English if the system language is unknown or not supported).
pub(crate) fn language_of(settings: Settings) -> Language {
    let of_system = || {
        let locale = sys_locale::get_locale();
        locale.map_or(Language::English, |locale| Language::from_locale(&locale))
    };
    settings.language.unwrap_or_else(of_system)
}

/// Where the settings file lives: `ajazz-tray/settings.txt` in the
/// user's settings folder of this system.
fn settings_path() -> Option<PathBuf> {
    Some(
        system::settings_folder()?
            .join("ajazz-tray")
            .join("settings.txt"),
    )
}

/// Where the battery history files live: the folder `history` next to
/// the settings file.
fn history_folder() -> Option<PathBuf> {
    Some(settings_path()?.with_file_name("history"))
}

/// Show the folder with the battery history files.
fn open_history() {
    if let Some(folder) = history_folder() {
        // The folder exists only after the first reading.
        let _ = std::fs::create_dir_all(&folder);
        system::open_folder(&folder);
    }
}

/// Where the user's own device names are kept: next to the settings
/// file.
pub(crate) fn names_path() -> Option<PathBuf> {
    Some(settings_path()?.with_file_name("device-names.txt"))
}

/// Where the diagnostic report is saved: next to the settings file.
pub(crate) fn report_path() -> Option<PathBuf> {
    Some(
        system::settings_folder()?
            .join("ajazz-tray")
            .join("diagnostic-report.txt"),
    )
}

/// Read the saved settings; defaults when there is no readable file.
fn load_settings() -> Settings {
    settings_path().map_or_else(Settings::default, |path| Settings::load(&path))
}

/// Save the settings. Returns false when they could not be saved.
fn save_settings(settings: Settings) -> bool {
    settings_path().is_some_and(|path| settings.save(&path).is_ok())
}

/// The icon picture for a view.
fn build_icon(view: &View, color: IconColor) -> Option<Icon> {
    let side = u32::try_from(SIZE).ok()?;
    Icon::from_rgba(render(view.badge, color), side, side).ok()
}

/// Put a new view on the tray icon. Parts that fail are left as they
/// were; the next update tries again.
fn show(tray: &TrayIcon, view: &View, settings: Settings) {
    if let Some(icon) = build_icon(view, settings.icon_color) {
        let _ = tray.set_icon(Some(icon));
    }
    let _ = tray.set_tooltip(Some(&view.tooltip));
    if let Some(menu) = build_menu(view, settings, system::starts_at_sign_in()) {
        tray.set_menu(Some(Box::new(menu)));
    }
}

/// Create the tray icon with a "starting" look.
fn create_tray(settings: Settings) -> Option<TrayIcon> {
    let language = language_of(settings);
    let first = build_view(&[], Some(text(language, Text::Reading)), language);
    let menu = build_menu(&first, settings, system::starts_at_sign_in())?;
    let tray = TrayIconBuilder::new()
        .with_icon(build_icon(&first, settings.icon_color)?)
        .with_menu(Box::new(menu))
        .with_tooltip(&first.tooltip)
        .build()
        .ok()?;
    Some(tray)
}

/// What the main thread remembers between events.
struct Shell {
    /// The tray icon; `None` before start and after "Exit".
    tray: Option<TrayIcon>,
    /// The view on screen now, to skip redrawing when nothing changed.
    shown: Option<View>,
    /// The choices made in the menu; saved to a file on every change.
    settings: Settings,
    /// Sends menu requests to the worker thread.
    ask_worker: Sender<Request>,
    /// The settings the file holds now (the last ones that were saved).
    saved: Settings,
    /// Set after "Exit": the moment the program closes at the latest,
    /// even if the worker has not answered by then.
    closing: Closing,
}

impl Shell {
    /// Show a new view, unless the same one is already on screen.
    fn update(&mut self, view: View) {
        if self.shown.as_ref() == Some(&view) {
            return;
        }
        if let Some(tray) = &self.tray {
            show(tray, &view, self.settings);
        }
        self.shown = Some(view);
    }

    /// Start closing the program. Returns true when it can stop at
    /// once, false when it waits for the worker to tidy up.
    fn close(&mut self) -> bool {
        // A second "Exit" that was already waiting changes nothing.
        if !self.closing.start(Instant::now()) {
            return false;
        }
        // Dropping the icon removes it from the tray at once.
        self.tray = None;
        // Close only after the worker gave the dock screens their
        // clock back; at once when the worker is gone.
        self.ask_worker.send(Request::Quit).is_err()
    }

    /// The last step of closing. `restored` is false when a dock screen
    /// may still show the charge (the dock did not confirm, or the
    /// waiting time ran out); the user is told so. Returns true: the
    /// program stops now. While it is not closing, nothing happens.
    fn finish(&self, restored: bool) -> bool {
        if !self.closing.is_closing() {
            return false;
        }
        if !restored {
            system::notify(&screen_not_restored(language_of(self.settings)));
        }
        true
    }

    /// Handle one event of the window system. Returns the exit code
    /// when the program must stop now.
    fn on_event(&mut self, event: Event<Message>) -> Option<i32> {
        let close_now = match event {
            Event::NewEvents(StartCause::Init) => {
                self.tray = create_tray(self.settings);
                if self.tray.is_none() {
                    return Some(1);
                }
                false
            }
            // The worker did not answer in time: close anyway, so the
            // program never hangs without its icon.
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                self.closing.timed_out(Instant::now()) && self.finish(false)
            }
            Event::UserEvent(Message::Update(view)) => {
                self.update(view);
                false
            }
            Event::UserEvent(Message::Notify(notice)) => {
                system::notify(&notice);
                false
            }
            // Menu commands that were waiting behind "Exit" are dropped.
            Event::UserEvent(Message::Menu(_)) if self.closing.is_closing() => false,
            Event::UserEvent(Message::Menu(event)) => self.on_menu(&event),
            Event::UserEvent(Message::Finished { restored }) => self.finish(restored),
            _ => false,
        };
        close_now.then_some(0)
    }

    /// Pass a request on to the worker. Returns false, the answer of
    /// [`Shell::on_menu`] for "the program goes on".
    fn ask(&self, request: Request) -> bool {
        let _ = self.ask_worker.send(request);
        false
    }

    /// React to a menu command. Returns true when the program must stop.
    fn on_menu(&mut self, event: &MenuEvent) -> bool {
        let mut chosen = self.settings;
        match menu::choice_of(event.id.as_ref()) {
            Some(Choice::Quit) => return self.close(),
            Some(Choice::Refresh) => return self.ask(Request::Refresh),
            Some(Choice::OpenHistory) => {
                open_history();
                return false;
            }
            Some(Choice::SyncClockNow) => return self.ask(Request::SyncClock),
            Some(Choice::SaveReport) => return self.ask(Request::SaveReport),
            Some(Choice::EditNames) => return self.ask(Request::EditNames),
            Some(Choice::ToggleKeyboard) => chosen.aula_l99 = !chosen.aula_l99,
            Some(Choice::ToggleAutoClock) => chosen.dock_clock = !chosen.dock_clock,
            Some(Choice::Interval(seconds)) => chosen.interval = seconds,
            Some(Choice::Screen(mode)) => chosen.dock_screen = mode,
            Some(Choice::Color(color)) => chosen.icon_color = color,
            Some(Choice::ToggleAlert(limit)) => {
                let enabled = chosen.alerts.is_enabled(limit);
                chosen.alerts = chosen.alerts.with(limit, !enabled);
            }
            Some(Choice::Language(language)) => chosen.language = language,
            Some(Choice::ToggleStartWithWindows) => {
                let now = system::starts_at_sign_in().unwrap_or(false);
                if !system::set_starts_at_sign_in(!now) {
                    system::notify(&start_failed(language_of(chosen)));
                }
            }
            None => return false,
        }
        self.apply(chosen);
        false
    }

    /// Start using new settings: remember, save and tell the worker.
    fn apply(&mut self, chosen: Settings) {
        // The menu is rebuilt even when nothing changed: Windows has
        // already flipped the mark of the clicked line by itself.
        self.shown = None;
        self.settings = chosen;
        if save_settings(chosen) {
            self.saved = chosen;
        } else {
            // Tell the user, above all when the file still says that a
            // switch is on although it was just turned off.
            let comes_back = ComesBack::after(self.saved, chosen);
            system::notify(&save_failed(comes_back, language_of(chosen)));
        }
        let _ = self.ask_worker.send(Request::Apply(chosen));
    }
}

/// Run the tray until the user picks "Exit".
pub fn run() {
    let mut event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    system::prepare(&mut event_loop);
    let menu_proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = menu_proxy.send_event(Message::Menu(event));
    })));
    let (ask_worker, requests) = channel();
    let worker_proxy = event_loop.create_proxy();
    let settings = load_settings();
    let history = history_folder().map(History::new);
    std::thread::spawn(move || worker::poll_forever(worker_proxy, requests, settings, history));

    let mut shell = Shell {
        tray: None,
        shown: None,
        settings,
        ask_worker,
        saved: settings,
        closing: Closing::default(),
    };
    event_loop.run(move |event, _, control_flow| {
        *control_flow = match (shell.on_event(event), shell.closing.deadline()) {
            (Some(code), _) => ControlFlow::ExitWithCode(code),
            (None, Some(deadline)) => ControlFlow::WaitUntil(deadline),
            (None, None) => ControlFlow::Wait,
        };
    });
}
