//! Tests for the rules of the local API: which requests are answered
//! and what the answer holds.

use ajazz_core::monitor::BatteryState::{Cached, Disconnected, Fresh, Unknown};
use ajazz_tray::local_api::{
    check_request, header_state, hex, response, HeaderState, Publisher, Source, CACHED_SECONDS,
    FRESH_SECONDS, MAX_DEVICES, MAX_HEADER_BYTES, PORT,
};
use ajazz_tray::local_server::{ApiServer, Store};
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};

const TOKEN: &str = "0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF";
const EPOCH: &str = "00112233445566778899AABBCCDDEEFF";
/// 2026-12-24T00:00:00Z.
const NOW: u64 = 1_798_070_400;

/// A request with the given first line and extra header lines.
fn request(first: &str, extra: &[&str]) -> String {
    let mut lines = vec![first.to_owned(), format!("Host: 127.0.0.1:{PORT}")];
    lines.extend(extra.iter().map(|line| (*line).to_owned()));
    format!("{}\r\n\r\n", lines.join("\r\n"))
}

/// The status for a request with the right token plus `extra` lines.
fn status(first: &str, extra: &[&str]) -> u16 {
    let token = format!("Authorization: Bearer {TOKEN}");
    let mut lines = vec![token.as_str()];
    lines.extend(extra);
    check_request(&request(first, &lines), PORT, TOKEN)
}

#[test]
fn only_the_one_read_request_with_the_token_is_answered() {
    assert_eq!(status("GET /v1/batteries HTTP/1.1", &[]), 200);
    assert_eq!(
        status("GET /v1/batteries HTTP/1.1", &["Content-Length: 0"]),
        200
    );
    assert_eq!(status("GET /v1/other HTTP/1.1", &[]), 404);
    assert_eq!(status("GET /v1/batteries?x=1 HTTP/1.1", &[]), 404);
    assert_eq!(status("POST /v1/batteries HTTP/1.1", &[]), 405);
    assert_eq!(status("DELETE /v1/other HTTP/1.1", &[]), 405);
}

#[test]
fn a_missing_or_wrong_token_is_refused() {
    let first = "GET /v1/batteries HTTP/1.1";
    assert_eq!(check_request(&request(first, &[]), PORT, TOKEN), 401);
    let wrong = [
        format!("Authorization: Bearer {}", TOKEN.replace('F', "E")),
        format!("Authorization: Bearer {}", &TOKEN[1..]),
        format!("Authorization: Bearer {TOKEN}0"),
        format!("Authorization: bearer {TOKEN}"),
        format!("Authorization: Basic {TOKEN}"),
    ];
    for line in wrong {
        let header = request(first, &[&line]);
        assert_eq!(check_request(&header, PORT, TOKEN), 401, "{line}");
    }
}

#[test]
fn web_pages_and_requests_with_a_body_are_refused() {
    let first = "GET /v1/batteries HTTP/1.1";
    assert_eq!(status(first, &["Origin: http://example.com"]), 403);
    assert_eq!(status(first, &["Content-Length: 5"]), 400);
    assert_eq!(status(first, &["Transfer-Encoding: chunked"]), 400);
}

#[test]
fn malformed_requests_are_refused() {
    let token = format!("Authorization: Bearer {TOKEN}");
    let good = request("GET /v1/batteries HTTP/1.1", &[&token]);
    assert_eq!(check_request(&good, PORT, TOKEN), 200);
    // Another host name or port: not a request typed for this API.
    assert_eq!(check_request(&good, PORT + 1, TOKEN), 400);
    assert_eq!(
        check_request(&good.replace("127.0.0.1", "localhost"), PORT, TOKEN),
        400
    );
    assert_eq!(
        check_request(&good.replace("HTTP/1.1", "HTTP/1.0"), PORT, TOKEN),
        400
    );
    assert_eq!(check_request(good.trim_end(), PORT, TOKEN), 400);
    assert_eq!(status("GET  /v1/batteries HTTP/1.1", &[]), 400);
    assert_eq!(
        status("GET /v1/batteries HTTP/1.1", &["no colon here"]),
        400
    );
    assert_eq!(status("GET /v1/batteries HTTP/1.1", &["Bad name: x"]), 400);
    assert_eq!(
        status("GET /v1/batteries HTTP/1.1", &["host: 127.0.0.1:1"]),
        400
    );
    assert_eq!(status("GET /v1/batteries HTTP/1.1", &["X: tab\there"]), 400);
    let long = format!("X: {}", "a".repeat(MAX_HEADER_BYTES));
    assert_eq!(status("GET /v1/batteries HTTP/1.1", &[&long]), 400);
}

