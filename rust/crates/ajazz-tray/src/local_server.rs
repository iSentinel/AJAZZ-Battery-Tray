//! The local API listener: answers one read-only request at a time on
//! `127.0.0.1` with the latest battery values. The rules for requests
//! and answers are in [`crate::local_api`].

use crate::local_api::{
    check_request, header_state, response, HeaderState, Snapshot, MAX_HEADER_BYTES,
};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The latest snapshot, shared by the worker (writes) and the listener
/// (reads). `None` until the first reading.
pub type Store = Arc<Mutex<Option<Snapshot>>>;

/// A caller gets this long for its whole request and the answer.
const TIME_PER_CALLER: Duration = Duration::from_secs(3);

/// The address of a listener on `port`: this computer only.
fn address(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

/// Read the request header of one caller. `None` when it is not a
/// proper header or does not arrive before `deadline`.
fn read_header(stream: &mut TcpStream, deadline: Instant) -> Option<String> {
    let mut buffer = vec![0u8; MAX_HEADER_BYTES];
    let mut used = 0;
    loop {
        let left = deadline.checked_duration_since(Instant::now())?;
        stream
            .set_read_timeout(Some(left.max(Duration::from_millis(1))))
            .ok()?;
        let count = stream.read(&mut buffer[used..]).ok()?;
        used += count;
        match header_state(&buffer[..used]) {
            HeaderState::Ready => return String::from_utf8(buffer[..used].to_vec()).ok(),
            HeaderState::Incomplete if count > 0 => {}
            _ => return None,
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

/// Answer one caller. Failures are ignored: the caller is gone.
fn serve(mut stream: TcpStream, access: &(u16, String), store: &Store) {
    let deadline = Instant::now() + TIME_PER_CALLER;
    let header = read_header(&mut stream, deadline);
    let (status, body) = answer_for(header.as_deref(), access, store);
    let _ = stream.set_write_timeout(Some(TIME_PER_CALLER));
    let _ = stream.write_all(&response(status, &body));
}

/// A running listener. It stops when this value is dropped.
#[derive(Debug)]
pub struct ApiServer {
    port: u16,
    stop: Arc<AtomicBool>,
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
        std::thread::spawn(move || {
            let access = (port, token);
            for stream in listener.incoming() {
                if thread_stop.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(stream) = stream {
                    serve(stream, &access, &store);
                }
            }
        });
        Ok(Self { port, stop })
    }

    /// The port the listener uses.
    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for ApiServer {
    /// Stop the listener: mark it stopped, then knock once so it wakes
    /// up, sees the mark and closes the port.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect_timeout(&address(self.port), Duration::from_secs(1));
    }
}
