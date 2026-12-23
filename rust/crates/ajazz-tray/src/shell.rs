//! The Windows part: owns the tray icon and its menu.
//!
//! Two threads work together:
//!
//! - the main thread runs the window system loop and updates the icon;
//! - a worker thread reads the battery every 30 seconds, so a slow or
//!   stuck device can never freeze the icon or the menu.
//!
//! The worker sends a ready [`View`] to the main thread. All decisions
//! (what to show) are made by `ajazz-service`, `ajazz-core` and the
//! display rules of this crate, which are tested without Windows.

use ajazz_core::schedule::DEFAULT_INTERVAL;
use ajazz_hid::system::SystemHid;
use ajazz_service::Service;
use ajazz_tray::icon::{render, SIZE};
use ajazz_tray::view::{build_view, View};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// Menu command: read the battery now.
const REFRESH_ID: &str = "refresh";
/// Menu switch: also read the AULA L99 keyboard.
const AULA_ID: &str = "aula-l99";
/// Menu command: close the program.
const QUIT_ID: &str = "quit";

/// Messages delivered to the main thread.
enum Message {
    /// The worker has a new picture of the world.
    Update(View),
    /// The user picked a menu command.
    Menu(MenuEvent),
}

/// Requests from the menu to the worker thread.
enum Request {
    /// Read the battery now.
    Refresh,
    /// Turn reading of the AULA L99 keyboard on or off, then read now.
    SetAula(bool),
}

/// Read the battery once and describe the result.
///
/// `hid` is opened on first use and kept; if opening fails, it is tried
/// again at the next reading.
fn read_view(service: &mut Service, hid: &mut Option<SystemHid>) -> View {
    if hid.is_none() {
        match SystemHid::new() {
            Ok(opened) => *hid = Some(opened),
            Err(error) => return build_view(&service.states(), Some(&error.to_string())),
        }
    }
    let Some(backend) = hid.as_ref() else {
        return build_view(&service.states(), Some("HID system is not available"));
    };
    match service.poll(backend, &std::thread::sleep) {
        Ok(_) => build_view(&service.states(), None),
        Err(error) => build_view(&service.states(), Some(&error.to_string())),
    }
}

/// Worker thread: read the battery now, then every 30 seconds or when
/// the user asks. Stops when the main thread is gone.
fn poll_forever(proxy: EventLoopProxy<Message>, requests: Receiver<Request>) {
    let mut service = Service::new();
    let mut hid = None;
    let interval = Duration::from_secs(u64::from(DEFAULT_INTERVAL));
    loop {
        let view = read_view(&mut service, &mut hid);
        if proxy.send_event(Message::Update(view)).is_err() {
            return;
        }
        match requests.recv_timeout(interval) {
            Ok(Request::SetAula(enabled)) => service.set_aula_l99(enabled),
            Ok(Request::Refresh) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Build the menu: one gray line per device, then the commands.
/// `with_aula` is the state of the AULA L99 switch.
fn build_menu(view: &View, with_aula: bool) -> Option<Menu> {
    let menu = Menu::new();
    for line in &view.lines {
        menu.append(&MenuItem::new(line, false, None)).ok()?;
    }
    let version = concat!("ajazz-tray ", env!("CARGO_PKG_VERSION"), " (experiment)");
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&MenuItem::new(version, false, None)).ok()?;
    // Off by default: other AULA keyboards share the dongle's USB IDs.
    let aula_text = "Also read AULA L99 keyboard (05AC:024F)";
    let aula = CheckMenuItem::with_id(AULA_ID, aula_text, true, with_aula, None);
    menu.append(&aula).ok()?;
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
fn show(tray: &TrayIcon, view: &View, with_aula: bool) {
    if let Some(icon) = build_icon(view) {
        let _ = tray.set_icon(Some(icon));
    }
    let _ = tray.set_tooltip(Some(&view.tooltip));
    if let Some(menu) = build_menu(view, with_aula) {
        tray.set_menu(Some(Box::new(menu)));
    }
}

/// Create the tray icon with a "starting" look.
fn create_tray() -> Option<TrayIcon> {
    let first = build_view(&[], Some("reading the battery..."));
    let tray = TrayIconBuilder::new()
        .with_icon(build_icon(&first)?)
        .with_menu(Box::new(build_menu(&first, false)?))
        .with_tooltip(&first.tooltip)
        .build()
        .ok()?;
    Some(tray)
}

/// What the main thread remembers between events.
struct Shell {
    /// The tray icon; `None` before start and after "Quit".
    tray: Option<TrayIcon>,
    /// The view on screen now, to skip redrawing when nothing changed.
    shown: Option<View>,
    /// State of the AULA L99 switch in the menu.
    with_aula: bool,
    /// Sends menu requests to the worker thread.
    ask_worker: Sender<Request>,
}

impl Shell {
    /// Show a new view, unless the same one is already on screen.
    fn update(&mut self, view: View) {
        if self.shown.as_ref() == Some(&view) {
            return;
        }
        if let Some(tray) = &self.tray {
            show(tray, &view, self.with_aula);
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
        }
        if event.id == AULA_ID {
            self.with_aula = !self.with_aula;
            // Forget what is shown so the menu is rebuilt with the new mark.
            self.shown = None;
            let _ = self.ask_worker.send(Request::SetAula(self.with_aula));
        }
        false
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
    std::thread::spawn(move || poll_forever(worker_proxy, requests));

    let mut shell = Shell {
        tray: None,
        shown: None,
        with_aula: false,
        ask_worker,
    };
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                shell.tray = create_tray();
                if shell.tray.is_none() {
                    *control_flow = ControlFlow::ExitWithCode(1);
                }
            }
            Event::UserEvent(Message::Update(view)) => shell.update(view),
            Event::UserEvent(Message::Menu(event)) if shell.on_menu(&event) => {
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
