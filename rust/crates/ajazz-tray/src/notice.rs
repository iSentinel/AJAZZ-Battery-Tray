//! Texts of the pop-up notifications.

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
pub fn notice_for(name: &str, event: Event) -> Option<Notice> {
    let body = match event {
        Event::LowBattery { below } => format!("Low battery: below {below}%. Time to charge."),
        Event::ReceiverDisconnected => "Receiver disconnected.".to_owned(),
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
pub fn save_failed(keyboard_returns: bool) -> Notice {
    let mut body = "The settings could not be saved. They work until the program is closed; \
                    after a restart the earlier choices come back."
        .to_owned();
    if keyboard_returns {
        body.push_str(" The AULA keyboard will then be read again: turn it off once more.");
    }
    Notice {
        title: "AJAZZ Battery Tray".to_owned(),
        body,
    }
}
