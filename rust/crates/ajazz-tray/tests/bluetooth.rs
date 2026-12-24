//! Tests for reading what the Linux tool `busctl` prints about
//! Bluetooth devices.

use ajazz_core::monitor::BatteryState;
use ajazz_tray::bluetooth::{
    device_from, device_paths, identity, is_candidate_name, known_device, merged, properties,
    states, BluetoothDevice, Property, MAX_DEVICES,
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

/// The answer of BlueZ about a device: name, paired, connected.
fn answer(name: &str, paired: bool, connected: bool) -> String {
    format!("s \"{name}\"\nb {paired}\nb {connected}\n")
}

#[test]
fn a_connected_device_with_a_level_gets_its_charge() {
    let known = identity(&answer("AJ159 APEX", true, true)).unwrap();
    let device = device_from(known, Some("y 87\n"));
    assert_eq!(device.name, "AJ159 APEX");
    assert_eq!(device.percent, Some(87));
}

#[test]
fn devices_only_seen_nearby_and_other_brands_are_left_out() {
    // Not paired: BlueZ lists it only because it was seen nearby.
    assert_eq!(identity(&answer("AJ159 APEX", false, true)), None);
    // Paired, but not an AJAZZ name: its battery is never asked for.
    assert_eq!(identity(&answer("Headphones", true, true)), None);
    // Answers that are not understood give no device.
    for wrong in ["", "b true\nb true\n", "s \"AJ159\"\nb true\n", "y 1\n"] {
        assert_eq!(identity(wrong), None, "{wrong:?}");
    }
}

#[test]
fn no_charge_without_a_connection_or_a_sensible_level() {
    let percent = |connected, battery| {
        let known = identity(&answer("AJ159 APEX", true, connected)).unwrap();
        device_from(known, battery).percent
    };
    assert_eq!(percent(false, Some("y 87\n")), None);
    assert_eq!(percent(true, None), None);
    assert_eq!(percent(true, Some("y 101\n")), None);
    assert_eq!(percent(true, Some("y 0\n")), None);
    assert_eq!(percent(true, Some("")), None);
    assert_eq!(percent(true, Some("y 1\n")), Some(1));
    assert_eq!(percent(true, Some("y 100\n")), Some(100));
}

#[test]
fn a_long_list_of_devices_is_cut_short() {
    let line = |number: usize| {
        format!(
            "/org/bluez/hci0/dev_00_00_00_00_{:02X}_{:02X}\n",
            number / 256,
            number % 256
        )
    };
    let tree: String = (0..500).map(line).collect();
    let paths = device_paths(&tree);
    assert_eq!(paths.len(), MAX_DEVICES);
    assert_eq!(paths[0], "/org/bluez/hci0/dev_00_00_00_00_00_00");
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
                BatteryState::Cached { percent: 64 }
            ),
            ("Bluetooth AJAZZ AJ179".to_owned(), BatteryState::Unknown),
        ]
    );
}

#[test]
fn a_device_listed_twice_is_shown_once_with_its_charge() {
    let at = |address: &str, device| (address.to_owned(), device);
    let listed = vec![
        at("bb", known_device("B mouse", true, None)),
        at("aa", known_device("A mouse", false, Some(50))),
        at("bb", known_device("B mouse", true, Some(71))),
        at("aa", known_device("A mouse", true, Some(200))),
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

#[test]
fn two_devices_with_the_same_name_both_stay() {
    let at = |address: &str, percent| (address.to_owned(), known_device("AJ159", true, percent));
    // Two mice of one model; the first is also listed a second time.
    let listed = vec![at("11", Some(80)), at("22", Some(9)), at("11", None)];
    let kept = merged(listed);
    assert_eq!(
        kept,
        vec![
            known_device("AJ159", true, Some(80)),
            known_device("AJ159", true, Some(9)),
        ]
    );
    // Both get their own menu line, so the low one is not hidden.
    assert_eq!(
        states(&kept),
        vec![
            (
                "Bluetooth AJ159".to_owned(),
                BatteryState::Cached { percent: 80 }
            ),
            (
                "Bluetooth AJ159 #2".to_owned(),
                BatteryState::Cached { percent: 9 }
            ),
        ]
    );
}

#[test]
fn one_device_under_two_names_keeps_its_ajazz_name_and_charge() {
    let at = |address: &str, name: &str, percent| {
        (address.to_owned(), known_device(name, true, percent))
    };
    let middle = || at("22", "Middle AJAZZ", Some(40));
    let shown = vec![
        (
            "Bluetooth AJ159".to_owned(),
            BatteryState::Cached { percent: 63 },
        ),
        (
            "Bluetooth Middle AJAZZ".to_owned(),
            BatteryState::Cached { percent: 40 },
        ),
    ];
    // The same address appears as "AJ159" without a charge and as
    // "Zeta mouse" with one, with another device between them. In
    // both orders the menu shows the AJAZZ name with the charge.
    let orders = [
        vec![
            at("11", "AJ159", None),
            middle(),
            at("11", "Zeta mouse", Some(63)),
        ],
        vec![
            at("11", "Zeta mouse", Some(63)),
            middle(),
            at("11", "AJ159", None),
        ],
    ];
    for listed in orders {
        let kept = merged(listed);
        assert_eq!(kept.len(), 2);
        assert_eq!(states(&kept), shown);
    }
    // A later entry without a charge never takes a charge away.
    let listed = vec![at("11", "AJ159", Some(63)), at("11", "Zeta mouse", None)];
    assert_eq!(merged(listed), vec![known_device("AJ159", true, Some(63))]);
}

#[test]
fn a_numbered_line_never_gets_the_name_of_another_device() {
    let device = |name: &str| known_device(name, true, Some(50));
    // One device is really called "AJ159 #2".
    let lines = states(&[device("AJ159"), device("AJ159 #2"), device("AJ159")]);
    let names: Vec<&str> = lines.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Bluetooth AJ159",
            "Bluetooth AJ159 #2",
            "Bluetooth AJ159 #3"
        ]
    );
}

#[test]
fn entries_without_an_address_are_never_put_together() {
    let unknown = |percent| (String::new(), known_device("AJ159", true, percent));
    let kept = merged(vec![unknown(Some(80)), unknown(None), unknown(Some(12))]);
    assert_eq!(kept.len(), 3);
    assert_eq!(states(&kept).len(), 3);
    assert_eq!(states(&kept)[2].0, "Bluetooth AJ159 #3");
}
