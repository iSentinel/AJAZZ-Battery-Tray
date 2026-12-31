//! The worker thread: reads the battery and reports to the main thread.

use super::{
    chart_path, language_of, names_path, random_hex, regular_app_folder, report_path, system,
    Message,
};
use ajazz_cli::diagnose::{write_report, ReportOptions};
use ajazz_core::history::Reading;
use ajazz_core::monitor::BatteryState;
use ajazz_core::schedule::ClockSchedule;
use ajazz_core::screen::ScreenMode;
use ajazz_hid::system::SystemHid;
use ajazz_hid::{DeviceId, HidBackend};
use ajazz_service::clock::{local_date, local_now, local_text, sync_dock_clock, ClockTime};
use ajazz_service::load::computer_load;
use ajazz_service::screen::{DockLevel, ScreenKeeper};
use ajazz_service::{DeviceUpdate, Service, AULA_KIND};
use ajazz_tray::bluetooth::states;
use ajazz_tray::chart::{page, Series};
use ajazz_tray::dock_panel::panel;
use ajazz_tray::history::{file_name, read_samples, History};
use ajazz_tray::local_api::{Publisher, Source};
use ajazz_tray::local_server::Store;
use ajazz_tray::names::{prepare_file, Names};
use ajazz_tray::notice::{
    chart_failed, clock_result, is_wanted, names_failed, notice_for, report_result, Notice,
};
use ajazz_tray::regular_app::{OwnFiles, RegularDevices, AULA_KEY};
use ajazz_tray::report_file::replace_report;
use ajazz_tray::request::{wait_for_settings, Request, Wake};
use ajazz_tray::settings::Settings;
use ajazz_tray::texts::{text, with_number, Language, Text};
use ajazz_tray::view::{build_view, IconChoices, View};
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
        let quiet = names.quiet_unplug().contains(&update.name);
        let own = Settings {
            unplug_alert: settings.unplug_alert && !quiet,
            ..settings
        };
        let events = update.events.iter();
        let events = events.filter(|event| is_wanted(**event, own));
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

/// Gives the keys the regular app uses for the devices listed last.
type KeysOf<'a> = dyn Fn() -> Vec<(DeviceId, String)> + 'a;

/// Take over what the `regular` app knows about every device plugged in
/// now, without reading a battery. Returns false when something could not
/// be read or saved; the next call then tries again.
fn take_over_found(
    service: &mut Service,
    (backend, keys): (&dyn HidBackend, &KeysOf),
    regular: &mut RegularDevices,
    (files, now): (OwnFiles, u64),
) -> bool {
    if service.find_devices(backend).is_err() {
        // Nothing can be read either, and the reading says why.
        return true;
    }
    let keys = keys().into_iter();
    let named = keys.filter_map(|(identity, key)| Some((service.name_of(identity)?, key)));
    // The regular app reads one keyboard only.
    let keyboard = (format!("{AULA_KIND} #1"), AULA_KEY.to_owned());
    let states = service.states();
    let has_keyboard = states.iter().any(|(name, _)| *name == keyboard.0);
    let mut all_done = true;
    for (device, key) in named.chain(has_keyboard.then_some(keyboard)) {
        all_done &= regular.take_over((&device, &key), files, now).is_ok();
    }
    all_done
}

/// Use what is chosen for single devices in the next reading: `names`
/// from the file, and what the `regular` app has but could not be saved.
fn use_choices(service: &mut Service, names: &mut Names, regular: Option<&RegularDevices>) {
    for (device, choices) in regular.iter().flat_map(|regular| regular.unsaved()) {
        names.add_line(device, choices);
    }
    service.set_device_thresholds(names.alerts().clone());
    let seconds = |(device, seconds): (&String, &u32)| {
        (device.clone(), Duration::from_secs(u64::from(*seconds)))
    };
    service.set_device_intervals(names.intervals().iter().map(seconds).collect());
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
    /// What the regular app knows about single devices, if it was used.
    regular: Option<RegularDevices>,
    /// Makes the snapshots for the local API and where they go; `None`
    /// when the system gave no random bytes at start.
    api: Option<(Publisher, Store)>,
}

