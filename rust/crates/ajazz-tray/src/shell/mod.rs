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

mod commands;
mod menu;
mod pages;
#[cfg_attr(windows, path = "system_windows.rs")]
#[cfg_attr(target_os = "macos", path = "system_macos.rs")]
#[cfg_attr(target_os = "linux", path = "system_linux.rs")]
mod system;
mod window;
mod window_host;
mod worker;

pub(crate) use window::run as run_window;
pub(crate) use window_host::WINDOW_ARGUMENT;

use ajazz_tray::backup::{copy_files, CopyError};
use ajazz_tray::closing::Closing;
use ajazz_tray::history::History;
use ajazz_tray::icon::{render, IconColor, SIZE};
use ajazz_tray::local_api::{access_text, hex, PORT};
use ajazz_tray::local_server::{ApiServer, Store};
use ajazz_tray::names::{rename, toggle_icon};
use ajazz_tray::notice::{
    already_running, api_result, copy_restored, copy_saved, names_failed, save_failed,
    screen_not_restored, start_failed, update_result, update_waiting, window_failed, ComesBack,
    Notice,
};
use ajazz_tray::report_file::replace_private;
use ajazz_tray::request::Request;
use ajazz_tray::settings::Settings;
use ajazz_tray::silence::Silence;
use ajazz_tray::single::{claim, Claim};
use ajazz_tray::texts::{text, Language, Text};
use ajazz_tray::updates::{compare, fetch, DailyLook, Outcome};
use ajazz_tray::view::{build_view, silent_view, View};
use ajazz_tray::window_link::{Snapshot, TO_FRONT};
use commands::{choice_of, Choice};
use menu::build_menu;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopBuilder, EventLoopProxy};
use tray_icon::menu::MenuEvent;
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};
use window_host::WindowHost;

