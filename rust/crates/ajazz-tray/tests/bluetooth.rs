//! Tests for reading what the Linux tool `busctl` prints about
//! Bluetooth devices.

use ajazz_core::monitor::BatteryState;
use ajazz_tray::bluetooth::{
    device_from, device_paths, is_candidate_name, known_device, merged, properties, states,
    BluetoothDevice, Property,
};

#[test]
fn only_remote_devices_are_picked_from_the_tree() {
    let tree = "└─/org\n  └─/org/bluez\n    └─/org/bluez/hci0\n      ├─/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF\n/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF\n  /org/bluez/hci1/dev_11_22_33_44_55_66  \n/org/bluez/hci0/dev_AA_BB/service0010\n/org/bluez/hci0\n/org/bluez/hciX/dev_AA\n/org/bluez/hci0/dev_\n";
    assert_eq!(
        device_paths(tree),
        vec![
            "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF",
            "/org/bluez/hci1/dev_11_22_33_44_55_66"
        ]
    );
}

#[test]
fn printed_values_are_read_line_by_line() {
    let output = "s \"AJ159 \\\"APEX\\\" \\\\ mouse\"\nb true\ny 100\nq 7\ny 300\nb maybe\n";
    assert_eq!(
        properties(output),
        vec![
            Property::Text("AJ159 \"APEX\" \\ mouse".to_owned()),
            Property::Flag(true),
            Property::Number(100),
        ]
    );
    assert!(properties("s no quotes\n").is_empty());
}

#[test]
fn a_connected_device_with_a_level_gets_its_charge() {
    let device = device_from("s \"AJ159 APEX\"\nb true\n", Some("y 87\n")).unwrap();
    assert_eq!(device.name, "AJ159 APEX");
    assert_eq!(device.percent, Some(87));
}

#[test]
fn no_charge_without_a_connection_or_a_sensible_level() {
    let identity = "s \"AJ159 APEX\"\nb true\n";
    let percent = |identity: &str, battery| device_from(identity, battery).unwrap().percent;
    assert_eq!(percent("s \"AJ159 APEX\"\nb false\n", Some("y 87\n")), None);
    assert_eq!(percent(identity, None), None);
    assert_eq!(percent(identity, Some("y 101\n")), None);
    assert_eq!(percent(identity, Some("")), None);
    assert_eq!(percent(identity, Some("y 0\n")), Some(0));
    // Without a readable name there is no device at all.
    assert_eq!(device_from("b true\n", Some("y 87\n")), None);
    assert_eq!(device_from("", None), None);
}

#[test]
fn only_names_that_look_like_ajazz_are_shown() {
    for name in ["AJAZZ AJ199", "aj159 apex", " My Aj179 ", "Ajazz"] {
        assert!(is_candidate_name(name), "{name}");
    }
    for name in ["", "MX Master 3", "AirPods", "AJ15"] {
        assert!(!is_candidate_name(name), "{name}");
    }
    let device = |name: &str, percent| BluetoothDevice {
        name: name.to_owned(),
        percent,
    };
    let seen = [
        device("AJ159 APEX", Some(64)),
        device("Headphones", Some(90)),
        device("AJAZZ AJ179", None),
    ];
    assert_eq!(
        states(&seen),
        vec![
            (
                "Bluetooth AJ159 APEX".to_owned(),
                BatteryState::Fresh { percent: 64 }
            ),
            ("Bluetooth AJAZZ AJ179".to_owned(), BatteryState::Unknown),
        ]
    );
}

#[test]
fn a_device_listed_twice_is_shown_once_with_its_charge() {
    let listed = vec![
        known_device("B mouse", true, None),
        known_device("A mouse", false, Some(50)),
        known_device("B mouse", true, Some(71)),
        known_device("A mouse", true, Some(200)),
    ];
    assert_eq!(
        merged(listed),
        vec![
            known_device("A mouse", true, None),
            known_device("B mouse", true, Some(71)),
        ]
    );
    assert!(merged(Vec::new()).is_empty());
}
