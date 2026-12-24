//! Tests for the tray display rules: texts, badge choice and the icon.

use ajazz_core::alerts::Thresholds;
use ajazz_core::monitor::{BatteryState, Event};
use ajazz_core::screen::ScreenMode;
use ajazz_tray::icon::{badge_style, render, IconColor, SIZE};
use ajazz_tray::names::Names;
use ajazz_tray::notice::notice_for;
use ajazz_tray::settings::Settings;
use ajazz_tray::startup::{
    agent_file_name, agent_plist, command_for, is_agent_for, is_command_for,
};
use ajazz_tray::texts::Language::{self, English, Russian, Ukrainian};
use ajazz_tray::texts::{text, with_number, Text};
use ajazz_tray::view::{build_view, Badge, IconChoices};

/// Choices about the icons, without own colors.
fn choices(left_out: &[&str], separate: bool) -> IconChoices {
    IconChoices {
        left_out: left_out.iter().map(|name| (*name).to_owned()).collect(),
        separate,
        ..IconChoices::default()
    }
}

/// A named device state.
fn device(name: &str, state: BatteryState) -> (String, BatteryState) {
    (name.to_owned(), state)
}

/// How many white pixels the icon has (the pixels of the number).
fn white_pixels(icon: &[u8]) -> usize {
    let pixels = icon.chunks_exact(4);
    pixels.filter(|pixel| pixel[..3] == [0xFF; 3]).count()
}

#[test]
fn fresh_value_is_shown_as_is() {
    let states = [device("dock #1", BatteryState::Fresh { percent: 73 })];
    let view = build_view(&states, None, English);
    assert_eq!(view.badge, Badge::Fresh(73));
    assert_eq!(view.lines, vec!["dock #1: 73%"]);
    assert_eq!(
        view.tooltip,
        "AJAZZ battery (Rust experiment)\ndock #1: 73%"
    );
}

#[test]
fn cached_value_is_never_shown_as_current() {
    let states = [device("dock #1", BatteryState::Cached { percent: 40 })];
    let view = build_view(&states, None, English);
    assert_eq!(view.badge, Badge::Cached(40));
    assert!(view.lines[0].contains("last known 40%"));
}

#[test]
fn the_lowest_fresh_value_wins_over_cached_ones() {
    let states = [
        device("a", BatteryState::Cached { percent: 5 }),
        device("b", BatteryState::Fresh { percent: 80 }),
        device("c", BatteryState::Fresh { percent: 35 }),
        device("d", BatteryState::Disconnected),
    ];
    let view = build_view(&states, None, English);
    assert_eq!(view.badge, Badge::Fresh(35));
    assert_eq!(view.lines.len(), 4);
    assert_eq!(view.lines[3], "d: receiver unplugged");
}

#[test]
fn nothing_found_and_problems_are_explained() {
    let view = build_view(&[], None, English);
    assert_eq!(view.badge, Badge::Unknown);
    assert_eq!(view.lines, vec!["No supported dock or cabled mouse found"]);

    let states = [device("dock #1", BatteryState::Fresh { percent: 73 })];
    let view = build_view(&states, Some("HID error: busy"), English);
    assert_eq!(view.badge, Badge::Fresh(73));
    assert_eq!(view.lines[1], "Problem: HID error: busy");
}

#[test]
fn tooltip_is_cut_to_the_windows_limit() {
    let long_name = "x".repeat(300);
    let states = [device(&long_name, BatteryState::Unknown)];
    assert_eq!(
        build_view(&states, None, English).tooltip.chars().count(),
        127
    );
}

#[test]
fn colors_follow_the_alert_levels() {
    let color = |badge| badge_style(badge, IconColor::Green).1;
    assert_eq!(color(Badge::Fresh(10)), color(Badge::Fresh(1)));
    assert_ne!(color(Badge::Fresh(10)), color(Badge::Fresh(11)));
    assert_ne!(color(Badge::Fresh(25)), color(Badge::Fresh(26)));
    assert_eq!(color(Badge::Fresh(26)), color(Badge::Fresh(100)));
    // An old value must not look like a fresh one of the same level.
    assert_ne!(color(Badge::Cached(80)), color(Badge::Fresh(80)));
    assert_eq!(badge_style(Badge::Unknown, IconColor::Green).0, "--");
}

