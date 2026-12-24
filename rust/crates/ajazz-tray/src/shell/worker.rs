//! The worker thread: reads the battery and reports to the main thread.

use super::{chart_path, language_of, names_path, random_hex, report_path, system, Message};
use ajazz_cli::diagnose::write_report;
use ajazz_core::history::Reading;
use ajazz_core::monitor::BatteryState;
use ajazz_core::schedule::ClockSchedule;
use ajazz_core::screen::ScreenMode;
use ajazz_hid::system::SystemHid;
use ajazz_hid::DeviceId;
use ajazz_service::clock::{local_now, local_text, sync_dock_clock, ClockTime};
use ajazz_service::screen::{DockLevel, ScreenKeeper};
use ajazz_service::{DeviceUpdate, Service, AULA_KIND};
use ajazz_tray::bluetooth::states;
use ajazz_tray::chart::{page, Series};
use ajazz_tray::history::{file_name, read_samples, History};
use ajazz_tray::local_api::{Publisher, Source};
use ajazz_tray::local_server::Store;
use ajazz_tray::names::{prepare_file, Names};
use ajazz_tray::notice::{
    chart_failed, clock_result, is_wanted, names_failed, notice_for, report_result, Notice,
};
use ajazz_tray::report_file::replace_report;
use ajazz_tray::request::{wait_for_settings, Request, Wake};
use ajazz_tray::settings::Settings;
use ajazz_tray::texts::{text, with_number, Language, Text};
use ajazz_tray::view::{build_view, View};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tao::event_loop::EventLoopProxy;

/// The pop-ups for everything one poll changed, without those the user
/// turned off.
fn notices(updates: &[DeviceUpdate], names: &Names, settings: Settings) -> Vec<Notice> {
    let mut found = Vec::new();
    let language = language_of(settings);
    for update in updates {
        let name = names.shown(&update.name);
        let events = update
            .events
            .iter()
            .filter(|event| is_wanted(**event, settings));
        found.extend(events.filter_map(|event| notice_for(&name, *event, language)));
    }
    found
}

/// A device name with its battery state, as one menu line needs it.
type Line = (String, BatteryState);

/// The device states with each device named the way the user wants,
/// followed by the `bluetooth` lines.
fn named_states(service: &Service, names: &Names, bluetooth: &[Line]) -> Vec<Line> {
    let states = service.states().into_iter();
    let all = states.chain(bluetooth.iter().cloned());
    all.map(|(device, state)| (names.shown(&device), state))
        .collect()
}

/// The lines of the paired AJAZZ Bluetooth devices; none when the user
/// did not turn them on.
fn bluetooth_lines(settings: Settings) -> Vec<Line> {
    if !settings.bluetooth {
        return Vec::new();
    }
    states(&system::bluetooth_devices())
}

/// Read the battery once. Returns what to show and the pop-ups to raise.
/// Devices are named with the user's own `names` where there are any;
/// the `bluetooth` lines are shown after the USB devices.
/// The mouse models found by this reading are added to `names`.
/// `now` is the time since the program started; it makes the devices'
/// own reading intervals work.
///
/// `hid` is opened on first use and kept; if opening fails, it is tried
/// again at the next reading.
fn read_view(
    service: &mut Service,
    hid: &mut Option<SystemHid>,
    (names, bluetooth): (&mut Names, &[Line]),
    (settings, now): (Settings, Duration),
) -> (View, Vec<Notice>) {
    let language = language_of(settings);
    let problem = |service: &Service, names: &Names, detail: &str| {
        let view = build_view(
            &named_states(service, names, bluetooth),
            Some(detail),
            language,
        );
        (view, Vec::new())
    };
    if hid.is_none() {
        match SystemHid::new() {
            Ok(opened) => *hid = Some(opened),
            Err(error) => return problem(service, names, &error.to_string()),
        }
    }
    let Some(backend) = hid.as_ref() else {
        return problem(service, names, "HID system is not available");
    };
    let polled = service.poll_at(backend, &std::thread::sleep, now);
    names.add_models(service.models());
    match polled {
        Ok(updates) => {
            let view = build_view(&named_states(service, names, bluetooth), None, language);
            (view, notices(&updates, names, settings))
        }
        Err(error) => problem(service, names, &error.to_string()),
    }
}