#[test]
fn a_header_is_ready_only_when_nothing_follows_it() {
    assert_eq!(header_state(b"GET / HTTP/1.1\r\n"), HeaderState::Incomplete);
    assert_eq!(header_state(b"GET / HTTP/1.1\r\n\r\n"), HeaderState::Ready);
    assert_eq!(
        header_state(b"GET / HTTP/1.1\r\n\r\nbody"),
        HeaderState::Bad
    );
    assert_eq!(
        header_state(b"GET /\xFF HTTP/1.1\r\n\r\n"),
        HeaderState::Bad
    );
    assert_eq!(
        header_state(&vec![b'a'; MAX_HEADER_BYTES]),
        HeaderState::Bad
    );
    assert_eq!(
        header_state(&vec![b'a'; MAX_HEADER_BYTES - 1]),
        HeaderState::Incomplete
    );
}

#[test]
fn the_answer_names_its_length_and_is_never_kept_by_a_browser() {
    let answer = String::from_utf8(response(200, b"{}")).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n"));
    assert!(answer.contains("\r\nContent-Length: 2\r\n"));
    assert!(answer.contains("\r\nCache-Control: no-store\r\n"));
    assert!(answer.ends_with("Connection: close\r\n\r\n{}"));
    let refused = String::from_utf8(response(401, b"")).unwrap();
    assert!(refused.starts_with("HTTP/1.1 401 Unauthorized\r\n"));
    assert!(refused.contains("\r\nWWW-Authenticate: Bearer\r\n"));
    assert!(String::from_utf8(response(405, b""))
        .unwrap()
        .contains("\r\nAllow: GET\r\n"));
    assert!(response(503, b"").starts_with(b"HTTP/1.1 503 Service Unavailable\r\n"));
}

#[test]
fn bytes_become_capital_hexadecimal_letters() {
    assert_eq!(hex(&[0x00, 0x1f, 0xab, 0xff]), "001FABFF");
}

/// The dock and the keyboard as the worker hands them over.
fn devices(
    dock: ajazz_core::monitor::BatteryState,
) -> Vec<(Source, String, ajazz_core::monitor::BatteryState)> {
    vec![
        (
            Source::AulaReceiver,
            "AULA L99 dongle 05AC:024F #1".to_owned(),
            Unknown,
        ),
        (
            Source::ApexReceiver,
            "2.4 GHz dock 3151:5007 #1".to_owned(),
            dock,
        ),
    ]
}

#[test]
fn the_answer_holds_kinds_and_numbers_but_no_device_names() {
    let mut publisher = Publisher::new(EPOCH.to_owned());
    let snapshot = publisher.snapshot(NOW, &devices(Fresh { percent: 57 }));
    let json = snapshot.to_json(NOW + 10).unwrap();
    let expected = format!(
        "{{\"schemaVersion\":1,\"generatedAt\":\"2026-12-24T00:00:00Z\",\"devices\":[\
         {{\"source\":\"apex_receiver\",\"sessionSlot\":1,\"status\":\"fresh\",\
         \"batteryPercent\":57,\"lastKnownPercent\":null,\"measuredAt\":\"2026-12-24T00:00:00Z\"}},\
         {{\"source\":\"aula_receiver\",\"sessionSlot\":1,\"status\":\"not_checked\",\
         \"batteryPercent\":null,\"lastKnownPercent\":null,\"measuredAt\":null}}],\
         \"sessionEpoch\":\"{EPOCH}\"}}"
    );
    assert_eq!(json, expected);
    assert!(!json.contains("3151") && !json.contains("dock") && !json.contains("L99"));
}