#[test]
fn every_badge_draws_a_full_opaque_icon_with_a_number() {
    let mut badges = vec![Badge::Unknown, Badge::Cached(7)];
    badges.extend((1..=100).map(Badge::Fresh));
    for badge in badges {
        let icon = render(badge, IconColor::Green);
        assert_eq!(icon.len(), SIZE * SIZE * 4);
        assert!(icon.chunks_exact(4).all(|pixel| pixel[3] == 0xFF));
        let white = white_pixels(&icon);
        assert!(white > 20 && white < SIZE * SIZE / 2, "{badge:?}: {white}");
    }
}

#[test]
fn different_numbers_give_different_pictures() {
    let render = |badge| render(badge, IconColor::Green);
    assert_ne!(render(Badge::Fresh(68)), render(Badge::Fresh(88)));
    assert_ne!(render(Badge::Fresh(100)), render(Badge::Fresh(10)));
}

#[test]
fn only_alerts_raise_a_notification() {
    let low = notice_for("dock #1", Event::LowBattery { below: 25 }, English).unwrap();
    assert_eq!(low.title, "dock #1");
    assert!(low.body.contains("below 25%"));

    let gone = notice_for("dock #1", Event::ReceiverDisconnected, English).unwrap();
    assert!(gone.body.contains("disconnected"));

    let change = Event::StateChanged(BatteryState::Fresh { percent: 80 });
    assert_eq!(notice_for("dock #1", change, English), None);
}

#[test]
fn settings_survive_saving_and_loading() {
    let chosen = Settings {
        aula_l99: true,
        bluetooth: true,
        daily_updates: true,
        unplug_alert: false,
        history: false,
        device_icons: true,
        dock_clock: true,
        dock_screen: ScreenMode::Always,
        icon_color: IconColor::Teal,
        interval: 120,
        language: Some(Ukrainian),
        alerts: Thresholds::default().with(25, false),
    };
    assert_eq!(Settings::parse(&chosen.to_text()), chosen);
    assert_eq!(
        Settings::parse(&Settings::default().to_text()),
        Settings::default()
    );
}

#[test]
fn damaged_settings_fall_back_to_safe_defaults() {
    let defaults = Settings::default();
    assert_eq!((defaults.aula_l99, defaults.interval), (false, 30));
    assert_eq!(defaults.language, None);
    assert_eq!(Settings::parse("language=ru").language, Some(Russian));
    assert_eq!(Settings::parse("language=klingon").language, None);
    for text in [
        "",
        "garbage",
        "interval=7",
        "interval=soon",
        "aula_l99=yes",
        "bluetooth=yes",
        "=",
        "x=1",
    ] {
        assert_eq!(Settings::parse(text), defaults, "{text:?}");
    }
    let mixed = Settings::parse("junk\n interval = 60 \r\naula_l99=true\n");
    assert_eq!((mixed.aula_l99, mixed.interval), (true, 60));
}

#[test]
fn texts_follow_the_chosen_language() {
    let states = [device("dock #1", BatteryState::Cached { percent: 40 })];
    let view = build_view(&states, None, Russian);
    assert_eq!(view.lines, vec!["dock #1: последнее известное 40% (спит?)"]);
    assert!(view.tooltip.starts_with("Заряд AJAZZ"));

    let low = notice_for("dock #1", Event::LowBattery { below: 10 }, Ukrainian).unwrap();
    assert_eq!(low.body, "Низький заряд: нижче 10%. Час заряджати.");
    assert_eq!(
        with_number(English, Text::ReadEvery, 60),
        "Read every 60 seconds"
    );
}

#[test]
fn every_text_exists_in_every_language_and_keeps_its_number_place() {
    for (place, key) in Text::ALL.into_iter().enumerate() {
        // Each text sits at its own place, so the list misses none.
        assert_eq!(key as usize, place, "{key:?}");
        let places = |language| text(language, key).matches('{').count();
        for language in Language::ALL {
            assert!(!text(language, key).is_empty(), "{key:?} {language:?}");
            assert_eq!(places(language), places(English), "{key:?} {language:?}");
            assert!(!with_number(language, key, 7).contains('{'));
        }
    }
}

#[test]
fn system_locale_picks_the_language() {
    assert_eq!(Language::from_locale("ru-RU"), Russian);
    assert_eq!(Language::from_locale("uk_UA"), Ukrainian);
    assert_eq!(Language::from_locale("UK"), Ukrainian);
    assert_eq!(Language::from_locale("en-GB"), English);
    assert_eq!(Language::from_locale("de-DE"), English);
    assert_eq!(Language::from_locale(""), English);
    for language in Language::ALL {
        assert_eq!(Language::from_code(language.code()), Some(language));
    }
}