/// What the worker thread keeps between readings.
struct Worker {
    service: Service,
    /// Opened on first use; see [`read_view`].
    hid: Option<SystemHid>,
    /// Remembers what was put on each dock screen.
    screens: ScreenKeeper,
    /// Decides which dock clocks are set again by themselves.
    clock: ClockSchedule<DeviceId>,
    /// Start of the steady time the clock schedule counts from.
    started: Instant,
    /// Where the battery history is written; `None` when this system
    /// has no settings folder.
    history: Option<History>,
    /// Result of the latest "set the dock clock now", shown as a menu
    /// line so it is visible where the system has no notifications.
    clock_note: Option<String>,
    /// Result of the latest "save diagnostic report", shown the same way.
    report_note: Option<String>,
    /// The user's own device names, read again before every reading.
    names: Names,
    /// Makes the snapshots for the local API and where they go; `None`
    /// when the system gave no random bytes at start.
    api: Option<(Publisher, Store)>,
}

impl Worker {
    /// Read the battery once. Returns what to show and the pop-ups.
    fn read(&mut self, settings: Settings) -> (View, Vec<Notice>) {
        self.service.set_aula_l99(settings.aula_l99);
        self.service.set_ask_models(true);
        self.service.set_thresholds(settings.alerts);
        self.names = names_path().map_or_else(Names::default, |path| Names::load(&path));
        let own_levels = self.names.alerts().clone();
        self.service.set_device_thresholds(own_levels);
        let seconds = |(device, seconds): (&String, &u32)| {
            (device.clone(), Duration::from_secs(u64::from(*seconds)))
        };
        let own_intervals = self.names.intervals().iter().map(seconds).collect();
        self.service.set_device_intervals(own_intervals);
        let moment = (settings, self.started.elapsed());
        let bluetooth = bluetooth_lines(settings);
        let shown = (&mut self.names, bluetooth.as_slice());
        read_view(&mut self.service, &mut self.hid, shown, moment)
    }

    /// Send the local time `time` to each of `docks`. Returns how many
    /// took it. Every dock counts as tried, even when sending failed.
    fn send_time(&mut self, docks: &[DockLevel], time: Option<ClockTime>, now_ms: u64) -> usize {
        let mut sent = 0;
        for dock in docks {
            self.clock.record_attempt(dock.identity, now_ms);
            if let (Some(backend), Some(time)) = (self.hid.as_ref(), time) {
                let result = sync_dock_clock(backend, dock.position, time);
                sent += usize::from(result.is_ok());
            }
        }
        sent
    }

    /// Set the dock clocks: all of them when the user asked (`asked`),
    /// otherwise those the automatic update says are due. Only an update
    /// the user asked for is answered: with a pop-up and a menu line.
    fn set_clock(&mut self, settings: Settings, asked: bool) -> Option<Notice> {
        let now_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let present = self.service.dock_levels().to_vec();
        let identities: Vec<DeviceId> = present.iter().map(|dock| dock.identity).collect();
        let due = self.clock.due(now_ms, settings.dock_clock, &identities);
        let is_target = |dock: &DockLevel| asked || due.contains(&dock.identity);
        let targets: Vec<DockLevel> = present.into_iter().filter(is_target).collect();
        let time = local_now();
        let sent = self.send_time(&targets, time, now_ms);
        if !asked {
            return None;
        }
        let language = language_of(settings);
        let notice = clock_result(targets.len(), sent, language);
        let (hour, minute) = time.map_or((0, 0), |time| (time.hour, time.minute));
        let label = text(language, Text::ClockNote);
        self.clock_note = Some(format!("{label} {hour:02}:{minute:02}: {}", notice.body));
        Some(notice)
    }