/// Messages delivered to the main thread.
pub(crate) enum Message {
    /// The worker has a new picture of the world.
    Update(View),
    /// Something happened that deserves a pop-up.
    Notify(Notice),
    /// The user picked a menu command.
    Menu(MenuEvent),
    /// The user clicked the line or button with this id in the window.
    Chosen(String),
    /// The window is gone; `failed` when it could not be shown.
    WindowClosed {
        /// False when the user closed it.
        failed: bool,
    },
    /// The user double-clicked the icon (only Windows reports this).
    DoubleClicked,
    /// The look for a newer version has ended.
    UpdateChecked(Outcome),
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

/// Where the page with the battery chart is saved: next to the settings
/// file.
pub(crate) fn chart_path() -> Option<PathBuf> {
    Some(settings_path()?.with_file_name("battery-chart.html"))
}

/// `count` random bytes from the system as hexadecimal letters, or
/// `None` when the system gives none.
pub(crate) fn random_hex(count: usize) -> Option<String> {
    let mut bytes = vec![0u8; count];
    getrandom::fill(&mut bytes).ok()?;
    Some(hex(&bytes))
}

/// Where the address and the token of the local API are written while
/// it is on: next to the settings file.
fn api_access_path() -> Option<PathBuf> {
    Some(settings_path()?.with_file_name("local-api.txt"))
}

/// The folder of the settings in use and, inside it, the folder
/// `settings-copy` where their copy is kept.
fn live_and_copy() -> Option<(PathBuf, PathBuf)> {
    let live = settings_path()?.parent()?.to_path_buf();
    let copy = live.join("settings-copy");
    Some((live, copy))
}

/// Save a copy of the settings and the device names, show its folder
/// and say how it went. The settings in use are written to their file
/// first, so there is something to copy even before the first change.
/// Returns false: the program goes on.
fn save_copy(settings: Settings) -> bool {
    let written = save_settings(settings);
    let folders = live_and_copy().filter(|_| written);
    // The settings were just written, so there is always a file.
    let saved = folders
        .ok_or(CopyError::Unchanged)
        .and_then(|(live, copy)| copy_files(&live, &copy).map(|_| copy));
    if let Ok(folder) = &saved {
        system::open_folder(folder);
    }
    let shown = saved.map(|folder| folder.display().to_string());
    let shown = shown.as_deref().map_err(|error| *error);
    system::notify(&copy_saved(shown, language_of(settings)));
    false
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
fn show(tray: &TrayIcon, view: &View, now: &Snapshot, all_settings: bool) {
    if let Some(icon) = build_icon(view, now.settings.icon_color) {
        let _ = tray.set_icon(Some(icon));
    }
    let _ = tray.set_tooltip(Some(&view.tooltip));
    if let Some(menu) = build_menu(&view.lines, now, all_settings) {
        tray.set_menu(Some(Box::new(menu)));
    }
}

/// Turn starting at sign-in on or off, and say so when that failed.
fn toggle_startup(language: Language) {
    let now = system::starts_at_sign_in().unwrap_or(false);
    if !system::set_starts_at_sign_in(!now) {
        system::notify(&start_failed(language));
    }
}

/// Create the tray icon with a "starting" look.
fn create_tray(settings: Settings) -> Option<TrayIcon> {
    let language = language_of(settings);
    let first = build_view(&[], Some(text(language, Text::Reading)), language);
    let menu = build_menu(
        &first.lines,
        &Snapshot::new(&first, settings, None, false),
        false,
    )?;
    let tray = TrayIconBuilder::new()
        .with_icon(build_icon(&first, settings.icon_color)?)
        .with_menu(Box::new(menu))
        // On Windows an open menu would swallow the double click.
        .with_menu_on_left_click(!cfg!(windows))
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
    /// True when the next view is drawn even if it is the same one.
    redraw: bool,
    /// The program window while it is open.
    window: Option<WindowHost>,
    /// Set once the window could not be shown: the icon menu then holds
    /// every setting.
    all_in_menu: bool,
    /// The choices made in the menu; saved to a file on every change.
    settings: Settings,
    /// Sends menu requests to the worker thread.
    ask_worker: Sender<Request>,
    /// The settings the file holds now (the last ones that were saved).
    saved: Settings,
    /// Set after "Exit": the moment the program closes at the latest,
    /// even if the worker has not answered by then.
    closing: Closing,
    /// Notices when a blocked device keeps the worker from reading.
    silence: Silence,
    /// The latest battery values for the local API.
    store: Store,
    /// The local API listener while it is turned on. It is never
    /// started by itself: only by the menu, and only until "Exit".
    api: Option<ApiServer>,
    /// Brings messages of helper threads back to the main thread.
    messages: EventLoopProxy<Message>,
    /// True while a look for a newer version is running.
    checking: bool,
    /// True when the user asked for the look that is running.
    asked: bool,
    /// Plans the daily look for a newer version.
    daily: DailyLook,
}

impl Shell {
    /// Show a new view, unless the same one is already on screen.
    fn update(&mut self, view: View) {
        if self.shown.as_ref() == Some(&view) && !self.redraw {
            return;
        }
        self.redraw = false;
        if let Some(tray) = &self.tray {
            show(tray, &view, &self.snapshot(&view), self.all_in_menu);
        }
        self.shown = Some(view);
        self.tell_window();
    }

    /// Everything the menu and the window show for `view`.
    fn snapshot(&self, view: &View) -> Snapshot {
        let startup = system::starts_at_sign_in();
        Snapshot::new(view, self.settings, startup, self.api.is_some())
    }

    /// Send the present state to the window, if it is open.
    fn tell_window(&self) {
        if let (Some(window), Some(view)) = (&self.window, &self.shown) {
            window.send(self.snapshot(view).to_block());
        }
    }

    /// Open the window, or bring the open one to the front. Returns
    /// false: the program goes on.
    fn open_window(&mut self) -> bool {
        if let Some(window) = &self.window {
            window.send(TO_FRONT.to_owned());
            return false;
        }
        match WindowHost::open(self.messages.clone()) {
            Ok(window) => self.window = Some(window),
            Err(_) => return self.window_closed(true),
        }
        self.tell_window();
        false
    }

    /// The window is gone. When it could not be shown, the settings
    /// move into the icon menu. Returns false: the program goes on.
    fn window_closed(&mut self, failed: bool) -> bool {
        self.window = None;
        if !failed || self.closing.is_closing() {
            return false;
        }
        self.all_in_menu = true;
        self.redraw = true;
        system::notify(&window_failed(language_of(self.settings)));
        self.ask(Request::Refresh)
    }

    /// The time between two readings, as chosen in the menu.
    fn interval(&self) -> Duration {
        Duration::from_secs(u64::from(self.settings.interval))
    }

    /// The next moment something must be checked: whether closing took
    /// too long or, before "Exit", whether the readings have stopped.
    fn deadline(&self) -> Option<Instant> {
        let silent = || self.silence.deadline(self.interval());
        self.closing.deadline().or_else(silent)
    }

    /// Say so on the icon when no reading ended for a long time.
    fn check_silence(&mut self) {
        let interval = self.interval();
        if self.closing.is_closing() || !self.silence.is_too_long(Instant::now(), interval) {
            return;
        }
        let language = language_of(self.settings);
        let starting = build_view(&[], Some(text(language, Text::Reading)), language);
        let last = self.shown.as_ref().unwrap_or(&starting);
        self.update(silent_view(last, language));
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
        self.window = None;
        self.stop_api();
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
                self.check_silence();
                self.closing.timed_out(Instant::now()) && self.finish(false)
            }
            Event::UserEvent(Message::Update(view)) => {
                let now = Instant::now();
                self.silence.end(now);
                self.update(view);
                let due = self.daily.is_due(self.settings.daily_updates, now);
                due && self.check_updates(false)
            }
            Event::UserEvent(Message::Notify(notice)) => {
                system::notify(&notice);
                false
            }
            // Menu commands that were waiting behind "Exit" are dropped.
            Event::UserEvent(Message::Menu(_)) if self.closing.is_closing() => false,
            Event::UserEvent(Message::Chosen(_)) if self.closing.is_closing() => false,
            Event::UserEvent(Message::Menu(event)) => self.choose(event.id.as_ref()),
            Event::UserEvent(Message::Chosen(id)) => self.choose(&id),
            Event::UserEvent(Message::WindowClosed { failed }) => self.window_closed(failed),
            Event::UserEvent(Message::DoubleClicked) => self.ask(Request::Refresh),
            Event::UserEvent(Message::UpdateChecked(outcome)) => self.show_update(&outcome),
            Event::UserEvent(Message::Finished { restored }) => self.finish(restored),
            _ => false,
        };
        close_now.then_some(0)
    }