#[test]
fn startup_command_is_quoted_and_compared_without_letter_case() {
    let path = r"C:\Program Files\AJAZZ\ajazz-tray.exe";
    assert_eq!(command_for(path), format!("\"{path}\""));
    assert!(is_command_for(&command_for(path).to_uppercase(), path));
    assert!(!is_command_for(
        &command_for(r"C:\other\ajazz-tray.exe"),
        path
    ));
    assert!(!is_command_for(path, path), "an unquoted entry is not ours");
}

#[test]
fn notification_levels_are_saved_and_read_back() {
    let only_ten = Thresholds::default().with(50, false).with(25, false);
    let chosen = Settings {
        alerts: only_ten,
        ..Settings::default()
    };
    assert!(chosen.to_text().contains("alerts=10\n"));
    assert_eq!(Settings::parse(&chosen.to_text()), chosen);

    let none = Settings {
        alerts: only_ten.with(10, false),
        ..Settings::default()
    };
    assert!(none.to_text().contains("alerts=\n"));
    assert_eq!(Settings::parse(&none.to_text()), none);
}

#[test]
fn notification_levels_have_safe_fallbacks() {
    // A file from an older version has no such line: all levels on.
    let old = Settings::parse("aula_l99=false\ninterval=30\n");
    assert_eq!(old.alerts, Thresholds::default());
    // Unknown numbers and words are skipped.
    let odd = Settings::parse("alerts= 25 , 7, soon,10\n");
    assert_eq!(odd.alerts, Thresholds::default().with(50, false));
    assert_eq!(Thresholds::default().with(33, false), Thresholds::default());
    assert_eq!(
        with_number(Russian, Text::NotifyBelow, 25),
        "Уведомлять ниже 25%"
    );
}

#[test]
fn the_macos_start_up_file_names_the_program_once() {
    let path = "/Users/me/Apps & Tools/ajazz-tray";
    let plist = agent_plist(path);
    assert!(plist.contains("<string>io.github.isentinel.ajazz-tray-rust</string>"));
    // Characters with a meaning in XML are written in their safe form.
    assert!(plist.contains("<string>/Users/me/Apps &amp; Tools/ajazz-tray</string>"));
    assert!(plist.contains("<key>RunAtLoad</key>\n    <true/>"));
    assert!(!plist.contains("KeepAlive"), "started once, not kept alive");
    assert_eq!(
        agent_file_name(),
        "io.github.isentinel.ajazz-tray-rust.plist"
    );
    assert!(is_agent_for(&plist, path));
    assert!(!is_agent_for(&plist, "/Users/me/other/ajazz-tray"));
    assert!(!is_agent_for("", path));
}

#[test]
fn the_chosen_color_is_used_only_while_the_battery_is_fine() {
    let color = |badge, fine| badge_style(badge, fine).1;
    let mut seen = Vec::new();
    for (fine, code, _) in IconColor::ALL {
        assert_eq!(IconColor::from_code(code), fine);
        assert_eq!(fine.code(), code);
        // Low, old and missing values keep their warning colors.
        for badge in [
            Badge::Fresh(10),
            Badge::Fresh(25),
            Badge::Cached(80),
            Badge::Unknown,
        ] {
            assert_eq!(color(badge, fine), color(badge, IconColor::Green), "{code}");
        }
        seen.push(color(Badge::Fresh(80), fine));
    }
    // Six different shades, none of them a warning color.
    let warnings = [Badge::Fresh(10), Badge::Fresh(25), Badge::Unknown];
    for (index, shade) in seen.iter().enumerate() {
        assert!(!seen[..index].contains(shade));
        assert!(warnings
            .iter()
            .all(|badge| color(*badge, IconColor::Green) != *shade));
    }
    assert_eq!(IconColor::from_code("rainbow"), IconColor::Green);
    assert_eq!(IconColor::default(), IconColor::Green);
}

#[test]
fn the_icon_color_is_saved_and_a_wrong_name_means_green() {
    assert_eq!(Settings::default().icon_color, IconColor::Green);
    assert_eq!(
        Settings::parse("icon_color=Blue\n").icon_color,
        IconColor::Green
    );
    for (color, code, _) in IconColor::ALL {
        let settings = Settings {
            icon_color: color,
            ..Settings::default()
        };
        assert!(settings.to_text().contains(&format!("icon_color={code}\n")));
        assert_eq!(Settings::parse(&settings.to_text()), settings);
    }
}

