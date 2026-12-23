//! Turns battery states into the texts and the badge the tray shows.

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
    /// One line per device (or one explaining line), for the menu.
    pub lines: Vec<String>,
    /// Text shown when the pointer rests on the icon.
    pub tooltip: String,
}

/// One menu line for a device.
fn describe(name: &str, state: BatteryState) -> String {
    match state {
        BatteryState::Fresh { percent } => format!("{name}: {percent}%"),
        BatteryState::Cached { percent } => {
            format!("{name}: last known {percent}% (mouse asleep?)")
        }
        BatteryState::Unknown => format!("{name}: no value yet"),
        BatteryState::Disconnected => format!("{name}: receiver unplugged"),
    }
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
pub fn build_view(states: &[(String, BatteryState)], problem: Option<&str>) -> View {
    let describe_all = states.iter().map(|(name, state)| describe(name, *state));
    let mut lines: Vec<String> = describe_all.collect();
    if lines.is_empty() && problem.is_none() {
        lines.push("No supported dock or cabled mouse found".into());
    }
    if let Some(problem) = problem {
        lines.push(format!("Problem: {problem}"));
    }
    let full = format!("AJAZZ battery (Rust experiment)\n{}", lines.join("\n"));
    let tooltip = full.chars().take(TOOLTIP_LIMIT).collect();
    View {
        badge: pick_badge(states),
        lines,
        tooltip,
    }
}
