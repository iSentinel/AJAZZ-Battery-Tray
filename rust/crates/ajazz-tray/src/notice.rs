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