#[test]
fn a_device_left_off_the_icon_stays_in_the_list() {
    let states = [
        ("mouse".to_owned(), BatteryState::Fresh { percent: 70 }),
        ("keyboard".to_owned(), BatteryState::Fresh { percent: 20 }),
    ];
    let mut view = build_view(&states, Some("busy"), Language::English);
    let lines = view.lines.clone();
    view.arrange_icons(&choices(&["keyboard"], false), Language::English);
    assert_eq!(view.badge, Badge::Fresh(70));
    assert!(view.tooltip.contains("mouse") && view.tooltip.contains("busy"));
    assert!(!view.tooltip.contains("keyboard"));
    assert_eq!((view.devices.len(), view.lines), (2, lines));
}

#[test]
fn an_icon_without_devices_shows_no_number() {
    let states = [("mouse".to_owned(), BatteryState::Fresh { percent: 70 })];
    let mut view = build_view(&states, None, Language::English);
    view.arrange_icons(&choices(&["mouse"], false), Language::English);
    assert_eq!(view.badge, Badge::Unknown);
}

#[test]
fn every_plugged_in_device_can_have_its_own_icon() {
    let states = [
        device("old dock", BatteryState::Disconnected),
        device("mouse", BatteryState::Fresh { percent: 70 }),
        device("spare", BatteryState::Fresh { percent: 50 }),
        device("keyboard", BatteryState::Cached { percent: 20 }),
    ];
    let mut view = build_view(&states, None, Language::English);
    view.arrange_icons(&choices(&["spare"], true), Language::English);
    let icons = view.icons();
    let badges: Vec<Badge> = icons.iter().map(|icon| icon.badge).collect();
    assert_eq!(badges, [Badge::Fresh(70), Badge::Cached(20)]);
    assert!(icons[0].tooltip.ends_with("\nmouse: 70%"));
    assert!(icons[1].tooltip.contains("\nkeyboard: "));
    // One icon for all again.
    view.arrange_icons(&choices(&["spare"], false), Language::English);
    assert_eq!(view.icons().len(), 1);
}

#[test]
fn one_icon_stays_when_nothing_is_plugged_in() {
    let states = [device("dock", BatteryState::Disconnected)];
    let mut view = build_view(&states, None, Language::English);
    view.arrange_icons(&choices(&[], true), Language::English);
    assert_eq!(view.icons().len(), 1);
    assert!(view.tooltip.contains("dock"));
}

#[test]
fn an_icon_has_the_color_of_the_device_it_shows() {
    let states = [
        device("mouse", BatteryState::Fresh { percent: 70 }),
        device("keyboard", BatteryState::Fresh { percent: 60 }),
    ];
    let mut view = build_view(&states, None, Language::English);
    let mut choices = choices(&[], false);
    choices.colors = [("keyboard".to_owned(), IconColor::Teal)].into();
    // One icon: the keyboard has the lowest charge.
    view.arrange_icons(&choices, Language::English);
    assert_eq!(view.icons()[0].color, Some(IconColor::Teal));
    choices.separate = true;
    view.arrange_icons(&choices, Language::English);
    let colors: Vec<_> = view.icons().iter().map(|icon| icon.color).collect();
    assert_eq!(colors, [None, Some(IconColor::Teal)]);
}

#[test]
fn devices_with_the_same_name_are_told_apart_on_the_icons() {
    // Two docks with the same own name, two cables with the same model.
    let text = "dock #1=Mouse | icon=off | color=teal\ndock #2=Mouse\ncable #1= | icon=off\n";
    let mut names = Names::parse(text);
    let model = |cable: &str| (cable.to_owned(), "AJ159".to_owned());
    names.add_models([model("cable #1"), model("cable #2")].into());
    let all = [
        ("dock #1", 10),
        ("dock #2", 20),
        ("cable #1", 30),
        ("cable #2", 40),
    ];
    let states = all.map(|(name, percent)| {
        let state = BatteryState::Fresh { percent };
        (names.shown(name), state)
    });
    let mut view = build_view(&states, None, Language::English);
    let shown = |names: &Names| {
        names
            .off_icon()
            .iter()
            .map(|name| names.shown(name))
            .collect()
    };
    let choices = IconChoices {
        left_out: shown(&names),
        colors: [(names.shown("dock #1"), IconColor::Teal)].into(),
        separate: true,
    };
    view.arrange_icons(&choices, Language::English);
    let icons = view.icons();
    let badges: Vec<Badge> = icons.iter().map(|icon| icon.badge).collect();
    assert_eq!(badges, [Badge::Fresh(20), Badge::Fresh(40)]);
    // The own color of the hidden dock is not taken over either.
    assert!(icons.iter().all(|icon| icon.color.is_none()));
}
