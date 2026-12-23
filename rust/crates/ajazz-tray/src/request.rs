//! Requests from the menu to the worker thread that reads the battery.

use crate::settings::Settings;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

/// One request from the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Read the battery now.
    Refresh,
    /// Use these settings from now on, then read now.
    Apply(Settings),
}

/// Wait until it is time to read the battery again: when `interval` has
/// passed or as soon as a request arrives. Returns the settings to read
/// with, or `None` when the menu side is gone and the worker must stop.
///
/// All requests that are already waiting are taken together and only the
/// newest settings count. So when the user turns the keyboard on and off
/// again while a slow reading is still running, the next reading uses
/// "off" and the outdated "on" never causes a keyboard query.
pub fn wait_for_settings(
    requests: &Receiver<Request>,
    interval: Duration,
    current: Settings,
) -> Option<Settings> {
    let first = match requests.recv_timeout(interval) {
        Ok(request) => request,
        Err(RecvTimeoutError::Timeout) => return Some(current),
        Err(RecvTimeoutError::Disconnected) => return None,
    };
    let waiting = std::iter::once(first).chain(requests.try_iter());
    let newest = waiting.fold(current, |settings, request| match request {
        Request::Apply(chosen) => chosen,
        Request::Refresh => settings,
    });
    Some(newest)
}