    /// Turn the local API off and remove the file with its token.
    fn stop_api(&mut self) {
        if self.api.take().is_some() {
            if let Some(file) = api_access_path() {
                let _ = std::fs::remove_file(file);
            }
        }
    }

    /// Start the local API and write the file with its address and
    /// token. Returns the path of that file, or `None` (with the API
    /// off again) when either step failed.
    fn start_api(&mut self) -> Option<PathBuf> {
        let token = random_hex(32)?;
        let file = api_access_path()?;
        let server = ApiServer::start(Arc::clone(&self.store), token.clone(), PORT).ok()?;
        replace_private(&file, access_text(&token).as_bytes()).ok()?;
        self.api = Some(server);
        Some(file)
    }

    /// The menu switch of the local API: turn it off, or turn it on,
    /// open the file with the address and the token, and say where it
    /// is. Returns false: the program goes on.
    fn toggle_api(&mut self) -> bool {
        if self.api.is_some() {
            self.stop_api();
        } else {
            let file = self.start_api();
            if let Some(file) = &file {
                system::open_text_file(file);
            }
            let shown = file.as_ref().map(|file| file.display().to_string());
            system::notify(&api_result(shown.as_deref(), language_of(self.settings)));
        }
        // Draw the menu again with the new mark.
        self.redraw = true;
        self.tell_window();
        self.ask(Request::Refresh)
    }

