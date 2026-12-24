//! Tests for the lines the tray sends to its window.

use ajazz_core::monitor::BatteryState;
use ajazz_core::screen::ScreenMode;
use ajazz_tray::settings::Settings;
use ajazz_tray::texts::Language;
use ajazz_tray::view::build_view;
use ajazz_tray::window_link::{rename_line, split_name, Snapshot, RENAME_PREFIX};

/// Two devices in every state, with names that need care.
fn devices() -> Vec<(String, BatteryState)> {
    let named = |name: &str, state| (name.to_owned(), state);
    vec![
        named("Стол = | (dock #1)", BatteryState::Fresh { percent: 73 }),
        named("dock #2", BatteryState::Cached { percent: 5 }),
        named("dock #3", BatteryState::Unknown),
        named("dock #4", BatteryState::Disconnected),
    ]
}

#[test]
fn everything_the_window_shows_arrives_unchanged() {
    let settings = Settings {
        aula_l99: true,
        dock_screen: ScreenMode::Low,
        interval: 120,
        language: Some(Language::Ukrainian),
        history: false,
        ..Settings::default()
    };
    let mut view = build_view(&devices(), Some("busy"), Language::English);
    view.off_icon = vec!["c".into()];
    view.names = vec![("a | b #1".into(), "Стол".into()), ("c".into(), "".into())];
    for startup in [None, Some(false), Some(true)] {
        let sent = Snapshot::new(&view, settings, startup, true);
        assert_eq!(sent.devices.len(), 4);
        assert_eq!(sent.notes, ["Problem: busy"]);
        assert_eq!(Snapshot::parse(&sent.to_block()), sent);
    }
}

#[test]
fn a_line_break_in_a_name_cannot_end_the_block_or_change_a_setting() {
    let name = "mouse\n\nhistory=false\r\napi=true".to_owned();
    let states = [(name.clone(), BatteryState::Unknown)];
    let mut view = build_view(&states, None, Language::English);
    view.lines.push(name);
    let block = Snapshot::new(&view, Settings::default(), None, false).to_block();
    assert_eq!(block.matches("\n\n").count(), 1);
    assert!(block.ends_with("\n\n"));
    let arrived = Snapshot::parse(&block);
    assert!(arrived.settings.history && !arrived.api);
    assert_eq!(arrived.devices[0].0, "mouse  history=false  api=true");
}

#[test]
fn a_damaged_block_gives_defaults() {
    let arrived = Snapshot::parse("device=fresh 999|a\ndevice=b\nnonsense\n");
    let unknown = |name: &str| (name.to_owned(), BatteryState::Unknown);
    assert_eq!(arrived.devices, [unknown("a"), unknown("b")]);
    assert_eq!(arrived.settings, Settings::default());
}

#[test]
fn a_new_name_arrives_with_its_device() {
    let line = rename_line("dock | x #1", " Стол|\n2 ");
    assert_eq!(line.lines().count(), 1);
    let sent = line.strip_prefix(RENAME_PREFIX).and_then(split_name);
    let expected = ("dock | x #1".to_owned(), "Стол2".to_owned());
    assert_eq!(sent, Some(expected));
}