impl Worker {
    /// A worker that has read nothing yet.
    fn new(history: Option<History>, api: Option<(Publisher, Store)>) -> Self {
        Self {
            service: Service::new(),
            hid: None,
            screens: ScreenKeeper::default(),
            clock: ClockSchedule::default(),
            started: Instant::now(),
            history,
            clock_note: None,
            report_note: None,
            names: Names::default(),
            regular: regular_app_folder().and_then(RegularDevices::open),
            api,
        }
    }

    /// Read the battery once. Returns what to show and the pop-ups.
    fn read(&mut self, settings: Settings) -> (View, Vec<Notice>) {
        self.service.set_aula_l99(settings.aula_l99);
        self.service.set_ask_models(true);
        self.service.set_thresholds(settings.alerts);
        let all_taken_over = self.take_over_devices(settings);
        self.names = names_path().map_or_else(Names::default, |path| Names::load(&path));
        use_choices(&mut self.service, &mut self.names, self.regular.as_ref());
        let moment = (settings, self.started.elapsed());
        let bluetooth = bluetooth_lines(settings);
        let shown = (&mut self.names, bluetooth.as_slice());
        let (mut view, notices) = read_view(&mut self.service, &mut self.hid, shown, moment);
        let devices = self.service.states().into_iter().chain(bluetooth);
        view.usual_names = devices.map(|(device, _)| device).collect();
        let usual_names = view.usual_names.iter();
        view.own_lines = usual_names
            .filter_map(|device| self.names.line(device))
            .collect();
        let choices = IconChoices {
            left_out: self.names.off_icon().clone(),
            colors: self.names.colors().clone(),
            separate: settings.device_icons,
        };
        view.arrange_icons(&choices, language_of(settings));
        if !all_taken_over {
            let line = text(language_of(settings), Text::TakeOverFailed);
            view.lines.push(line.to_owned());
        }
        (view, notices)
    }