    /// Bring the settings and the device names back from the copy,
    /// use them at once and say how it went. Returns false: the
    /// program goes on.
    fn restore_copy(&mut self) -> bool {
        let folders = live_and_copy().ok_or(CopyError::Unchanged);
        let files = folders.and_then(|(live, copy)| copy_files(&copy, &live));
        // After a change, also one that stopped half-way, the files
        // are read again so the program uses what is on the disk.
        if !matches!(files, Ok(0) | Err(CopyError::Unchanged)) {
            self.apply(load_settings());
        }
        system::notify(&copy_restored(files, language_of(self.settings)));
        false
    }

    /// Look for a newer version on a helper thread, so a slow network
    /// never holds up the menu. A click while one look is still running
    /// starts no second one. `asked` is false for the daily look.
    /// Returns false: the program goes on.
    fn check_updates(&mut self, asked: bool) -> bool {
        self.asked |= asked;
        if !self.checking {
            self.checking = true;
            let messages = self.messages.clone();
            std::thread::spawn(move || {
                let listing = system::curl().and_then(fetch);
                let outcome = compare(env!("CARGO_PKG_VERSION"), listing.as_deref());
                let _ = messages.send_event(Message::UpdateChecked(outcome));
            });
        }
        false
    }

    /// Say what the look for a newer version found and open the page
    /// of a newer one. The daily look only tells about a version that
    /// is new to the user and opens nothing. Returns false: the program
    /// goes on.
    fn show_update(&mut self, outcome: &Outcome) -> bool {
        self.checking = false;
        let asked = std::mem::take(&mut self.asked);
        let is_news = self.daily.is_news(outcome, Instant::now());
        if self.closing.is_closing() {
            return false;
        }
        let language = language_of(self.settings);
        if asked {
            system::notify(&update_result(outcome, language));
        }
        match outcome {
            Outcome::Newer { page, .. } if asked => system::open_page(page),
            Outcome::Newer { version, .. } if is_news && self.settings.daily_updates => {
                system::notify(&update_waiting(version, language));
            }
            _ => {}
        }
        false
    }

    /// Change the names file with `change` and read again, so it shows at
    /// once. Returns false: the program goes on.
    fn change_names(&self, change: impl FnOnce(&Path) -> std::io::Result<()>) -> bool {
        let written = names_path().is_some_and(|path| change(&path).is_ok());
        if !written {
            system::notify(&names_failed(language_of(self.settings)));
        }
        self.ask(Request::Refresh)
    }

    /// Give a device an own name. Returns false: the program goes on.
    fn rename(&self, device: &str, name: &str) -> bool {
        self.change_names(|path| rename(path, device, name))
    }

    /// Show a device on the icon or leave it out. Returns false: the
    /// program goes on.
    fn toggle_on_icon(&self, device: &str) -> bool {
        self.change_names(|path| toggle_icon(path, device))
    }

    /// Pass a request on to the worker. Returns false, the answer of
    /// [`Shell::choose`] for "the program goes on".
    fn ask(&self, request: Request) -> bool {
        let _ = self.ask_worker.send(request);
        false
    }

