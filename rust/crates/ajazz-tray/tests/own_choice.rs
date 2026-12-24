//! Tests for the choices the window makes for one device.

use ajazz_tray::icon::IconColor;
use ajazz_tray::names::{Names, HEADER, MAX_LENGTH};
use ajazz_tray::own_choice::{save_choice, with_choice, OwnChoice};
use ajazz_tray::settings::parse_alerts;

const DOCK: &str = "2.4 GHz dock 3151:5007 #1";

/// The choice of an own name.
fn name(name: &str) -> OwnChoice {
    OwnChoice::Name(name.to_owned())
}

#[test]
fn every_choice_arrives_with_its_device() {
    let choices = [
        name("Стол"),
        name(""),
        OwnChoice::Alerts(Some(parse_alerts("50,10"))),
        OwnChoice::Alerts(Some(parse_alerts(""))),
        OwnChoice::Alerts(None),
        OwnChoice::Interval(Some(300)),
        OwnChoice::Interval(None),
        OwnChoice::OnIcon(true),
        OwnChoice::OnIcon(false),
        OwnChoice::Color(Some(IconColor::Teal)),
        OwnChoice::Color(None),
        OwnChoice::UnplugAlert(true),
        OwnChoice::UnplugAlert(false),
    ];
    for choice in choices {
        let line = choice.to_line("dock | x\n#1");
        assert_eq!(line.lines().count(), 1);
        let arrived = OwnChoice::from_line(&line);
        assert_eq!(arrived, Some(("dock | x #1".to_owned(), choice)));
    }
    for line in [
        "own-alerts=7|a",
        "own-interval=1|a",
        "own-icon=on|a",
        "own-color=red|a",
        "own-name=a",
        "x",
    ] {
        assert_eq!(OwnChoice::from_line(line), None, "{line}");
    }
}

#[test]
fn a_new_name_changes_only_the_name_of_that_device() {
    let text = "# notes\nA=old | alerts=25 | interval=300\nB=other\nbroken line\n";
    let expected = "# notes\nA=new | alerts=25 | interval=300\nB=other\nbroken line\n";
    let changed = with_choice(text, "A", &name("new"));
    assert_eq!(changed, expected);
    // An empty name shows the device as usual again.
    let emptied = Names::parse(&with_choice(&changed, "A", &name(" ")));
    assert_eq!(emptied.shown("A"), "A");
    assert_eq!(emptied.intervals().get("A"), Some(&300));
}

#[test]
fn a_typed_name_cannot_add_levels_or_lines() {
    let text = with_choice("", DOCK, &name("x | alerts=\nB=y"));
    let names = Names::parse(&text);
    assert_eq!(names.own(DOCK), "x  alerts=B=y");
    assert!(names.alerts().is_empty() && names.own("B").is_empty());
    let long = with_choice("", DOCK, &name(&"я".repeat(MAX_LENGTH + 5)));
    assert_eq!(Names::parse(&long).own(DOCK), "я".repeat(MAX_LENGTH));
}

#[test]
fn a_choice_replaces_the_earlier_one_and_keeps_the_rest() {
    let text = "A=icon=off | alerts=soon | note | interval=60\nB=other | icon=off\n";
    let levels = OwnChoice::Alerts(Some(parse_alerts("10")));
    let text = with_choice(text, "A", &levels);
    let expected = "A=icon=off | note | interval=60 | alerts=10\nB=other | icon=off\n";
    assert_eq!(text, expected);
    let text = with_choice(&text, "A", &OwnChoice::OnIcon(false));
    let text = with_choice(&text, "A", &OwnChoice::Interval(None));
    let text = with_choice(&text, "A", &OwnChoice::Alerts(None));
    assert_eq!(text, "A=icon=off | note | icon=off\nB=other | icon=off\n");
    let text = with_choice(&text, "A", &OwnChoice::OnIcon(true));
    assert_eq!(text, "A=icon=off | note\nB=other | icon=off\n");
}

#[test]
fn a_choice_is_written_to_a_new_and_to_an_existing_file() {
    let folder = std::env::temp_dir().join(format!("ajazz-own-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let path = folder.join("device-names.txt");
    save_choice(&path, DOCK, &name("first")).unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().starts_with(HEADER));
    save_choice(&path, DOCK, &OwnChoice::OnIcon(false)).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches(DOCK).count(), 1);
    let names = Names::load(&path);
    assert_eq!(names.own(DOCK), "first");
    assert!(names.off_icon().contains(DOCK));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_device_the_file_cannot_hold_is_never_offered_or_saved() {
    let folder = std::env::temp_dir().join(format!("ajazz-unfit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let path = folder.join("device-names.txt");
    save_choice(&path, DOCK, &name("kept")).unwrap();
    let before = std::fs::read_to_string(&path).unwrap();
    for bluetooth_name in ["AJ159=2", "AJ159 ", "AJ159\t", "AJ\n159", "AJ159\u{7f}"] {
        let device = format!("Bluetooth {bluetooth_name}");
        // The window shows choices only for devices with a line.
        assert_eq!(Names::load(&path).line(&device), None, "{device:?}");
        for choice in [name("x"), OwnChoice::OnIcon(false)] {
            let saved = save_choice(&path, &device, &choice);
            assert_eq!(saved.unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
        }
        // Also not with the name as it arrives from the window.
        let arrived = OwnChoice::from_line(&name("x").to_line(&device));
        let (sent, choice) = arrived.unwrap();
        if sent == device {
            assert!(save_choice(&path, &sent, &choice).is_err());
        }
    }
    assert!(save_choice(&path, " AJ159", &name("x")).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    std::fs::remove_dir_all(folder).unwrap();
}