    /// Before the program closes: bring the clock back on every dock
    /// screen this program put a number on, as if "Off" was chosen.
    ///
    /// Returns false when a dock may still show a number: it did not
    /// confirm, or the HID system is not open.
    fn restore_screens(&mut self, settings: Settings) -> bool {
        let off = Settings {
            dock_screen: ScreenMode::Off,
            ..settings
        };
        self.update_screens(off);
        self.screens.is_clear()
    }

    /// Write the state of every device to its history file. Returns
    /// the menu lines that come from the history: how long each device
    /// still runs, and a warning when a file could not be written.
    fn record_history(&mut self, language: Language) -> Vec<String> {
        let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH);
        let (Some(history), Ok(since_1970)) = (self.history.as_mut(), since_1970) else {
            return Vec::new();
        };
        let now = since_1970.as_secs();
        let (mut lines, mut all_written) = (Vec::new(), true);
        // A device that rested was not measured now: nothing to write.
        let rested = self.service.rested();
        let measured = |(name, _): &(String, BatteryState)| !rested.contains(name);
        for (name, state) in self.service.states().into_iter().filter(measured) {
            let recorded = history.record(&name, now, Reading::of(state));
            all_written &= recorded.is_ok();
            if let Ok(Some(hours)) = recorded {
                // Whole hours are exact enough for an estimate.
                let left = with_number(language, Text::HoursLeft, hours.round() as u32);
                lines.push(format!("{}: {left}", self.names.shown(&name)));
            }
        }
        if !all_written {
            lines.push(text(language, Text::HistoryFailed).to_owned());
        }
        lines
    }

    /// Make the diagnostic report and save it. Returns the path, or
    /// `None` when the HID system is not open, the devices cannot be
    /// listed or the file cannot be written. The report is made in
    /// memory first, so a failure leaves an earlier report untouched.
    fn write_report_file(&self) -> Option<PathBuf> {
        let backend = self.hid.as_ref()?;
        let path = report_path()?;
        let mut report = Vec::new();
        write_report(backend, false, &std::thread::sleep, &mut report).ok()?;
        replace_report(&path, &report).ok()?;
        Some(path)
    }

    /// Save the diagnostic report, open it for the user and say where it
    /// is: with a pop-up and a menu line. Runs on the worker thread
    /// between two readings, so nothing else talks to the dock meanwhile.
    fn save_report(&mut self, settings: Settings) -> Notice {
        let saved = self.write_report_file();
        if let Some(path) = &saved {
            system::open_text_file(path);
        }
        let shown = saved.as_ref().map(|path| path.display().to_string());
        let notice = report_result(shown.as_deref(), language_of(settings));
        self.report_note = Some(notice.body.clone());
        notice
    }

    /// Hand the device states of this reading to the local API. They
    /// are kept in memory only, whether the API is on or not.
    fn publish(&mut self) {
        let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH);
        let (Some((publisher, store)), Ok(since_1970)) = (self.api.as_mut(), since_1970) else {
            return;
        };
        let source = |name: &str| match name.starts_with(AULA_KIND) {
            true => Source::AulaReceiver,
            false => Source::ApexReceiver,
        };
        // A device that rested was not measured now: its value is
        // handed over as "last known", with the time it was measured.
        let rested = self.service.rested();
        let as_known = |name: &str, state| match state {
            BatteryState::Fresh { percent } if rested.iter().any(|rested| rested == name) => {
                BatteryState::Cached { percent }
            }
            other => other,
        };
        let states = self.service.states().into_iter();
        let devices: Vec<_> = states
            .map(|(name, state)| (source(&name), as_known(&name, state), name))
            .map(|(source, state, name)| (source, name, state))
            .collect();
        let snapshot = publisher.snapshot(since_1970.as_secs(), &devices);
        if let Ok(mut latest) = store.lock() {
            *latest = Some(snapshot);
        }
    }

    /// Open the file with the user's own device names in the editor,
    /// after adding a line for every device seen that has none yet.
    /// Returns a pop-up only when the file could not be made ready.
    fn edit_names(&self, settings: Settings) -> Option<Notice> {
        let states = self.service.states().into_iter();
        let devices: Vec<String> = states.map(|(device, _)| device).collect();
        let ready = names_path().filter(|path| prepare_file(path, &devices).is_ok());
        match ready {
            Some(path) => {
                system::open_text_file(&path);
                None
            }
            None => Some(names_failed(language_of(settings))),
        }
    }

    /// Make the page with the battery chart of every device seen since
    /// the program started. Returns its path, or `None` when there is no
    /// place for it or it cannot be written.
    fn write_chart(&self, language: Language) -> Option<PathBuf> {
        let (folder, path) = (self.history.as_ref()?.folder(), chart_path()?);
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        let states = self.service.states().into_iter();
        let series = states.map(|(device, _)| Series {
            name: self.names.shown(&device),
            samples: read_samples(&folder.join(file_name(&device))),
        });
        let made = page(series.collect(), now.as_secs(), language, &local_text);
        replace_report(&path, made.as_bytes()).ok()?;
        Some(path)
    }

    /// Make the battery chart and open it in the browser. Returns a
    /// pop-up only when it could not be made.
    fn show_chart(&self, language: Language) -> Option<Notice> {
        match self.write_chart(language) {
            Some(path) => {
                system::open_page(&path);
                None
            }
            None => Some(chart_failed(language)),
        }
    }

    /// One round: read the battery, write the history, update the dock screens, set
    /// the dock clocks if needed, and return the messages for the main thread.
    fn round(&mut self, wake: Wake) -> Vec<Message> {
        let (mut view, mut notices) = self.read(wake.settings);
        self.publish();
        self.update_screens(wake.settings);
        let language = language_of(wake.settings);
        if wake.settings.history {
            view.lines.extend(self.record_history(language));
        }
        notices.extend(self.set_clock(wake.settings, wake.sync_clock));
        if wake.save_report {
            notices.push(self.save_report(wake.settings));
        }
        if wake.edit_names {
            notices.extend(self.edit_names(wake.settings));
        }
        if wake.show_chart {
            notices.extend(self.show_chart(language));
        }
        view.lines.extend(self.clock_note.clone());
        view.lines.extend(self.report_note.clone());
        let mut messages = vec![Message::Update(view)];
        messages.extend(notices.into_iter().map(Message::Notify));
        messages
    }

    /// Show the charge on the dock screens, or bring their clock back,
    /// as chosen in the menu.
    fn update_screens(&mut self, settings: Settings) {
        if let Some(backend) = self.hid.as_ref() {
            let docks = self.service.dock_levels();
            let wait = &std::thread::sleep;
            self.screens
                .update(backend, docks, settings.dock_screen, wait);
        }
    }
}

