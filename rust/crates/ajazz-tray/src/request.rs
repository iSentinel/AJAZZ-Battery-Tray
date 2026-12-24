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
    /// Set the clock on the dock screen now, then read.
    SyncClock,
    /// The program is closing: tidy up and stop.
    Quit,
    /// Save the diagnostic report now, then read.
    SaveReport,
    /// Open the file with the user's own device names, then read.
    EditNames,
    /// Make the page with the battery chart and open it, then read.
    ShowChart,
}

/// What the worker should do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wake {
    /// The settings to read with.
    pub settings: Settings,
    /// True when the user asked to set the dock clock now.
    pub sync_clock: bool,
    /// True when the program is closing. Nothing is read any more.
    pub quit: bool,
    /// True when the user asked for the diagnostic report.
    pub save_report: bool,
    /// True when the user asked for the file with own device names.
    pub edit_names: bool,
    /// True when the user asked for the battery chart.
    pub show_chart: bool,
}

impl Wake {
    /// Read with `settings` and do nothing else.
    pub fn plain(settings: Settings) -> Self {
        Self {
            settings,
            sync_clock: false,
            quit: false,
            save_report: false,
            edit_names: false,
            show_chart: false,
        }
    }
}

/// Wait until it is time to read the battery again: when `interval` has
/// passed or as soon as a request arrives. Returns what to do next, or
/// `None` when the menu side is gone and the worker must stop.
///
/// All requests that are already waiting are taken together and only the
/// newest settings count. So when the user turns the keyboard on and off
/// again while a slow reading is still running, the next reading uses
/// "off" and the outdated "on" never causes a keyboard query. Several
/// "set the clock now" clicks give one clock message, and several
/// "save the report" clicks give one report. A request to close wins
/// over everything else that is waiting.
pub fn wait_for_settings(
    requests: &Receiver<Request>,
    interval: Duration,
    current: Settings,
) -> Option<Wake> {
    let mut wake = Wake::plain(current);
    let first = match requests.recv_timeout(interval) {
        Ok(request) => request,
        Err(RecvTimeoutError::Timeout) => return Some(wake),
        Err(RecvTimeoutError::Disconnected) => return None,
    };
    for request in std::iter::once(first).chain(requests.try_iter()) {
        match request {
            Request::Apply(chosen) => wake.settings = chosen,
            Request::SyncClock => wake.sync_clock = true,
            Request::Quit => wake.quit = true,
            Request::SaveReport => wake.save_report = true,
            Request::EditNames => wake.edit_names = true,
            Request::ShowChart => wake.show_chart = true,
            Request::Refresh => {}
        }
    }
    Some(wake)
}
