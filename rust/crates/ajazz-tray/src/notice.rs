//! Texts of the pop-up notifications.

use crate::backup::CopyError;
use crate::settings::Settings;
use crate::texts::{text, with_number, Language, Text};
use crate::updates::Outcome;
use ajazz_core::monitor::Event;
use ajazz_core::screen::ScreenMode;

/// One pop-up notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Bold first line: which device this is about.
    pub title: String,
    /// What happened.
    pub body: String,
}

/// The notification for an event of the device `name`, if the event
/// deserves one. A plain change of the shown value does not: the icon
/// already shows it.
pub fn notice_for(name: &str, event: Event, language: Language) -> Option<Notice> {
    let body = match event {
        Event::LowBattery { below } => with_number(language, Text::LowBattery, below.into()),
        Event::ReceiverDisconnected => text(language, Text::ReceiverDisconnected).to_owned(),
        Event::StateChanged(_) => return None,
    };
    Some(Notice {
        title: name.to_owned(),
        body,
    })
}

/// Switches that the settings file still holds as "on" although the
/// user has just turned them off. After a failed save they would come
/// back on after a restart, and each of them makes the program talk to
/// a device, so the user must be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ComesBack {
    /// Reading of the AULA L99 keyboard.
    pub keyboard: bool,
    /// The automatic update of the dock clock.
    pub dock_clock: bool,
    /// Showing the charge on the dock screen.
    pub dock_screen: bool,
}

impl ComesBack {
    /// Compare what the file holds (`saved`) with what was just chosen.
    pub fn after(saved: Settings, chosen: Settings) -> Self {
        Self {
            keyboard: saved.aula_l99 && !chosen.aula_l99,
            dock_clock: saved.dock_clock && !chosen.dock_clock,
            dock_screen: saved.dock_screen != ScreenMode::Off
                && chosen.dock_screen == ScreenMode::Off,
        }
    }
}

/// The notification for settings that could not be saved, with a clear
/// warning for every switch in `comes_back`.
pub fn save_failed(comes_back: ComesBack, language: Language) -> Notice {
    let mut body = text(language, Text::SaveFailed).to_owned();
    let warnings = [
        (comes_back.keyboard, Text::KeyboardReturns),
        (comes_back.dock_clock, Text::ClockReturns),
        (comes_back.dock_screen, Text::ScreenReturns),
    ];
    for (_, warning) in warnings.into_iter().filter(|(needed, _)| *needed) {
        body.push(' ');
        body.push_str(text(language, warning));
    }
    Notice {
        title: text(language, Text::ProgramName).to_owned(),
        body,
    }
}

/// The result of "save diagnostic report": the path of the saved file,
/// or `None` when it could not be written.
pub fn report_result(saved: Option<&str>, language: Language) -> Notice {
    let body = match saved {
        Some(path) => format!("{} {path}", text(language, Text::ReportSaved)),
        None => text(language, Text::ReportFailed).to_owned(),
    };
    Notice {
        title: text(language, Text::ProgramName).to_owned(),
        body,
    }
}

/// A notification of this program with one fixed text.
fn plain(language: Language, body: Text) -> Notice {
    Notice {
        title: text(language, Text::ProgramName).to_owned(),
        body: text(language, body).to_owned(),
    }
}

/// Whether the user wants a pop-up for `event` at all. The low battery
/// levels are not checked here: a level that is off raises no event.
pub fn is_wanted(event: Event, settings: Settings) -> bool {
    settings.unplug_alert || event != Event::ReceiverDisconnected
}

/// The result of "check for a new version".
pub fn update_result(outcome: &Outcome, language: Language) -> Notice {
    match outcome {
        Outcome::Newer { version, .. } => Notice {
            title: text(language, Text::ProgramName).to_owned(),
            body: format!("{} {version}", text(language, Text::UpdateFound)),
        },
        Outcome::NoNewer => plain(language, Text::NoUpdate),
        Outcome::Failed => plain(language, Text::UpdateFailed),
    }
}

/// The notification when the daily look found the newer `version`. Its
/// page is not opened, because the user did not ask for it just now.
pub fn update_waiting(version: &str, language: Language) -> Notice {
    Notice {
        title: text(language, Text::ProgramName).to_owned(),
        body: format!("{} {version}", text(language, Text::UpdateWaiting)),
    }
}

