//! Tests for the look for a newer version. No network is used.

use ajazz_tray::updates::{compare, fetch, DailyLook, Outcome, FAILED_WAIT, FIRST_WAIT, NEXT_WAIT};
use std::process::Command;
use std::time::Instant;

/// A list as GitHub sends it: tag and "is a draft" of each release.
fn listing_with_drafts(releases: &[(&str, bool)]) -> Vec<u8> {
    let entry = |(tag, draft): &(&str, bool)| {
        format!(r#"{{"tag_name":"{tag}","draft":{draft},"prerelease":true,"body":"text"}}"#)
    };
    let entries: Vec<String> = releases.iter().map(entry).collect();
    format!("[{}]", entries.join(",")).into_bytes()
}

/// A list of published releases with these tags.
fn listing(tags: &[&str]) -> Vec<u8> {
    let releases: Vec<(&str, bool)> = tags.iter().map(|tag| (*tag, false)).collect();
    listing_with_drafts(&releases)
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
        "rust-v0.03.0",
        "rust-v01.0.0",
        "rust-v1.0.00",
        "rust-v0.3.0/../x",
        "rust-v99999999999.0.0",
    ];
    assert_eq!(newer(&tags), None);
}

#[test]
fn a_version_counts_only_when_its_release_is_published() {
    let releases = [("rust-v0.4.0", true), ("rust-v0.3.0", false)];
    let outcome = compare("0.2.0", Some(&listing_with_drafts(&releases)));
    assert!(matches!(outcome, Outcome::Newer { version, .. } if version == "0.3.0"));
    let only_draft = listing_with_drafts(&releases[..1]);
    assert_eq!(compare("0.2.0", Some(&only_draft)), Outcome::NoNewer);
    // An entry of a list of tags says nothing about a release.
    let tag = br#"[{"ref":"refs/tags/rust-v0.4.0"},{"tag_name":"rust-v0.4.0"}]"#;
    assert_eq!(compare("0.2.0", Some(tag)), Outcome::NoNewer);
}

#[test]
fn releases_of_every_page_are_looked_at() {
    let pages = [
        listing(&["v9.0.0"]),
        listing(&["rust-v0.3.0"]),
        listing(&[]),
    ]
    .concat();
    let outcome = compare("0.2.0", Some(&pages));
    assert!(matches!(outcome, Outcome::Newer { version, .. } if version == "0.3.0"));
    let broken = [listing(&["rust-v0.3.0"]), b"{}".to_vec()].concat();
    assert_eq!(compare("0.2.0", Some(&broken)), Outcome::Failed);
}

#[test]
fn a_list_that_may_be_cut_off_never_says_there_is_nothing_newer() {
    let mut tags = vec!["v0.4.0"; 299];
    assert_eq!(newer(&tags), None);
    tags.push("v0.4.0");
    assert_eq!(compare("0.2.0", Some(&listing(&tags))), Outcome::Failed);
    tags[0] = "rust-v0.3.0";
    assert!(newer(&tags).is_some());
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

/// An outcome with this newer version.
fn found(version: &str) -> Outcome {
    let (version, page) = (version.to_owned(), String::new());
    Outcome::Newer { version, page }
}

#[test]
fn the_daily_look_runs_only_while_it_is_turned_on() {
    let start = Instant::now();
    let mut daily = DailyLook::default();
    assert!(!daily.is_due(false, start + NEXT_WAIT));
    // The wait starts when the switch is turned on, and starts again
    // after it was off.
    assert!(!daily.is_due(true, start));
    assert!(daily.is_due(true, start + FIRST_WAIT));
    assert!(!daily.is_due(false, start + FIRST_WAIT));
    assert!(!daily.is_due(true, start + FIRST_WAIT));
}

#[test]
fn the_next_look_comes_after_a_day_or_an_hour_after_a_failure() {
    for (outcome, wait) in [
        (Outcome::NoNewer, NEXT_WAIT),
        (Outcome::Failed, FAILED_WAIT),
    ] {
        let start = Instant::now();
        let mut daily = DailyLook::default();
        daily.is_due(true, start);
        assert!(!daily.is_news(&outcome, start));
        assert!(!daily.is_due(true, start + wait - FIRST_WAIT));
        assert!(daily.is_due(true, start + wait));
    }
}

#[test]
fn each_new_version_is_told_once() {
    let now = Instant::now();
    let mut daily = DailyLook::default();
    assert!(daily.is_news(&found("0.3.0"), now));
    assert!(!daily.is_news(&found("0.3.0"), now));
    assert!(!daily.is_news(&Outcome::NoNewer, now));
    assert!(daily.is_news(&found("0.4.0"), now));
}