#[test]
fn a_value_gets_older_while_it_waits_to_be_asked_for() {
    let mut publisher = Publisher::new(EPOCH.to_owned());
    let snapshot = publisher.snapshot(NOW, &devices(Fresh { percent: 57 }));
    let at = |later: u64| snapshot.to_json(NOW + later).unwrap();
    assert!(at(FRESH_SECONDS).contains("\"status\":\"fresh\",\"batteryPercent\":57"));
    let stale = at(FRESH_SECONDS + 1);
    assert!(stale.contains("\"status\":\"stale\",\"batteryPercent\":null,\"lastKnownPercent\":57"));
    assert!(stale.contains("\"measuredAt\":\"2026-12-24T00:00:00Z\""));
    assert!(at(CACHED_SECONDS).contains("\"status\":\"stale\""));
    let gone = at(CACHED_SECONDS + 1);
    assert!(gone.contains("\"status\":\"unavailable\",\"batteryPercent\":null,\"lastKnownPercent\":null,\"measuredAt\":null"));
    // A clock that went back: nothing is said.
    assert_eq!(snapshot.to_json(NOW - 1), None);
}

#[test]
fn a_last_known_value_keeps_the_time_it_was_measured() {
    let mut publisher = Publisher::new(EPOCH.to_owned());
    publisher.snapshot(NOW, &devices(Fresh { percent: 57 }));
    let later = publisher.snapshot(NOW + 600, &devices(Cached { percent: 57 }));
    let json = later.to_json(NOW + 600).unwrap();
    assert!(json.contains("\"status\":\"cached\",\"batteryPercent\":null,\"lastKnownPercent\":57,\"measuredAt\":\"2026-12-24T00:00:00Z\""));
    let unplugged = publisher.snapshot(NOW + 700, &devices(Disconnected));
    assert!(unplugged.to_json(NOW + 700).unwrap().contains("\"status\":\"disconnected\",\"batteryPercent\":null,\"lastKnownPercent\":null,\"measuredAt\":null"));
    // A last known value nobody measured in this run is not reported.
    let mut fresh_start = Publisher::new(EPOCH.to_owned());
    let unknown_age = fresh_start.snapshot(NOW, &devices(Cached { percent: 40 }));
    assert!(unknown_age
        .to_json(NOW)
        .unwrap()
        .contains("\"source\":\"apex_receiver\",\"sessionSlot\":1,\"status\":\"unavailable\""));
}

#[test]
fn a_device_keeps_its_number_and_a_kind_holds_at_most_64() {
    let mut publisher = Publisher::new(EPOCH.to_owned());
    let dock = |number: usize| (Source::ApexReceiver, format!("dock #{number}"), Unknown);
    let first = publisher.snapshot(NOW, &[dock(2)]);
    assert_eq!(first.entries[0].slot, 1);
    // Another dock appears and sorts in front; the first keeps number 1.
    let second = publisher.snapshot(NOW, &[dock(1), dock(2)]);
    let slots: Vec<usize> = second.entries.iter().map(|entry| entry.slot).collect();
    assert_eq!(slots, vec![1, 2]);
    assert_eq!(second.entries[0].state, Unknown);
    let many: Vec<_> = (1..=MAX_DEVICES + 5).map(dock).collect();
    let full = publisher.snapshot(NOW, &many);
    assert_eq!(full.entries.len(), MAX_DEVICES);
    assert!(full
        .entries
        .iter()
        .all(|entry| (1..=MAX_DEVICES).contains(&entry.slot)));
    // Devices beyond the limit leave no trace, however many come by.
    let filled = publisher.clone();
    let extra = |number: usize| {
        let name = format!("extra #{number}");
        (Source::ApexReceiver, name, Fresh { percent: 50 })
    };
    let crowd: Vec<_> = (1..=1000).map(extra).collect();
    assert!(publisher.snapshot(NOW, &crowd).entries.is_empty());
    assert_eq!(publisher, filled);
}

