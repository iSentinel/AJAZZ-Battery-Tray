//! Tests for the look for a newer version. No network is used.

use ajazz_tray::updates::{compare, fetch, Outcome};
use std::process::Command;

/// A list as GitHub sends it, with these tags.
fn listing(tags: &[&str]) -> Vec<u8> {
    let entry = |tag: &&str| {
        format!(r#"{{"ref":"refs/tags/{tag}","node_id":"x","object":{{"type":"commit"}}}}"#)
    };
    let entries: Vec<String> = tags.iter().map(entry).collect();
    format!("[{}]", entries.join(",")).into_bytes()
}

/// The newer version found among `tags` by a program of version 0.2.0.
fn newer(tags: &[&str]) -> Option<(String, String)> {
    match compare("0.2.0", Some(&listing(tags))) {
        Outcome::Newer { version, page } => Some((version, page)),
        Outcome::NoNewer => None,
        Outcome::Failed => panic!("the list must be understood"),
    }
}

#[test]
fn the_newest_rust_release_is_offered_with_its_page() {
    // Compared as numbers: 0.10.0 is newer than 0.9.1.
    let tags = ["rust-v0.9.1", "rust-v0.10.0"];
    let page = "https://github.com/iSentinel/AJAZZ-Battery-Tray/releases/tag/rust-v0.10.0";
    assert_eq!(newer(&tags), Some(("0.10.0".into(), page.into())));
}

#[test]
fn other_apps_odd_tags_and_older_versions_are_not_offered() {
    assert_eq!(newer(&[]), None);
    let tags = [
        "v0.4.0-beta.1",
        "v9.0.0",
        "rust-v0.2.0",
        "rust-v0.1.9",
        "rust-v0.3",
        "rust-v0.3.0-beta.1",
        "rust-v+1.0.0",
        "rust-v0.3.0/../x",
        "rust-v99999999999.0.0",
    ];
    assert_eq!(newer(&tags), None);
}

#[test]
fn an_answer_that_is_no_list_is_a_failure() {
    let limited = br#"{"message":"API rate limit exceeded"}"#;
    for answer in [
        None,
        Some(&b""[..]),
        Some(&limited[..]),
        Some(&b"<html>"[..]),
    ] {
        assert_eq!(compare("0.2.0", answer), Outcome::Failed);
    }
    // Entries without the needed parts are passed over.
    assert_eq!(compare("0.2.0", Some(b"[{},1,null]")), Outcome::NoNewer);
}

#[test]
fn the_version_of_this_program_can_be_compared() {
    let outcome = compare(env!("CARGO_PKG_VERSION"), Some(b"[]"));
    assert_eq!(outcome, Outcome::NoNewer);
}

#[test]
fn a_missing_tool_gives_no_list() {
    assert_eq!(fetch(Command::new("/no/such/tool")), None);
}

/// A shell command that stands in for `curl`.
#[cfg(unix)]
fn stand_in(script: &str) -> Command {
    let mut shell = Command::new("/bin/sh");
    shell.args(["-c", script]);
    shell
}

#[cfg(unix)]
#[test]
fn only_a_whole_answer_of_a_tool_that_succeeded_counts() {
    assert_eq!(fetch(stand_in("printf '[]'")), Some(b"[]".to_vec()));
    assert_eq!(fetch(stand_in("printf '[]'; exit 22")), None);
    // An answer without an end is cut off instead of read forever.
    assert_eq!(fetch(stand_in("exec cat /dev/zero")), None);
}
