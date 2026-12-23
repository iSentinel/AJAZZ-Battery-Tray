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
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// Menu command: read the battery now.
const REFRESH_ID: &str = "refresh";
/// Menu command: close the program.
const QUIT_ID: &str = "quit";

/// Messages delivered to the main thread.
enum Message {
    /// The worker has a new picture of the world.
    Update(View),
    /// The user picked a menu command.
    Menu(MenuEvent),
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
fn poll_forever(proxy: EventLoopProxy<Message>, refresh: Receiver<()>) {
    let mut service = Service::new();
    let mut hid = None;
    let interval = Duration::from_secs(u64::from(DEFAULT_INTERVAL));
    loop {
        let view = read_view(&mut service, &mut hid);
        if proxy.send_event(Message::Update(view)).is_err() {
            return;
        }
        if refresh.recv_timeout(interval) == Err(RecvTimeoutError::Disconnected) {
            return;
        }
    }
}

/// Build the menu: one gray line per device, then the commands.
fn build_menu(view: &View) -> Option<Menu> {
    let menu = Menu::new();
    for line in &view.lines {
        menu.append(&MenuItem::new(line, false, None)).ok()?;
    }
    let version = concat!("ajazz-tray ", env!("CARGO_PKG_VERSION"), " (experiment)");
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&MenuItem::new(version, false, None)).ok()?;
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
fn show(tray: &TrayIcon, view: &View) {
    if let Some(icon) = build_icon(view) {
        let _ = tray.set_icon(Some(icon));
    }
    let _ = tray.set_tooltip(Some(&view.tooltip));
    if let Some(menu) = build_menu(view) {
        tray.set_menu(Some(Box::new(menu)));
    }
}

/// Create the tray icon with a "starting" look.
fn create_tray() -> Option<TrayIcon> {
    let first = build_view(&[], Some("reading the battery..."));
    let tray = TrayIconBuilder::new()
        .with_icon(build_icon(&first)?)
        .with_menu(Box::new(build_menu(&first)?))
        .with_tooltip(&first.tooltip)
        .build()
        .ok()?;
    Some(tray)
}

/// Run the tray until the user picks "Quit".
pub fn run() {
    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    let menu_proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = menu_proxy.send_event(Message::Menu(event));
    })));
    let (ask_refresh, refresh) = channel();
    let worker_proxy = event_loop.create_proxy();
    std::thread::spawn(move || poll_forever(worker_proxy, refresh));

    let mut tray: Option<TrayIcon> = None;
    let mut shown: Option<View> = None;
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                tray = create_tray();
                if tray.is_none() {
                    *control_flow = ControlFlow::ExitWithCode(1);
                }
            }
            // Redraw only when something really changed.
            Event::UserEvent(Message::Update(view)) if shown.as_ref() != Some(&view) => {
                if let Some(tray) = &tray {
                    show(tray, &view);
                }
                shown = Some(view);
            }
            Event::UserEvent(Message::Menu(event)) if event.id == QUIT_ID => {
                // Dropping the icon removes it from the tray at once.
                tray = None;
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(Message::Menu(event)) if event.id == REFRESH_ID => {
                let _ = ask_refresh.send(());
            }
            _ => {}
        }
    });
}
