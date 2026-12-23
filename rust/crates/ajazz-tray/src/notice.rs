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
