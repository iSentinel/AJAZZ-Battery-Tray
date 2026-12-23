//! The Windows part: owns the tray icon and its menu.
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
mod system;
mod worker;

use ajazz_tray::icon::{render, SIZE};
use ajazz_tray::notice::{save_failed, Notice};
use ajazz_tray::request::Request;
use ajazz_tray::settings::Settings;
use ajazz_tray::texts::{text, Language, Text};
use ajazz_tray::view::{build_view, View};
use menu::{build_menu, Choice};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tauri_winrt_notification::Toast;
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
}

/// The language to use: the chosen one, or the language of Windows.
pub(crate) fn language_of(settings: Settings) -> Language {
    settings.language.unwrap_or_else(system::language)
}

/// Show a Windows notification. The program has no installer yet, so the
/// notification is sent under the identity of Windows PowerShell, which
/// every Windows has; that name appears as the sender. A failure is
/// ignored: the icon still shows the state.
fn notify(notice: &Notice) {
    let toast = Toast::new(Toast::POWERSHELL_APP_ID)
        .title(&notice.title)
        .text1(&notice.body);
    let _ = toast.show();
}

/// The icon picture for a view.
fn build_icon(view: &View) -> Option<Icon> {
    let side = u32::try_from(SIZE).ok()?;
    Icon::from_rgba(render(view.badge), side, side).ok()
}

/// Put a new view on the tray icon. Parts that fail are left as they
/// were; the next update tries again.
fn show(tray: &TrayIcon, view: &View, settings: Settings) {
    if let Some(icon) = build_icon(view) {
        let _ = tray.set_icon(Some(icon));
    }
    let _ = tray.set_tooltip(Some(&view.tooltip));
    if let Some(menu) = build_menu(view, settings, system::starts_with_windows()) {
        tray.set_menu(Some(Box::new(menu)));
    }
}

/// Create the tray icon with a "starting" look.
fn create_tray(settings: Settings) -> Option<TrayIcon> {
    let language = language_of(settings);
    let first = build_view(&[], Some(text(language, Text::Reading)), language);
    let menu = build_menu(&first, settings, system::starts_with_windows())?;
    let tray = TrayIconBuilder::new()
        .with_icon(build_icon(&first)?)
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

    /// React to a menu command. Returns true when the program must stop.
    fn on_menu(&mut self, event: &MenuEvent) -> bool {
        let mut chosen = self.settings;
        match menu::choice_of(event.id.as_ref()) {
            Some(Choice::Quit) => {
                // Dropping the icon removes it from the tray at once.
                self.tray = None;
                return true;
            }
            Some(Choice::Refresh) => {
                let _ = self.ask_worker.send(Request::Refresh);
                return false;
            }
            Some(Choice::ToggleKeyboard) => chosen.aula_l99 = !chosen.aula_l99,
            Some(Choice::Interval(seconds)) => chosen.interval = seconds,
            Some(Choice::Language(language)) => chosen.language = language,
            Some(Choice::ToggleStartWithWindows) => {
                system::set_starts_with_windows(!system::starts_with_windows());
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
        if system::save_settings(chosen) {
            self.saved = chosen;
        } else {
            // Tell the user, above all when the file still says that the
            // keyboard is on although it was just turned off.
            let keyboard_returns = self.saved.aula_l99 && !chosen.aula_l99;
            notify(&save_failed(keyboard_returns, language_of(chosen)));
        }
        let _ = self.ask_worker.send(Request::Apply(chosen));
    }
}

/// Run the tray until the user picks "Exit".
pub fn run() {
    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let menu_proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = menu_proxy.send_event(Message::Menu(event));
    })));
    let (ask_worker, requests) = channel();
    let worker_proxy = event_loop.create_proxy();
    let settings = system::load_settings();
    std::thread::spawn(move || worker::poll_forever(worker_proxy, requests, settings));

    let mut shell = Shell {
        tray: None,
        shown: None,
        settings,
        ask_worker,
        saved: settings,
    };
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                shell.tray = create_tray(shell.settings);
                if shell.tray.is_none() {
                    *control_flow = ControlFlow::ExitWithCode(1);
                }
            }
            Event::UserEvent(Message::Update(view)) => shell.update(view),
            Event::UserEvent(Message::Notify(notice)) => notify(&notice),
            Event::UserEvent(Message::Menu(event)) if shell.on_menu(&event) => {
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
