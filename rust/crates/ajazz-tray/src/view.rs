//! Turns battery states into the texts and the badge the tray shows.

use crate::texts::{text, with_number, Language, Text};
use ajazz_core::monitor::BatteryState;

/// Longest tooltip Windows shows for a tray icon, in characters.
const TOOLTIP_LIMIT: usize = 127;

/// The number (or lack of one) drawn on the tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Badge {
    /// A value measured by the latest reading.
    Fresh(u8),
    /// An older, "last known" value. Drawn gray so it is not taken for a
    /// current one.
    Cached(u8),
    /// No value to show.
    Unknown,
}

/// Everything the tray shows at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// What to draw on the icon.
    pub badge: Badge,
    /// The devices with their states, in the order of `lines`.
    pub devices: Vec<(String, BatteryState)>,
    /// Every device with the name the user gave it (may be empty), so
    /// the window can change the names.
    pub names: Vec<(String, String)>,
    /// The usual names of the devices the icon leaves out.
    pub off_icon: Vec<String>,
    /// One line per device, then notes such as a problem, for the menu.
    pub lines: Vec<String>,
    /// Text shown when the pointer rests on the icon.
    pub tooltip: String,
}

impl View {
    /// The lines that are not about one device's charge.
    pub fn notes(&self) -> &[String] {
        self.lines.get(self.devices.len()..).unwrap_or_default()
    }

    /// Leave the devices `left_out`, named as in `devices`, out of the
    /// number on the icon and its tooltip. They stay in the lines.
    pub fn leave_off_icon(&mut self, left_out: &[String], language: Language) {
        let mut states = self.devices.clone();
        states.retain(|(name, _)| !left_out.contains(name));
        self.badge = pick_badge(&states);
        let of_devices = self.devices.iter().zip(&self.lines);
        let kept = of_devices.filter(|((name, _), _)| !left_out.contains(name));
        let lines = kept.map(|(_, line)| line).chain(self.notes());
        self.tooltip = tooltip(lines.map(String::as_str), language);
    }
}

/// The state of a device in words, such as `73%`.
pub fn describe_state(state: BatteryState, language: Language) -> String {
    match state {
        BatteryState::Fresh { percent } => format!("{percent}%"),
        BatteryState::Cached { percent } => with_number(language, Text::LastKnown, percent.into()),
        BatteryState::Unknown => text(language, Text::NoValueYet).to_owned(),
        BatteryState::Disconnected => text(language, Text::Unplugged).to_owned(),
    }
}

/// The text next to the icon: the program's name, then `lines`, cut to
/// the length Windows can show.
fn tooltip<'a>(lines: impl Iterator<Item = &'a str>, language: Language) -> String {
    let title = std::iter::once(text(language, Text::Title));
    let full: Vec<&str> = title.chain(lines).collect();
    full.join("\n").chars().take(TOOLTIP_LIMIT).collect()
}

/// Pick the badge: the lowest fresh value, else the lowest cached one.
/// The lowest is shown because it is the device that needs charging first.
fn pick_badge(states: &[(String, BatteryState)]) -> Badge {
    let fresh = states.iter().filter_map(|(_, state)| match state {
        BatteryState::Fresh { percent } => Some(*percent),
        _ => None,
    });
    let cached = states.iter().filter_map(|(_, state)| match state {
        BatteryState::Cached { percent } => Some(*percent),
        _ => None,
    });
    match (fresh.min(), cached.min()) {
        (Some(percent), _) => Badge::Fresh(percent),
        (None, Some(percent)) => Badge::Cached(percent),
        (None, None) => Badge::Unknown,
    }
}

/// Build the view for the given device states.
///
/// `problem` is a short text about a failed reading of the device list,
/// if the latest one failed. Old states stay visible next to it.
/// Texts are in `language`; device names and error details stay English.
pub fn build_view(
    states: &[(String, BatteryState)],
    problem: Option<&str>,
    language: Language,
) -> View {
    let describe_one = |(name, state): &(String, BatteryState)| {
        format!("{name}: {}", describe_state(*state, language))
    };
    let mut lines: Vec<String> = states.iter().map(describe_one).collect();
    if lines.is_empty() && problem.is_none() {
        lines.push(text(language, Text::NothingFound).to_owned());
    }
    if let Some(problem) = problem {
        lines.push(format!("{}: {problem}", text(language, Text::Problem)));
    }
    let tooltip = tooltip(lines.iter().map(String::as_str), language);
    View {
        badge: pick_badge(states),
        devices: states.to_vec(),
        names: Vec::new(),
        off_icon: Vec::new(),
        lines,
        tooltip,
    }
}

/// The view for the time when no reading ends any more: `last` is what
/// was shown until now. Its number stays as an older value (gray) and
/// one line explains what to do.
pub fn silent_view(last: &View, language: Language) -> View {
    let badge = match last.badge {
        Badge::Fresh(percent) => Badge::Cached(percent),
        other => other,
    };
    let explained = build_view(&[], Some(text(language, Text::NoAnswer)), language);
    View { badge, ..explained }
}
