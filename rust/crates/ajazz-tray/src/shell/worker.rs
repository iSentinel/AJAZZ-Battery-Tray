//! The worker thread: reads the battery and reports to the main thread.

use super::{language_of, Message, Request};
use ajazz_hid::system::SystemHid;
use ajazz_service::{DeviceUpdate, Service};
use ajazz_tray::notice::{notice_for, Notice};
use ajazz_tray::settings::Settings;
use ajazz_tray::texts::Language;
use ajazz_tray::view::{build_view, View};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;
use tao::event_loop::EventLoopProxy;

/// The pop-ups for everything one poll changed.
fn notices(updates: &[DeviceUpdate], language: Language) -> Vec<Notice> {
    let mut found = Vec::new();
    for update in updates {
        let events = update.events.iter();
        found.extend(events.filter_map(|event| notice_for(&update.name, *event, language)));
    }
    found
}

/// Read the battery once. Returns what to show and the pop-ups to raise.
///
/// `hid` is opened on first use and kept; if opening fails, it is tried
/// again at the next reading.
fn read_view(
    service: &mut Service,
    hid: &mut Option<SystemHid>,
    language: Language,
) -> (View, Vec<Notice>) {
    let problem = |service: &Service, detail: &str| {
        let view = build_view(&service.states(), Some(detail), language);
        (view, Vec::new())
    };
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
        Ok(updates) => {
            let view = build_view(&service.states(), None, language);
            (view, notices(&updates, language))
        }
        Err(error) => problem(service, &error.to_string()),
    }
}

/// Read the battery now, then at the chosen interval or when the user
/// asks. Stops when the main thread is gone.
pub(crate) fn poll_forever(
    proxy: EventLoopProxy<Message>,
    requests: Receiver<Request>,
    start: Settings,
) {
    let mut service = Service::new();
    let mut hid = None;
    let mut settings = start;
    loop {
        service.set_aula_l99(settings.aula_l99);
        let interval = Duration::from_secs(u64::from(settings.interval));
        let (view, notices) = read_view(&mut service, &mut hid, language_of(settings));
        let mut messages = vec![Message::Update(view)];
        messages.extend(notices.into_iter().map(Message::Notify));
        for message in messages {
            if proxy.send_event(message).is_err() {
                return;
            }
        }
        match requests.recv_timeout(interval) {
            Ok(Request::Apply(chosen)) => settings = chosen,
            Ok(Request::Refresh) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