/// Send `request` to the listener and return everything it answers.
fn ask(server: &ApiServer, request: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

/// A proper request for the listener, with `token`.
fn read_request(server: &ApiServer, token: &str) -> String {
    format!(
        "GET /v1/batteries HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {token}\r\n\r\n",
        server.port()
    )
}

#[test]
fn the_listener_answers_with_the_latest_values_only_for_the_token() {
    let store = Store::default();
    let server = ApiServer::start(store.clone(), TOKEN.to_owned(), 0).unwrap();
    // Nothing read yet: "try again later".
    assert!(ask(&server, &read_request(&server, TOKEN)).starts_with("HTTP/1.1 503 "));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut publisher = Publisher::new(EPOCH.to_owned());
    *store.lock().unwrap() = Some(publisher.snapshot(now, &devices(Fresh { percent: 57 })));
    let answer = ask(&server, &read_request(&server, TOKEN));
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    let body = answer.split("\r\n\r\n").nth(1).unwrap();
    assert!(body.starts_with("{\"schemaVersion\":1,") && body.contains("\"batteryPercent\":57"));
    assert!(answer.contains(&format!("Content-Length: {}\r\n", body.len())));
    let wrong = TOKEN.replace('0', "1");
    let refused = ask(&server, &read_request(&server, &wrong));
    assert!(refused.starts_with("HTTP/1.1 401 ") && refused.ends_with("\r\n\r\n"));
    assert!(ask(&server, "nonsense\r\n\r\n").starts_with("HTTP/1.1 400 "));
}

#[test]
fn a_caller_that_stops_halfway_gets_a_refusal_and_does_not_block_the_next() {
    let server = ApiServer::start(Store::default(), TOKEN.to_owned(), 0).unwrap();
    let mut silent = TcpStream::connect(("127.0.0.1", server.port())).unwrap();
    silent.write_all(b"GET /v1/batteries HTTP/1.1\r\n").unwrap();
    silent.shutdown(Shutdown::Write).unwrap();
    let mut answer = String::new();
    silent.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 400 "), "{answer}");
    // The listener is free for the next caller.
    assert!(ask(&server, &read_request(&server, TOKEN)).starts_with("HTTP/1.1 503 "));
}

#[test]
fn a_stopped_listener_gives_its_port_back() {
    let server = ApiServer::start(Store::default(), TOKEN.to_owned(), 0).unwrap();
    let port = server.port();
    // A second listener cannot take the same port while the first runs.
    assert!(ApiServer::start(Store::default(), TOKEN.to_owned(), port).is_err());
    drop(server);
    // Stopping waits for the port: a new start works at once.
    assert!(ApiServer::start(Store::default(), TOKEN.to_owned(), port).is_ok());
}

#[test]
fn a_caller_still_being_served_gets_nothing_once_the_api_is_turned_off() {
    let store = Store::default();
    let mut publisher = Publisher::new(EPOCH.to_owned());
    *store.lock().unwrap() = Some(publisher.snapshot(NOW, &devices(Fresh { percent: 57 })));
    let server = ApiServer::start(store.clone(), TOKEN.to_owned(), 0).unwrap();
    let (port, request) = (server.port(), read_request(&server, TOKEN));
    // The caller connects and sends only the first half of its request.
    let (first, second) = request.split_at(request.len() / 2);
    let mut caller = TcpStream::connect(("127.0.0.1", port)).unwrap();
    caller.write_all(first.as_bytes()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    let before = std::time::Instant::now();
    drop(server);
    assert!(before.elapsed() < std::time::Duration::from_secs(1));
    // The rest arrives after "off": the old token must not work.
    let _ = caller.write_all(second.as_bytes());
    let mut answer = String::new();
    let _ = caller.read_to_string(&mut answer);
    assert_eq!(answer, "");
    // The port is free at once, and the new listener has a new token.
    let again = ApiServer::start(store, TOKEN.replace('0', "1"), port).unwrap();
    assert!(ask(&again, &request).starts_with("HTTP/1.1 401 "));
}

#[test]
fn the_access_text_names_the_address_and_the_token() {
    let text = ajazz_tray::local_api::access_text(TOKEN);
    assert!(text.contains("Address: http://127.0.0.1:18789/v1/batteries\n"));
    assert!(text.ends_with(&format!("Token: {TOKEN}\n")));
}

#[cfg(unix)]
#[test]
fn the_file_with_the_token_is_readable_by_its_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let folder = std::env::temp_dir().join(format!("ajazz-api-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let file = folder.join("local-api.txt");
    ajazz_tray::report_file::replace_private(&file, b"Token: secret\n").unwrap();
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(std::fs::read(&file).unwrap(), b"Token: secret\n");
    std::fs::remove_dir_all(&folder).unwrap();
}
