//! The Windows part: owns the tray icon and its menu.
//!
//! Two threads work together:
//!
//! - the main thread runs the window system loop and updates the icon;
//! - a worker thread reads the battery every 30 seconds (or as often as
//!   chosen in the menu), so a slow or stuck device can never freeze the
//!   icon or the menu.
//!
//! The worker sends a ready [`View`] to the main thread. All decisions
//! (what to show) are made by `ajazz-service`, `ajazz-core` and the
//! display rules of this crate, which are tested without Windows.

use ajazz_core::schedule::ALLOWED_INTERVALS;
use ajazz_hid::system::SystemHid;
use ajazz_service::{DeviceUpdate, Service};
use ajazz_tray::icon::{render, SIZE};
use ajazz_tray::notice::{notice_for, save_failed, Notice};
use ajazz_tray::request::{wait_for_settings, Request};
use ajazz_tray::settings::Settings;
use ajazz_tray::view::{build_view, View};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tauri_winrt_notification::Toast;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// Menu command: read the battery now.
const REFRESH_ID: &str = "refresh";
/// Menu switch: also read the AULA L99 keyboard.
const AULA_ID: &str = "aula-l99";
/// Start of the id of each "read every N seconds" menu choice.
const INTERVAL_ID_PREFIX: &str = "interval-";
/// Menu command: close the program.
const QUIT_ID: &str = "quit";

/// Messages delivered to the main thread.
enum Message {
    /// The worker has a new picture of the world.
    Update(View),
    /// Something happened that deserves a pop-up.
    Notify(Notice),
    /// The user picked a menu command.
    Menu(MenuEvent),
}

/// Read the battery once. Returns what to show and the pop-ups to raise.
///
/// `hid` is opened on first use and kept; if opening fails, it is tried
/// again at the next reading.
fn read_view(service: &mut Service, hid: &mut Option<SystemHid>) -> (View, Vec<Notice>) {
    let problem =
        |service: &Service, text: &str| (build_view(&service.states(), Some(text)), vec![]);
    if hid.is_none() {
        match SystemHid::new() {
            Ok(opened) => *hid = Some(opened),
            Err(error) => return problem(service, &error.to_string()),
        }
    }
    let Some(backend) = hid.as_ref() else {
        return problem(service, "HID system is not available");
    };
    match service.poll(backend, &std::thread::sleep) {
        Ok(updates) => (build_view(&service.states(), None), notices(&updates)),
        Err(error) => problem(service, &error.to_string()),
    }
}

/// The pop-ups for everything one poll changed.
fn notices(updates: &[DeviceUpdate]) -> Vec<Notice> {
    let mut found = Vec::new();
    for update in updates {
        let events = update.events.iter();
        found.extend(events.filter_map(|event| notice_for(&update.name, *event)));
    }
    found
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

/// Worker thread: read the battery now, then at the chosen interval or
/// when the user asks. Stops when the main thread is gone.
fn poll_forever(proxy: EventLoopProxy<Message>, requests: Receiver<Request>, start: Settings) {
    let mut service = Service::new();
    let mut hid = None;
    let mut settings = start;
    loop {
        service.set_aula_l99(settings.aula_l99);
        let interval = Duration::from_secs(u64::from(settings.interval));
        let (view, notices) = read_view(&mut service, &mut hid);
        let mut messages = vec![Message::Update(view)];
        messages.extend(notices.into_iter().map(Message::Notify));
        for message in messages {
            if proxy.send_event(message).is_err() {
                return;
            }
        }
        // Requests that piled up during the reading are taken together;
        // only the newest settings are used for the next reading.
        match wait_for_settings(&requests, interval, settings) {
            Some(newest) => settings = newest,
            None => return,
        }
    }
}

/// Add the choices that are remembered: keyboard switch and interval.
fn append_settings(menu: &Menu, settings: Settings) -> Option<()> {
    // Off by default: other AULA keyboards share the dongle's USB IDs.
    let aula_text = "Also read AULA L99 keyboard (05AC:024F)";
    let aula = CheckMenuItem::with_id(AULA_ID, aula_text, true, settings.aula_l99, None);
    menu.append(&aula).ok()?;
    for seconds in ALLOWED_INTERVALS {
        let id = format!("{INTERVAL_ID_PREFIX}{seconds}");
        let text = format!("Read every {seconds} seconds");
        let chosen = settings.interval == seconds;
        menu.append(&CheckMenuItem::with_id(id, text, true, chosen, None))
            .ok()?;
    }
    menu.append(&PredefinedMenuItem::separator()).ok()
}

/// Build the menu: one gray line per device, the settings, the commands.
fn build_menu(view: &View, settings: Settings) -> Option<Menu> {
    let menu = Menu::new();
    for line in &view.lines {
        menu.append(&MenuItem::new(line, false, None)).ok()?;
    }
    let version = concat!("ajazz-tray ", env!("CARGO_PKG_VERSION"), " (experiment)");
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&MenuItem::new(version, false, None)).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    append_settings(&menu, settings)?;
    menu.append(&MenuItem::with_id(REFRESH_ID, "Refresh now", true, None))
        .ok()?;
    menu.append(&MenuItem::with_id(QUIT_ID, "Quit", true, None))
        .ok()?;
    Some(menu)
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
    if let Some(menu) = build_menu(view, settings) {
        tray.set_menu(Some(Box::new(menu)));
    }
}

/// Create the tray icon with a "starting" look.
fn create_tray(settings: Settings) -> Option<TrayIcon> {
    let first = build_view(&[], Some("reading the battery..."));
    let tray = TrayIconBuilder::new()
        .with_icon(build_icon(&first)?)
        .with_menu(Box::new(build_menu(&first, settings)?))
        .with_tooltip(&first.tooltip)
        .build()
        .ok()?;
    Some(tray)
}

/// Where the settings file lives: `%APPDATA%\ajazz-tray\settings.txt`.
fn settings_path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("ajazz-tray").join("settings.txt"))
}

/// Read the saved settings; defaults when there is no readable file.
fn load_settings() -> Settings {
    settings_path().map_or_else(Settings::default, |path| Settings::load(&path))
}

/// Save the settings. Returns false when they could not be saved.
fn save_settings(settings: Settings) -> bool {
    settings_path().is_some_and(|path| settings.save(&path).is_ok())
}

/// What the main thread remembers between events.
struct Shell {
    /// The tray icon; `None` before start and after "Quit".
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
        if event.id == QUIT_ID {
            // Dropping the icon removes it from the tray at once.
            self.tray = None;
            return true;
        }
        if event.id == REFRESH_ID {
            let _ = self.ask_worker.send(Request::Refresh);
            return false;
        }
        let mut chosen = self.settings;
        if event.id == AULA_ID {
            chosen.aula_l99 = !chosen.aula_l99;
        }
        let interval = event.id.as_ref().strip_prefix(INTERVAL_ID_PREFIX);
        if let Some(seconds) = interval.and_then(|text| text.parse().ok()) {
            chosen.interval = seconds;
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
            // Tell the user, above all when the file still says that the
            // keyboard is on although it was just turned off.
            notify(&save_failed(self.saved.aula_l99 && !chosen.aula_l99));
        }
        let _ = self.ask_worker.send(Request::Apply(chosen));
    }
}

/// Run the tray until the user picks "Quit".
pub fn run() {
    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let menu_proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = menu_proxy.send_event(Message::Menu(event));
    })));
    let (ask_worker, requests) = channel();
    let worker_proxy = event_loop.create_proxy();
    let settings = load_settings();
    std::thread::spawn(move || poll_forever(worker_proxy, requests, settings));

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
