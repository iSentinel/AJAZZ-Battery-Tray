//! Texts of the pop-up notifications.

use crate::texts::{text, with_number, Language, Text};
use ajazz_core::monitor::Event;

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

/// The notification for settings that could not be saved.
///
/// `keyboard_returns` is true when the user has just turned the AULA
/// keyboard off but the file still says "on": that must be said
/// clearly, because the keyboard would be read again after a restart.
pub fn save_failed(keyboard_returns: bool, language: Language) -> Notice {
    let mut body = text(language, Text::SaveFailed).to_owned();
    if keyboard_returns {
        body.push(' ');
        body.push_str(text(language, Text::KeyboardReturns));
    }
    Notice {
        title: text(language, Text::ProgramName).to_owned(),
        body,
    }
}

/// The notification after the user asked to set the dock clock now.
/// `sent` is false when no dock took the message.
pub fn clock_result(sent: bool, language: Language) -> Notice {
    let body = if sent {
        Text::ClockSent
    } else {
        Text::ClockNotSent
    };
    Notice {
        title: text(language, Text::ProgramName).to_owned(),
        body: text(language, body).to_owned(),
    }
}