    /// React to a click in the menu or the window. Returns true when the
    /// program must stop.
    fn choose(&mut self, id: &str) -> bool {
        let mut chosen = self.settings;
        match choice_of(id) {
            Some(Choice::Quit) => return self.close(),
            Some(Choice::OpenWindow) => return self.open_window(),
            Some(Choice::Refresh) => return self.ask(Request::Refresh),
            Some(Choice::OpenHistory) => {
                open_history();
                return false;
            }
            Some(Choice::SyncClockNow) => return self.ask(Request::SyncClock),
            Some(Choice::SaveReport) => return self.ask(Request::SaveReport),
            Some(Choice::ShowChart) => return self.ask(Request::ShowChart),
            Some(Choice::Rename(device, name)) => return self.rename(&device, &name),
            Some(Choice::ToggleOnIcon(device)) => return self.toggle_on_icon(&device),
            Some(Choice::EditNames) => return self.ask(Request::EditNames),
            Some(Choice::ToggleApi) => return self.toggle_api(),
            Some(Choice::SaveCopy) => return save_copy(chosen),
            Some(Choice::RestoreCopy) => return self.restore_copy(),
            Some(Choice::CheckUpdates) => return self.check_updates(true),
            Some(Choice::Toggle(switch)) => {
                let state = switch(&mut chosen);
                *state = !*state;
            }
            Some(Choice::Interval(seconds)) => chosen.interval = seconds,
            Some(Choice::Screen(mode)) => chosen.dock_screen = mode,
            Some(Choice::Color(color)) => chosen.icon_color = color,
            Some(Choice::ToggleAlert(limit)) => {
                let enabled = chosen.alerts.is_enabled(limit);
                chosen.alerts = chosen.alerts.with(limit, !enabled);
            }
            Some(Choice::Language(language)) => chosen.language = language,
            Some(Choice::ToggleStartWithWindows) => toggle_startup(language_of(chosen)),
            None => return false,
        }
        self.apply(chosen);
        false
    }

    /// Start using new settings: remember, save and tell the worker.
    fn apply(&mut self, chosen: Settings) {
        // The menu is rebuilt even when nothing changed: Windows has
        // already flipped the mark of the clicked line by itself.
        self.redraw = true;
        self.settings = chosen;
        self.tell_window();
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

/// Run the tray until the user picks "Exit". A second copy only says
/// that the program is running already, and ends.
pub fn run() {
    // Kept until the program ends: it holds the lock.
    let _only = match settings_path().map(|path| claim(&path.with_file_name("running.lock"))) {
        Some(Claim::AlreadyRunning) => {
            system::notify(&already_running(language_of(load_settings())));
            return;
        }
        other => other,
    };
    run_event_loop();
}

/// True for a double click on the icon with the left mouse button.
fn is_double_click(event: &TrayIconEvent) -> bool {
    let left = MouseButton::Left;
    matches!(event, TrayIconEvent::DoubleClick { button, .. } if *button == left)
}

/// Bring menu commands and double clicks on the icon to the main thread.
fn forward_clicks(event_loop: &EventLoop<Message>) {
    let menu_proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = menu_proxy.send_event(Message::Menu(event));
    })));
    let click_proxy = event_loop.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if is_double_click(&event) {
            let _ = click_proxy.send_event(Message::DoubleClicked);
        }
    }));
}

/// Start the worker and the window system loop; never returns.
fn run_event_loop() {
    let mut event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    system::prepare(&mut event_loop);
    forward_clicks(&event_loop);
    let (ask_worker, requests) = channel();
    let worker_proxy = event_loop.create_proxy();
    let settings = load_settings();
    let history = history_folder().map(History::new);
    let store = Store::default();
    let files = (history, Arc::clone(&store));
    std::thread::spawn(move || worker::poll_forever(worker_proxy, requests, settings, files));

    let mut shell = Shell {
        tray: None,
        shown: None,
        redraw: false,
        window: None,
        all_in_menu: false,
        settings,
        ask_worker,
        saved: settings,
        closing: Closing::default(),
        silence: Silence::new(Instant::now()),
        store,
        api: None,
        messages: event_loop.create_proxy(),
        checking: false,
        asked: false,
        daily: DailyLook::default(),
    };
    event_loop.run(move |event, _, control_flow| {
        *control_flow = match (shell.on_event(event), shell.deadline()) {
            (Some(code), _) => ControlFlow::ExitWithCode(code),
            (None, Some(deadline)) => ControlFlow::WaitUntil(deadline),
            (None, None) => ControlFlow::Wait,
        };
    });
}
