//! Tests for the offline `ajazz` command line tool.

use ajazz_cli::{parse_hex, run, EXIT_NO_TRUSTED_BATTERY, EXIT_OK, EXIT_USAGE};

/// Run the tool with text arguments and optional standard input.
/// Returns (exit code, standard output, standard error).
fn ajazz(args: &str, stdin: &str) -> (i32, String, String) {
    let args: Vec<String> = args.split_whitespace().map(String::from).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(&args, stdin.as_bytes(), &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

#[test]
fn help_lists_commands_and_exit_codes() {
    for args in ["", "--help", "-h"] {
        let (code, out, _) = ajazz(args, "");
        assert_eq!(code, EXIT_OK);
        assert!(out.contains("decode") && out.contains("replay") && out.contains("EXIT CODES"));
    }
}

#[test]
fn decode_trusted_apex_reply() {
    let (code, out, _) = ajazz("decode --device apex 05 00 00 49", "");
    assert_eq!((code, out.trim()), (EXIT_OK, "battery 73% (legacy reply)"));
}

#[test]
fn decode_baseline_only_apex_reply_is_not_trusted() {
    let (code, out, _) = ajazz("decode --device apex 05 00 00 53 01 00 01 01 00 00", "");
    assert_eq!(code, EXIT_NO_TRUSTED_BATTERY);
    assert!(out.starts_with("not trusted"), "{out}");
}

#[test]
fn decode_aula_reply_without_report_id() {
    let reply = format!("20 01 00 53{}", " 00".repeat(28));
    let (code, out, _) = ajazz(&format!("decode --device aula-l99 {reply}"), "");
    assert_eq!((code, out.trim()), (EXIT_OK, "battery 83%"));
}

#[test]
fn replay_reads_stdin_and_skips_comments() {
    let input = "# saved replies\n05 00 00 64\n\n05 00 00 00\n";
    let (code, out, _) = ajazz("replay --device apex -", input);
    assert_eq!(code, EXIT_NO_TRUSTED_BATTERY);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "line 2: battery 100% (legacy reply)");
    assert!(lines[1].starts_with("line 4: no battery: zero battery field"));
}

#[test]
fn replay_stops_on_bad_hex() {
    let (code, out, _) = ajazz("replay --device apex -", "05 00 00 64\nzz\n");
    assert_eq!(code, EXIT_USAGE);
    assert!(out.contains("line 2: not hex bytes"));
}

#[test]
fn replay_without_replies_is_not_a_pass() {
    let (code, out, _) = ajazz("replay --device apex -", "# only a comment\n\n");
    assert_eq!(code, EXIT_USAGE);
    assert!(out.contains("no replies found"));
}

#[test]
fn wrong_arguments_explain_the_problem() {
    for args in [
        "decode",
        "decode --device mouse 05",
        "replay --device apex",
        "launch",
    ] {
        let (code, _, err) = ajazz(args, "");
        assert_eq!(code, EXIT_USAGE, "{args}");
        assert!(err.contains("ajazz --help"), "{args}");
    }
}

#[test]
fn hex_parsing_accepts_spaces_or_none() {
    assert_eq!(parse_hex("05 00 0a"), Some(vec![5, 0, 10]));
    assert_eq!(parse_hex("05000A"), Some(vec![5, 0, 10]));
    assert_eq!(parse_hex(""), Some(vec![]));
    assert_eq!(parse_hex("050"), None);
    assert_eq!(parse_hex("0g"), None);
    assert_eq!(parse_hex("é0"), None);
}