/// Read the battery now, then at the chosen interval or when the user
/// asks. Stops when the main thread is gone, or when the program is
/// closing; then the dock screens get their clock back first.
pub(crate) fn poll_forever(
    proxy: EventLoopProxy<Message>,
    requests: Receiver<Request>,
    start: Settings,
    (history, store): (Option<History>, Store),
) {
    let mut worker = Worker {
        service: Service::new(),
        hid: None,
        screens: ScreenKeeper::default(),
        clock: ClockSchedule::default(),
        started: Instant::now(),
        clock_note: None,
        history,
        report_note: None,
        names: Names::default(),
        api: random_hex(16).map(|epoch| (Publisher::new(epoch), store)),
    };
    let mut wake = Wake::plain(start);
    loop {
        for message in worker.round(wake) {
            if proxy.send_event(message).is_err() {
                return;
            }
        }
        // Requests that piled up during the reading are taken together;
        // only the newest settings are used for the next reading.
        let interval = Duration::from_secs(u64::from(wake.settings.interval));
        match wait_for_settings(&requests, interval, wake.settings) {
            Some(next) if next.quit => {
                let restored = worker.restore_screens(next.settings);
                let _ = proxy.send_event(Message::Finished { restored });
                return;
            }
            Some(next) => wake = next,
            None => return,
        }
    }
}
