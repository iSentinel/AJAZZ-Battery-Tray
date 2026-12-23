//! Tests for `ajazz history <FILE>`.

use ajazz_cli::{run, System, EXIT_OK, EXIT_USAGE};
use ajazz_hid::{HidBackend, HidError};

/// Run the tool; a device must never be opened. Returns (exit code,
/// standard output, standard error).
fn ajazz(args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
    let opener = || -> Result<Box<dyn HidBackend>, HidError> {
        panic!("history must not open the HID system");
    };
    let system = System {
        hid: &opener,
        sleep: &|_| {},
        now: &|| None,
    };
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, "".as_bytes(), &mut out, &mut err, &system);
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (code, text(out), text(err))
}

/// Write `text` to a file of this test and return its path.
fn file(test: &str, text: &str) -> String {
    let name = format!("ajazz-cli-history-{test}-{}.csv", std::process::id());
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, text).unwrap();
    path.to_str().unwrap().to_owned()
}

#[test]
fn a_history_file_is_summed_up() {
    let mut text = String::from("utc_timestamp,percent,state\n");
    for (minute, percent) in [(0, 60), (10, 59), (20, 58), (30, 57), (40, 56), (50, 55)] {
        text.push_str(&format!("2026-12-23T22:{minute:02}:00Z,{percent},online\n"));
    }
    text.push_str("half a li\n2026-12-23T23:00:00Z,54,online\n");
    let path = file("summary", &text);
    let (code, out, _) = ajazz(&["history", &path]);
    assert_eq!(code, EXIT_OK);
    assert!(out.contains("lines read:  7"), "{out}");
    assert!(out.contains("first line:  2026-12-23T22:00:00Z"));
    assert!(out.contains("last line:   2026-12-23T23:00:00Z"));
    assert!(out.contains("last state:  battery 54%"));
    assert!(out.contains("6.0% per hour over the last 60 minutes; about 9 hours left"));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_short_history_gives_no_estimate() {
    let text = "utc_timestamp,percent,state\n2026-12-23T22:00:00Z,,unavailable\n";
    let path = file("short", text);
    let (code, out, _) = ajazz(&["history", &path]);
    assert_eq!(code, EXIT_OK);
    assert!(out.contains("last state:  no fresh value"));
    assert!(out.contains("not enough measurements"));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn wrong_use_is_a_usage_error() {
    let empty = file("empty", "utc_timestamp,percent,state\n");
    for args in [
        vec!["history"],
        vec!["history", "a", "b"],
        vec!["history", "/no/such/file.csv"],
        vec!["history", &empty],
    ] {
        let (code, out, err) = ajazz(&args);
        assert_eq!((code, out.as_str()), (EXIT_USAGE, ""), "{args:?}");
        assert!(!err.is_empty());
    }
    std::fs::remove_file(empty).unwrap();
}
