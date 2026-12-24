//! The rules of the local API: a read-only answer with the battery
//! values for other programs on this computer (for example the Home
//! Assistant bridge in `integrations/`).
//!
//! The wire format and the request rules are the ones of the Windows
//! app, so the same client works with both. The answer never holds
//! device names, paths or serial numbers: a device is only a kind and
//! a number that is valid until the program closes.

use ajazz_core::history::format_time;
use ajazz_core::monitor::BatteryState;
use std::collections::BTreeMap;

/// The only address path that is answered.
pub const ROUTE: &str = "/v1/batteries";
/// The port on this computer the API listens on.
pub const PORT: u16 = 18789;
/// A request header may not be longer than this many bytes.
pub const MAX_HEADER_BYTES: usize = 8192;
/// At most this many devices of one kind are reported.
pub const MAX_DEVICES: usize = 64;
/// A measured value counts as fresh for five minutes.
pub const FRESH_SECONDS: u64 = 5 * 60;
/// A measured value is reported at all for one day.
pub const CACHED_SECONDS: u64 = 24 * 60 * 60;

/// Bytes as text, two capital hexadecimal letters per byte.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// What the bytes read from a caller so far amount to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderState {
    /// The empty line that ends the header has not arrived yet.
    Incomplete,
    /// A whole header and nothing after it.
    Ready,
    /// Too long, not plain ASCII, or bytes after the header.
    Bad,
}

/// Judge the bytes read so far.
pub fn header_state(bytes: &[u8]) -> HeaderState {
    let end = bytes.windows(4).position(|four| four == b"\r\n\r\n");
    match end {
        Some(start) if start + 4 == bytes.len() && bytes.is_ascii() => HeaderState::Ready,
        Some(_) => HeaderState::Bad,
        None if bytes.len() >= MAX_HEADER_BYTES => HeaderState::Bad,
        None => HeaderState::Incomplete,
    }
}

/// The header lines after the first as (name in small letters, value).
/// `None` for a line without a proper name or a name given twice.
fn header_fields(lines: &[&str]) -> Option<BTreeMap<String, String>> {
    let mut fields = BTreeMap::new();
    for line in lines {
        let (name, value) = line.split_once(':')?;
        let proper = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
        if name.is_empty() || !name.chars().all(proper) {
            return None;
        }
        let earlier = fields.insert(name.to_ascii_lowercase(), value.trim().to_owned());
        if earlier.is_some() {
            return None;
        }
    }
    Some(fields)
}

/// True when `given` is exactly `Bearer ` and the token. Every letter
/// is compared, so the time taken says nothing about where a wrong
/// token differs.
fn token_matches(given: &str, token: &str) -> bool {
    let Some(candidate) = given.strip_prefix("Bearer ") else {
        return false;
    };
    if candidate.len() != token.len() {
        return false;
    }
    let pairs = candidate.bytes().zip(token.bytes());
    pairs.fold(0, |differences, (left, right)| differences | (left ^ right)) == 0
}

/// The status of the fields of a well formed request: who asks, with
/// which token.
fn check_fields(fields: &BTreeMap<String, String>, port: u16, token: &str) -> u16 {
    let field = |name: &str| fields.get(name).map(String::as_str);
    if field("host") != Some(format!("127.0.0.1:{port}").as_str()) {
        return 400;
    }
    let has_body = field("content-length").is_some_and(|length| length != "0");
    if has_body || field("transfer-encoding").is_some() {
        return 400;
    }
    // A web page in a browser always names its origin; none may ask.
    if field("origin").is_some() {
        return 403;
    }
    if !field("authorization").is_some_and(|given| token_matches(given, token)) {
        return 401;
    }
    200
}

/// Decide how to answer a request header: 200 to answer with the
/// battery values, otherwise the HTTP status of the refusal.
///
/// Only `GET /v1/batteries HTTP/1.1` for `127.0.0.1:port` with the
/// right token and without a body is answered.
pub fn check_request(header: &str, port: u16, token: &str) -> u16 {
    let printable = |letter: char| matches!(letter, '\r' | '\n' | ' '..='~');
    let Some(lines) = header.strip_suffix("\r\n\r\n") else {
        return 400;
    };
    if header.len() > MAX_HEADER_BYTES || !header.chars().all(printable) {
        return 400;
    }
    let lines: Vec<&str> = lines.split("\r\n").collect();
    if lines.iter().any(|line| line.contains(['\r', '\n'])) {
        return 400;
    }
    let request: Vec<&str> = lines[0].split(' ').collect();
    let Some(fields) = header_fields(&lines[1..]) else {
        return 400;
    };
    if request.len() != 3 || request[2] != "HTTP/1.1" {
        return 400;
    }
    match (check_fields(&fields, port, token), request[0], request[1]) {
        (200, "GET", ROUTE) => 200,
        (200, "GET", _) => 404,
        (200, _, _) => 405,
        (refused, _, _) => refused,
    }
}

/// The whole HTTP answer for a status and a body.
pub fn response(status: u16, body: &[u8]) -> Vec<u8> {
    let (reason, extra) = match status {
        200 => ("OK", ""),
        400 => ("Bad Request", ""),
        401 => ("Unauthorized", "WWW-Authenticate: Bearer\r\n"),
        403 => ("Forbidden", ""),
        404 => ("Not Found", ""),
        405 => ("Method Not Allowed", "Allow: GET\r\n"),
        _ => ("Service Unavailable", ""),
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

/// The kind of receiver a value comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// An AJAZZ APEX dock or cable.
    ApexReceiver,
    /// An AULA keyboard dongle.
    AulaReceiver,
}

impl Source {
    /// The name of the kind in the answer.
    fn code(self) -> &'static str {
        match self {
            Source::ApexReceiver => "apex_receiver",
            Source::AulaReceiver => "aula_receiver",
        }
    }
}

