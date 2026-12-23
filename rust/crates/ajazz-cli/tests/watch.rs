//! Tests for `ajazz watch` with a scripted fake HID system: each reading
//! takes the next step of the script. No hardware and no real waiting.

use ajazz_cli::{run, System, EXIT_OK, EXIT_USAGE};
use ajazz_hid::{DeviceId, FeatureDevice, HidBackend, HidError, InterfaceInfo};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// What the fake system shows during one reading.
#[derive(Clone)]
enum Step {
    /// The dock is present and answers with this reply prefix.
    Dock([u8; 8]),
    /// The dock is not in the device list.
    NoDock,
    /// The device list cannot be read.
    ListError,
}

const AWAKE_60: Step = Step::Dock([0, 0, 0, 60, 1, 0, 1, 2]);
const AWAKE_24: Step = Step::Dock([0, 0, 0, 24, 1, 0, 1, 2]);
const ASLEEP_23: Step = Step::Dock([0, 0, 0, 23, 1, 1, 1, 2]);

/// Fake device that answers every read with the same reply prefix.
struct FakeDevice([u8; 8]);

impl FeatureDevice for FakeDevice {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        assert!(ajazz_protocol::apex_request::is_approved_request(report));
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let mut reply = self.0.to_vec();
        reply[0] = report_id;
        reply.resize(length, 0);
        Ok(reply)
    }
}

/// Fake HID system that walks through the script, one step per listing.
/// The first listing is made when the command starts, before any reading.
struct ScriptedHid {
    script: Vec<Step>,
    listings: Rc<Cell<usize>>,
}

impl ScriptedHid {
    /// The step of the current reading.
    fn current(&self) -> Step {
        let reading = self.listings.get().saturating_sub(2);
        self.script[reading.min(self.script.len() - 1)].clone()
    }
}

impl HidBackend for ScriptedHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        self.listings.set(self.listings.get() + 1);
        match self.current() {
            Step::ListError => Err(HidError::System("busy".into())),
            Step::NoDock => Ok(vec![]),
            Step::Dock(_) => Ok(vec![InterfaceInfo {
                position: 0,
                identity: DeviceId::of(b"dock"),
                vendor_id: 0x3151,
                product_id: 0x5007,
                usage_page: 0xFFFF,
                usage: 0x02,
                interface_number: 2,
                product: None,
            }]),
        }
    }

    fn open(&self, _position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        match self.current() {
            Step::Dock(reply) => Ok(Box::new(FakeDevice(reply))),
            _ => Err(HidError::System("gone".into())),
        }
    }
}

/// Run `ajazz watch` over a script. Returns (exit code, output lines,
/// total time the command asked to wait).
fn watch(args: &str, script: &[Step]) -> (i32, Vec<String>, Duration) {
    let args: Vec<String> = args.split_whitespace().map(String::from).collect();
    let waited = Cell::new(Duration::ZERO);
    let opener = || -> Result<Box<dyn HidBackend>, HidError> {
        Ok(Box::new(ScriptedHid {
            script: script.to_vec(),
            listings: Rc::new(Cell::new(0)),
        }))
    };
    let sleep = |time: Duration| waited.set(waited.get() + time);
    let system = System {
        hid: &opener,
        sleep: &sleep,
        now: &|| None,
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, "".as_bytes(), &mut out, &mut err, &system);
    let text = String::from_utf8(out).unwrap() + &String::from_utf8(err).unwrap();
    (code, text.lines().map(String::from).collect(), waited.get())
}

const DOCK: &str = "2.4 GHz dock 3151:5007 #1";

#[test]
fn prints_only_changes_and_alerts() {
    let script = [AWAKE_60, AWAKE_60, AWAKE_24, ASLEEP_23, ASLEEP_23];
    let (code, lines, _) = watch("watch --count 5", &script);
    assert_eq!(code, EXIT_OK);
    assert_eq!(
        lines,
        vec![
            format!("[+00:00:00] {DOCK}: battery 60%"),
            format!("[+00:01:00] {DOCK}: battery 24%"),
            format!("[+00:01:00] {DOCK}: ALERT: battery below 25%"),
            format!("[+00:01:30] {DOCK}: no fresh value (mouse asleep?); last known 23%"),
        ]
    );
}

#[test]
fn unplugging_is_reported_after_two_readings() {
    let script = [AWAKE_60, Step::NoDock, Step::NoDock, Step::NoDock];
    let (_, lines, _) = watch("watch --count 4 --interval 15", &script);
    assert_eq!(
        lines,
        vec![
            format!("[+00:00:00] {DOCK}: battery 60%"),
            format!("[+00:00:30] {DOCK}: receiver unplugged"),
            format!("[+00:00:30] {DOCK}: ALERT: receiver disconnected"),
        ]
    );
}

#[test]
fn failed_device_listing_is_not_a_disconnect() {
    let script = [AWAKE_60, Step::ListError, Step::ListError, AWAKE_60];
    let (_, lines, _) = watch("watch --count 4", &script);
    assert_eq!(lines.len(), 3);
    assert!(lines[1].contains("cannot read the device list"));
    assert!(!lines.iter().any(|line| line.contains("unplugged")));
}

#[test]
fn no_dock_is_said_once_and_the_tool_keeps_waiting() {
    let script = [Step::NoDock, Step::NoDock, AWAKE_60];
    let (code, lines, waited) = watch("watch --count 3 --interval 120", &script);
    assert_eq!(code, EXIT_OK);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("no supported dock or cabled mouse found; waiting"));
    assert_eq!(lines[1], format!("[+00:04:00] {DOCK}: battery 60%"));
    // Two waits of 120 s between three readings, plus the short reply
    // delay of the one battery request that was sent.
    assert!(waited >= Duration::from_secs(240) && waited < Duration::from_secs(241));
}

#[test]
fn bad_options_are_usage_errors() {
    let bad = [
        "watch --interval 7",
        "watch --interval",
        "watch --count 0",
        "watch --count many",
        "watch --verbose",
    ];
    for args in bad {
        let (code, _, _) = watch(args, &[AWAKE_60]);
        assert_eq!(code, EXIT_USAGE, "{args}");
    }
}
