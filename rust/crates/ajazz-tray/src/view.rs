//! Turns battery states into the texts and the badge the tray shows.

use crate::icon::IconColor;
use crate::texts::{text, with_number, Language, Text};
use ajazz_core::monitor::BatteryState;
use std::collections::{BTreeMap, BTreeSet};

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

/// What one icon shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconFace {
    /// What to draw on the icon.
    pub badge: Badge,
    /// Text shown when the pointer rests on the icon.
    pub tooltip: String,
    /// The color while the battery is fine, if the device has its own.
    pub color: Option<IconColor>,
}

/// What the user chose about the icons. Devices are given by
/// their usual names (see [`View::usual_names`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct IconChoices {
    /// Devices that are on no icon.
    pub left_out: BTreeSet<String>,
    /// The own colors of devices.
    pub colors: BTreeMap<String, IconColor>,
    /// True when every plugged-in device gets an icon of its own.
    pub separate: bool,
}

impl IconChoices {
    /// The badge for `states`, with the own color of the device whose
    /// charge it shows.
    fn face(&self, states: &[(String, BatteryState)], tooltip: String) -> IconFace {
        let badge = pick_badge(states);
        let mut each = states.iter().map(std::slice::from_ref);
        let shown = each.find(|one| pick_badge(one) == badge);
        let color = shown.and_then(|one| self.colors.get(&one[0].0).copied());
        IconFace {
            badge,
            tooltip,
            color,
        }
    }
}

/// Everything the tray shows at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// What to draw on the icon.
    pub badge: Badge,
    /// The devices with their states, in the order of `lines`.
    pub devices: Vec<(String, BatteryState)>,
    /// The usual name of each of the `devices`, in the same order. The
    /// user's choices belong to it, whatever name is shown.
    pub usual_names: Vec<String>,
    /// What the user chose for each device, as lines of the names file
    /// (see [`crate::names::Names::line`]), so the window can change it.
    pub own_lines: Vec<String>,
    /// One line per device, then notes such as a problem, for the menu.
    pub lines: Vec<String>,
    /// Text shown when the pointer rests on the icon.
    pub tooltip: String,
    /// The further icons when every device has its own.
    pub more_icons: Vec<IconFace>,
    /// The own color of the device the badge belongs to.
    pub color: Option<IconColor>,
}

impl View {
    /// The lines that are not about one device's charge.
    pub fn notes(&self) -> &[String] {
        self.lines.get(self.devices.len()..).unwrap_or_default()
    }

    /// Decide what the icons show. Devices that are left out stay in the
    /// lines.
    ///
    /// With separate icons every plugged-in device gets an icon of its own:
    /// the first one is the icon that is always there.
    pub fn arrange_icons(&mut self, choices: &IconChoices, language: Language) {
        let states = self.devices.iter().map(|(_, state)| *state);
        let devices = self.usual_names.iter().cloned().zip(states);
        let mut kept: Vec<_> = devices
            .zip(&self.lines)
            .filter(|((name, _), _)| !choices.left_out.contains(name))
            .collect();
        let mut others = Vec::new();
        let plugged_in = |((_, state), _): &((String, BatteryState), &String)| {
            *state != BatteryState::Disconnected
        };
        if choices.separate && kept.iter().any(plugged_in) {
            kept.retain(plugged_in);
            others = kept.split_off(1);
        }
        let states: Vec<_> = kept.iter().map(|(device, _)| device.clone()).collect();
        let lines = kept.iter().map(|(_, line)| *line).chain(self.notes());
        let tooltip = tooltip(lines.map(String::as_str), language);
        let first = choices.face(&states, tooltip);
        let more_icons = others.into_iter().map(|(device, line)| {
            let tooltip = self::tooltip(std::iter::once(line.as_str()), language);
            choices.face(std::slice::from_ref(&device), tooltip)
        });
        self.more_icons = more_icons.collect();
        (self.badge, self.tooltip, self.color) = (first.badge, first.tooltip, first.color);
    }

    /// What each icon shows; the first is the one that is always there.
    pub fn icons(&self) -> Vec<IconFace> {
        let first = IconFace {
            badge: self.badge,
            tooltip: self.tooltip.clone(),
            color: self.color,
        };
        let more = self.more_icons.iter().cloned();
        std::iter::once(first).chain(more).collect()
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
        usual_names: states.iter().map(|(name, _)| name.clone()).collect(),
        own_lines: Vec::new(),
        lines,
        tooltip,
        more_icons: Vec::new(),
        color: None,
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