/// One device in a snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// The kind of receiver.
    pub source: Source,
    /// Number of the device among its kind, from 1; valid until the
    /// program closes.
    pub slot: usize,
    /// What the program knows about the battery.
    pub state: BatteryState,
    /// When the value was measured, in seconds since 1970.
    pub measured: Option<u64>,
}

/// One line of the answer: status, fresh value, last known value and
/// the time of the measurement.
type Row = (&'static str, Option<u8>, Option<u8>, Option<u64>);

impl Entry {
    /// What to report at the moment `now`. A value gets older while it
    /// waits to be asked for: after five minutes it is "stale", after a
    /// day (or with a time in the future) it is not reported any more.
    fn row(self, now: u64) -> Row {
        let (percent, fresh) = match self.state {
            BatteryState::Fresh { percent } => (percent, true),
            BatteryState::Cached { percent } => (percent, false),
            BatteryState::Unknown => return ("not_checked", None, None, None),
            BatteryState::Disconnected => return ("disconnected", None, None, None),
        };
        let age = self.measured.and_then(|measured| now.checked_sub(measured));
        match age {
            Some(age) if age > CACHED_SECONDS => ("unavailable", None, None, None),
            Some(age) if fresh && age <= FRESH_SECONDS => {
                ("fresh", Some(percent), None, self.measured)
            }
            Some(_) if fresh => ("stale", None, Some(percent), self.measured),
            Some(_) => ("cached", None, Some(percent), self.measured),
            None => ("unavailable", None, None, None),
        }
    }

    /// The JSON object of this device at the moment `now`.
    fn json(self, now: u64) -> String {
        let (status, battery, last_known, measured) = self.row(now);
        let number = |value: Option<u8>| value.map_or("null".to_owned(), |value| value.to_string());
        let time = measured.map_or("null".to_owned(), |time| {
            format!("\"{}\"", format_time(time))
        });
        format!(
            "{{\"source\":\"{}\",\"sessionSlot\":{},\"status\":\"{status}\",\
             \"batteryPercent\":{},\"lastKnownPercent\":{},\"measuredAt\":{time}}}",
            self.source.code(),
            self.slot,
            number(battery),
            number(last_known)
        )
    }
}

/// Everything the program knew after one reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// When the reading was made, in seconds since 1970.
    pub generated: u64,
    /// Random text that changes with every start of the program, so a
    /// client notices that device numbers started anew.
    pub epoch: String,
    /// The devices, ordered by kind and number.
    pub entries: Vec<Entry>,
}

impl Snapshot {
    /// The JSON answer at the moment `now`, or `None` when the clock
    /// went back behind the reading (then nothing can be said safely).
    pub fn to_json(&self, now: u64) -> Option<String> {
        if now < self.generated {
            return None;
        }
        let devices: Vec<String> = self.entries.iter().map(|entry| entry.json(now)).collect();
        Some(format!(
            "{{\"schemaVersion\":1,\"generatedAt\":\"{}\",\"devices\":[{}],\"sessionEpoch\":\"{}\"}}",
            format_time(self.generated),
            devices.join(","),
            self.epoch
        ))
    }
}

/// Builds snapshots: remembers the number of every device and when
/// its value was last measured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publisher {
    epoch: String,
    slots: BTreeMap<(Source, String), usize>,
    measured: BTreeMap<(Source, String), u64>,
}

impl Publisher {
    /// A publisher for one run of the program. `epoch` is 32
    /// hexadecimal letters made from random bytes.
    pub fn new(epoch: String) -> Self {
        Self {
            epoch,
            slots: BTreeMap::new(),
            measured: BTreeMap::new(),
        }
    }

    /// The number of a device: the one it got when it was first seen,
    /// or the next free one of its kind. `None` when the kind is full.
    fn slot(&mut self, key: &(Source, String)) -> Option<usize> {
        if let Some(slot) = self.slots.get(key) {
            return Some(*slot);
        }
        let taken = self.slots.keys().filter(|(source, _)| *source == key.0);
        let next = taken.count() + 1;
        (next <= MAX_DEVICES).then(|| {
            self.slots.insert(key.clone(), next);
            next
        })
    }

    /// The snapshot for the device states read at `now`. The names in
    /// `devices` are used only to tell devices apart; they are not
    /// part of the snapshot.
    pub fn snapshot(&mut self, now: u64, devices: &[(Source, String, BatteryState)]) -> Snapshot {
        let mut entries = Vec::new();
        for (source, name, state) in devices {
            let key = (*source, name.clone());
            // A device without a number is not remembered at all, so
            // the memory used stays within the 64 devices per kind.
            let Some(slot) = self.slot(&key) else {
                continue;
            };
            if matches!(state, BatteryState::Fresh { .. }) {
                self.measured.insert(key.clone(), now);
            }
            entries.push(Entry {
                source: *source,
                slot,
                state: *state,
                measured: self.measured.get(&key).copied(),
            });
        }
        entries.sort_by_key(|entry| (entry.source, entry.slot));
        Snapshot {
            generated: now,
            epoch: self.epoch.clone(),
            entries,
        }
    }
}

/// The text of the file that tells the user how another program
/// reaches the API: the address and the secret token.
pub fn access_text(token: &str) -> String {
    format!(
        "AJAZZ tray: local API, for programs on this computer only.\n\
         Valid until the API is turned off or the program closes.\n\
         Keep the token to yourself.\n\n\
         Address: http://127.0.0.1:{PORT}{ROUTE}\n\
         Token: {token}\n"
    )
}