    /// Take over what the regular app knows about the devices that are
    /// plugged in now. This comes before the first reading, because that
    /// one may already raise an alert. Returns false when something could
    /// not be taken over yet.
    fn take_over_devices(&mut self, settings: Settings) -> bool {
        if self.regular.is_some() && self.hid.is_none() {
            // A failure is reported by the reading that follows.
            self.hid = SystemHid::new().ok();
        }
        let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH);
        let places = (names_path(), self.history.as_ref(), since_1970);
        let (Some(regular), Some(backend)) = (self.regular.as_mut(), self.hid.as_ref()) else {
            return true;
        };
        let (Some(names), Some(history), Ok(since_1970)) = places else {
            return true;
        };
        let files = OwnFiles {
            names: &names,
            history: settings.history.then(|| history.folder()),
        };
        let keys = || backend.regular_app_keys();
        let system = (backend as &dyn HidBackend, &keys as &KeysOf);
        take_over_found(
            &mut self.service,
            system,
            regular,
            (files, since_1970.as_secs()),
        )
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
    /// Does nothing while the user has the history turned off.
    fn record_history(&mut self, settings: Settings) -> Vec<String> {
        if !settings.history {
            return Vec::new();
        }
        let language = language_of(settings);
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
    fn write_report_file(&self, settings: Settings) -> Option<PathBuf> {
        let backend = self.hid.as_ref()?;
        let path = report_path()?;
        let mut report = Vec::new();
        let options = ReportOptions {
            aula_l99: settings.aula_l99,
            ..ReportOptions::default()
        };
        write_report(backend, options, &std::thread::sleep, &mut report).ok()?;
        replace_report(&path, &report).ok()?;
        Some(path)
    }

    /// Save the diagnostic report, open it for the user and say where it
    /// is: with a pop-up and a menu line. Runs on the worker thread
    /// between two readings, so nothing else talks to the dock meanwhile.
    fn save_report(&mut self, settings: Settings) -> Notice {
        let saved = self.write_report_file(settings);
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

    /// One round: read the battery, write the history, set the dock
    /// clocks if needed, and return the messages for the main thread.
    fn round(&mut self, wake: Wake) -> Vec<Message> {
        let (mut view, mut notices) = self.read(wake.settings);
        self.publish();
        let language = language_of(wake.settings);
        view.lines.extend(self.record_history(wake.settings));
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

    /// Show the charge or the panel on the dock screens, or bring their
    /// clock back, as chosen in the menu.
    fn update_screens(&mut self, settings: Settings) {
        let Some(backend) = self.hid.as_ref() else {
            return;
        };
        let docks = self.service.dock_levels();
        let wait = &std::thread::sleep;
        if settings.dock_screen != ScreenMode::Panel {
            self.screens
                .update(backend, docks, settings.dock_screen, wait);
            return;
        }
        let mut panel_for = |dock, charge| {
            let (weekday, day_month) = local_date();
            let load = computer_load(wait);
            let mouse = (self.service.model_of(dock), charge);
            panel(language_of(settings), (weekday, &day_month), mouse, load)
        };
        let now = self.started.elapsed();
        self.screens
            .update_panels(backend, docks, now, &mut panel_for, wait);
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
    let api = random_hex(16).map(|epoch| (Publisher::new(epoch), store));
    let mut worker = Worker::new(history, api);
    let mut wake = Wake::plain(start);
    loop {
        for message in worker.round(wake) {
            if proxy.send_event(message).is_err() {
                return;
            }
        }
        // After the messages: a new picture takes the dock about nine
        // seconds, and the icon must not wait for it.
        worker.update_screens(wake.settings);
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

#[cfg(test)]
mod tests {
    use super::*;
    use ajazz_core::history::{format_row, Sample, HEADER};
    use ajazz_core::monitor::Event;
    use ajazz_hid::{FeatureDevice, HidError, InterfaceInfo};
    use ajazz_tray::regular_app::from_windows_file;
    use std::path::Path;

    /// Fake system with one dock whose mouse is awake at this charge.
    #[derive(Clone, Copy)]
    struct OneDock(u8);

    impl FeatureDevice for OneDock {
        fn send_feature(&mut self, _report: &[u8]) -> Result<(), HidError> {
            Ok(())
        }

        fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
            let mut reply = vec![report_id, 0, 0, self.0, 1, 0, 1, 2];
            reply.resize(length, 0);
            Ok(reply)
        }
    }

    impl HidBackend for OneDock {
        fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
            Ok(vec![InterfaceInfo {
                position: 0,
                identity: DeviceId::of(b"dock"),
                vendor_id: 0x3151,
                product_id: 0x5007,
                usage_page: 0xFFFF,
                usage: 0x02,
                interface_number: 2,
                product: None,
            }])
        }

        fn open(&self, _position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
            Ok(Box::new(*self))
        }
    }

    /// Settings with the history turned on or off.
    fn with_history(history: bool) -> Settings {
        Settings {
            history,
            ..Settings::default()
        }
    }

    /// A worker that has just read [`OneDock`] at 54 % and keeps its history in
    /// `folder`.
    fn worker(folder: &Path) -> (Worker, PathBuf) {
        let _ = std::fs::remove_dir_all(folder);
        let mut worker = Worker::new(Some(History::new(folder.to_owned())), None);
        worker.service.poll(&OneDock(54), &|_| {}).unwrap();
        let device = worker.service.states()[0].0.clone();
        (worker, folder.join(file_name(&device)))
    }

    /// A history text from 60 % to 55 % that ends ten minutes ago.
    fn last_hour() -> String {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let row = |step: u8| {
            let time = now.as_secs() - 600 * u64::from(6 - step);
            let reading = Reading::Online(60 - step);
            format_row(Sample { time, reading }) + "\n"
        };
        format!("{HEADER}\n{}", (0..6).map(row).collect::<String>())
    }

    /// A folder name of its own for one test.
    fn folder(test: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ajazz-worker-{test}-{}", std::process::id()))
    }

    #[test]
    fn with_the_history_off_nothing_is_written_at_all() {
        let folder = folder("off");
        let (mut worker, _) = worker(&folder);
        assert!(worker.record_history(with_history(false)).is_empty());
        assert!(!folder.exists());
    }

    #[test]
    fn turning_the_history_off_and_on_stops_and_resumes_it() {
        let folder = folder("switch");
        let (mut worker, file) = worker(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let before = last_hour();
        std::fs::write(&file, &before).unwrap();
        let read = || std::fs::read_to_string(&file).unwrap();

        assert!(worker.record_history(with_history(false)).is_empty());
        assert_eq!(read(), before);
        // On: the new value is written and the time left is shown.
        assert_eq!(worker.record_history(with_history(true)).len(), 1);
        let written = read();
        assert!(written.starts_with(&before) && written.contains(",54,online"));
        // Off again: no estimate from the values kept in memory either.
        assert!(worker.record_history(with_history(false)).is_empty());
        assert_eq!(read(), written);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_device_can_be_quiet_when_it_is_unplugged() {
        let update = |name: &str| DeviceUpdate {
            name: name.to_owned(),
            events: vec![Event::ReceiverDisconnected, Event::LowBattery { below: 10 }],
        };
        let updates = [update("dock #1"), update("dock #2")];
        let names = Names::parse("dock #1= | unplug=off");
        assert_eq!(notices(&updates, &names, Settings::default()).len(), 3);
        let off = Settings {
            unplug_alert: false,
            ..Settings::default()
        };
        assert_eq!(notices(&updates, &names, off).len(), 2);
    }

    /// The pop-ups of one first start next to the regular app, whose
    /// settings file is `stored`, with the mouse at `percent`: those of
    /// the first reading and those of one a minute later. The device files
    /// are in `folder`; `saved` tells whether they could be written.
    fn first_notices(folder: &Path, stored: &str, percent: u8, saved: bool) -> [Vec<Notice>; 2] {
        let regular = folder.join("regular");
        std::fs::create_dir_all(&regular).unwrap();
        std::fs::write(regular.join("settings.json"), stored).unwrap();
        let names_file = folder.join("names.txt");
        let files = OwnFiles {
            names: &names_file,
            history: None,
        };
        let settings = from_windows_file(stored).unwrap();
        let (dock, mut service) = (OneDock(percent), Service::new());
        let mut regular = RegularDevices::open(regular).unwrap();
        service.set_thresholds(settings.alerts);
        [0, 60].map(|second| {
            let keys = || vec![(DeviceId::of(b"dock"), "KEY".to_owned())];
            let system = (&dock as &dyn HidBackend, &keys as &KeysOf);
            let taken = take_over_found(&mut service, system, &mut regular, (files, 0));
            assert_eq!(taken, saved);
            let mut names = Names::load(&names_file);
            use_choices(&mut service, &mut names, Some(&regular));
            let now = Duration::from_secs(second);
            let updates = service.poll_at(&dock, &|_| {}, now).unwrap();
            notices(&updates, &names, settings)
        })
    }

    #[test]
    fn a_device_silent_in_the_regular_app_is_silent_from_the_first_reading() {
        let folder = folder("silent");
        let stored = r#"{"AlertBelow50": true, "DeviceAlertMasks": {"KEY": 0}}"#;
        assert_eq!(first_notices(&folder, stored, 40, true), [vec![], vec![]]);
        // The same when its choices cannot be saved: a folder is in the way.
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::create_dir_all(folder.join("names.txt")).unwrap();
        assert_eq!(first_notices(&folder, stored, 40, false), [vec![], vec![]]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn with_the_notifications_off_there_no_device_notifies_here() {
        let folder = folder("muted");
        let stored = r#"{"NotificationsEnabled": false, "DeviceAlertMasks": {"KEY": 6},
            "DeviceAliases": {"KEY": "Desk"}}"#;
        // The second round is the next start with the saved files.
        for _ in 0..2 {
            assert_eq!(first_notices(&folder, stored, 20, true), [vec![], vec![]]);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_level_of_the_regular_app_notifies_once_with_the_own_name() {
        let folder = folder("once");
        let stored = r#"{"AlertBelow50": false, "DeviceAlertMasks": {"KEY": 1},
            "DeviceAliases": {"KEY": "Desk"}, "DevicePollIntervals": {"KEY": 300}}"#;
        let [first, second] = first_notices(&folder, stored, 40, true);
        assert_eq!(first.len(), 1);
        assert!(first[0].title.contains("Desk") || first[0].body.contains("Desk"));
        assert_eq!(second, []);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