/// The notification of a second copy, which closes at once.
pub fn already_running(language: Language) -> Notice {
    plain(language, Text::AlreadyRunning)
}

/// The notification for a names file that could not be made ready.
pub fn names_failed(language: Language) -> Notice {
    plain(language, Text::NamesFailed)
}

/// The notification for a battery chart that could not be made.
pub fn chart_failed(language: Language) -> Notice {
    plain(language, Text::ChartFailed)
}

/// The notification for a program window that could not be shown.
pub fn window_failed(language: Language) -> Notice {
    plain(language, Text::WindowFailed)
}

/// The result of turning the local API on: the path of the file with
/// the address and the token, or `None` when it could not be started.
pub fn api_result(access_file: Option<&str>, language: Language) -> Notice {
    let body = match access_file {
        Some(path) => format!("{} {path}", text(language, Text::ApiStarted)),
        None => text(language, Text::ApiFailed).to_owned(),
    };
    Notice {
        title: text(language, Text::ProgramName).to_owned(),
        body,
    }
}

/// The text for a copy that failed: nothing was changed, or only a
/// part was written.
fn copy_problem(error: CopyError) -> Text {
    match error {
        CopyError::Unchanged => Text::CopyFailed,
        CopyError::Partial => Text::CopyPartial,
    }
}

/// The result of "save a copy of the settings": the `folder` of the
/// copy when it was written, otherwise what went wrong.
pub fn copy_saved(folder: Result<&str, CopyError>, language: Language) -> Notice {
    match folder {
        Ok(path) => Notice {
            title: text(language, Text::ProgramName).to_owned(),
            body: format!("{} {path}", text(language, Text::CopySaved)),
        },
        Err(error) => plain(language, copy_problem(error)),
    }
}

/// The result of "restore the settings from the copy": how many files
/// the copy had, or what went wrong.
pub fn copy_restored(files: Result<usize, CopyError>, language: Language) -> Notice {
    let body = match files {
        Ok(0) => Text::NoCopy,
        Ok(_) => Text::CopyRestored,
        Err(error) => copy_problem(error),
    };
    plain(language, body)
}

/// The notification for a start-up setting that could not be changed.
pub fn start_failed(language: Language) -> Notice {
    plain(language, Text::StartFailed)
}

/// The notification for a dock screen that did not get its clock back
/// before the program closed.
pub fn screen_not_restored(language: Language) -> Notice {
    plain(language, Text::ScreenNotRestored)
}

/// The result of "set the dock clock now": how many of the `docks`
/// plugged in took the time (`sent`). Docks that did not take it are
/// named with their own count, so a partial failure is not hidden.
pub fn clock_result(docks: usize, sent: usize, language: Language) -> Notice {
    let count = |number: usize| u32::try_from(number).unwrap_or(u32::MAX);
    let mut body = if docks == 0 {
        text(language, Text::ClockNoDock).to_owned()
    } else {
        with_number(language, Text::ClockSent, count(sent))
    };
    if sent < docks {
        body.push(' ');
        body.push_str(&with_number(
            language,
            Text::ClockMissed,
            count(docks - sent),
        ));
    }
    Notice {
        title: text(language, Text::ProgramName).to_owned(),
        body,
    }
}

/// The arguments for the macOS tool `osascript` that make it show
/// `notice`.
///
/// The title and the body are handed over as separate arguments and
/// are never put into the script text, so no character in them can
/// change what the script does.
pub fn osascript_arguments(notice: &Notice) -> Vec<String> {
    let script = [
        "on run argv",
        "display notification (item 2 of argv) with title (item 1 of argv)",
        "end run",
    ];
    let mut arguments = Vec::new();
    for line in script {
        arguments.extend(["-e".to_owned(), line.to_owned()]);
    }
    arguments.extend([notice.title.clone(), notice.body.clone()]);
    arguments
}

/// The arguments for the Linux tool `notify-send` that make it show
/// `notice`.
///
/// The title and the body come after `--`, so a text that starts with
/// `-` is never taken for an option of the tool.
pub fn notify_send_arguments(notice: &Notice) -> Vec<String> {
    let program = "--app-name=AJAZZ Battery Tray".to_owned();
    let end_of_options = "--".to_owned();
    vec![
        program,
        end_of_options,
        notice.title.clone(),
        notice.body.clone(),
    ]
}
