//! The local API listener: answers one read-only request at a time on
//! `127.0.0.1` with the latest battery values. The rules for requests
//! and answers are in [`crate::local_api`].

use crate::local_api::{
    check_request, header_state, response, HeaderState, Snapshot, MAX_HEADER_BYTES,
};
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The latest snapshot, shared by the worker (writes) and the listener
/// (reads). `None` until the first reading.
pub type Store = Arc<Mutex<Option<Snapshot>>>;

/// A caller gets this long to send its whole request.
const TIME_PER_CALLER: Duration = Duration::from_secs(3);

/// Sending the answer may take this long at most.
const WRITE_TIME: Duration = Duration::from_secs(1);

/// The address of a listener on `port`: this computer only.
fn address(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

/// While waiting for a caller's bytes, the listener looks this often
/// whether it was told to stop.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// What reading a request header ended with.
enum Header {
    /// A whole header.
    Read(String),
    /// Not a proper header, or it did not arrive in time.
    Refused,
    /// The listener was stopped meanwhile: nothing may be answered.
    Stopped,
}

/// True for the error a read gives when its waiting time ran out.
fn timed_out(error: &std::io::Error) -> bool {
    matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// Read the request header of one caller, until `deadline` at most.
/// The wait is cut into short pieces so a stop is noticed quickly.
fn read_header(stream: &mut TcpStream, deadline: Instant, stop: &AtomicBool) -> Header {
    let mut buffer = vec![0u8; MAX_HEADER_BYTES];
    let mut used = 0;
    loop {
        if stop.load(Ordering::SeqCst) {
            return Header::Stopped;
        }
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return Header::Refused;
        };
        let wait = left.clamp(Duration::from_millis(1), LOOK_EVERY);
        if stream.set_read_timeout(Some(wait)).is_err() {
            // Without a time limit a silent caller could hold the listener.
            return Header::Refused;
        }
        let count = match stream.read(&mut buffer[used..]) {
            Ok(count) => count,
            Err(error) if timed_out(&error) => continue,
            Err(_) => return Header::Refused,
        };
        used += count;
        match header_state(&buffer[..used]) {
            HeaderState::Ready => {
                let text = String::from_utf8(buffer[..used].to_vec());
                return text.map_or(Header::Refused, Header::Read);
            }
            HeaderState::Incomplete if count > 0 => {}
            _ => return Header::Refused,
        }
    }
}

/// The status and the body for a request header.
fn answer_for(header: Option<&str>, access: &(u16, String), store: &Store) -> (u16, Vec<u8>) {
    let (port, token) = access;
    let status = header.map_or(400, |header| check_request(header, *port, token));
    if status != 200 {
        return (status, Vec::new());
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok();
    let snapshot = store.lock().ok().and_then(|latest| latest.clone());
    let json = snapshot
        .zip(now)
        .and_then(|(snapshot, now)| snapshot.to_json(now.as_secs()));
    // Nothing read yet (or no usable clock): "try again later".
    json.map_or((503, Vec::new()), |json| (200, json.into_bytes()))
}

/// Answer one caller. Failures are ignored: the caller is gone. A
/// caller that is still being served when the listener is stopped gets
/// no answer at all, so the token stops working at that moment.
fn serve(mut stream: TcpStream, access: &(u16, String), store: &Store, stop: &AtomicBool) {
    let deadline = Instant::now() + TIME_PER_CALLER;
    let header = match read_header(&mut stream, deadline, stop) {
        Header::Read(header) => Some(header),
        Header::Refused => None,
        Header::Stopped => return,
    };
    let (status, body) = answer_for(header.as_deref(), access, store);
    if stop.load(Ordering::SeqCst) {
        return;
    }
    // No answer without a time limit: a caller that never reads must
    // not hold the listener.
    if stream.set_write_timeout(Some(WRITE_TIME)).is_ok() {
        let _ = stream.write_all(&response(status, &body));
    }
}

/// Serve a caller that was just accepted. Its connection is switched
/// to waiting reads with time limits first; a caller for which that
/// fails is dropped unanswered.
fn serve_blocking(stream: TcpStream, access: &(u16, String), store: &Store, stop: &AtomicBool) {
    if stream.set_nonblocking(false).is_ok() {
        serve(stream, access, store, stop);
    }
}

/// A running listener. Dropping this value stops it and waits until
/// it has closed its port.
#[derive(Debug)]
pub struct ApiServer {
    port: u16,
    stop: Arc<AtomicBool>,
    /// The listener thread; taken when it is waited for.
    thread: Option<JoinHandle<()>>,
}

impl ApiServer {
    /// Start listening on `127.0.0.1` only, on `port` (0 lets the
    /// system pick a free one). A caller must send `token`, the secret
    /// made new at every start. Fails when the port is in use.
    pub fn start(store: Store, token: String, port: u16) -> std::io::Result<Self> {
        let listener = TcpListener::bind(address(port))?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        // The listener never waits for a caller without looking at the
        // stop mark in between.
        listener.set_nonblocking(true)?;
        let thread = std::thread::spawn(move || {
            let access = (port, token);
            while !thread_stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => serve_blocking(stream, &access, &store, &thread_stop),
                    Err(_) => std::thread::sleep(LOOK_EVERY),
                }
            }
        });
        Ok(Self {
            port,
            stop,
            thread: Some(thread),
        })
    }

    /// The port the listener uses.
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for ApiServer {
    /// Stop the listener: mark it stopped and wait until it has
    /// closed the port.
    ///
    /// The wait is short: the listener looks at the mark every 50
    /// milliseconds, also while a caller is sending, and one answer
    /// already being written takes one second at most. Afterwards
    /// nobody is answered with the old token and the port is free for
    /// a new start.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
