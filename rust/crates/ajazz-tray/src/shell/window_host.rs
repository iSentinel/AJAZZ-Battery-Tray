//! The tray's side of the program window: starts it as a second process
//! and talks to it (see [`ajazz_tray::window_link`]).

use super::Message;
use std::io::{self, BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use tao::event_loop::EventLoopProxy;

/// The argument that starts this program as the window.
pub(crate) const WINDOW_ARGUMENT: &str = "--window";

/// An open window. Dropping this closes it.
pub(crate) struct WindowHost(Sender<String>);

/// Write each block to the window. Ends when the window is gone or the
/// tray lets go of it; the closed pipe then tells the window to close.
fn write_blocks(mut pipe: ChildStdin, blocks: &Receiver<String>) {
    for block in blocks {
        let written = pipe.write_all(block.as_bytes());
        if written.and_then(|()| pipe.flush()).is_err() {
            return;
        }
    }
}

/// Pass every click on to the main thread, then say how the window ended.
fn read_clicks(mut child: Child, pipe: ChildStdout, messages: &EventLoopProxy<Message>) {
    for id in BufReader::new(pipe).lines().map_while(Result::ok) {
        let _ = messages.send_event(Message::Chosen(id));
    }
    let failed = !child.wait().is_ok_and(|status| status.success());
    let _ = messages.send_event(Message::WindowClosed { failed });
}

impl WindowHost {
    /// Start the window. Clicks and its end arrive as messages.
    pub(crate) fn open(messages: EventLoopProxy<Message>) -> io::Result<Self> {
        let mut child = Command::new(std::env::current_exe()?)
            .arg(WINDOW_ARGUMENT)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let (Some(to), Some(from)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(io::Error::other("the window has no pipes"));
        };
        let (blocks, waiting) = channel();
        // On threads of their own, so a stuck window never holds up the
        // tray.
        std::thread::spawn(move || write_blocks(to, &waiting));
        std::thread::spawn(move || read_clicks(child, from, &messages));
        Ok(Self(blocks))
    }

    /// Send one block of lines to the window.
    pub(crate) fn send(&self, block: String) {
        // When the window is gone, `WindowClosed` is on its way.
        let _ = self.0.send(block);
    }
}
