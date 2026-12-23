//! Showing the mouse charge on the screen of the AJAZZ 8K dock, and
//! bringing back the dock's own date and time.
//!
//! Only the dock (`3151:5007`) has a screen. The device handed out for
//! the screen lets through nothing but the three screen messages of
//! [`ajazz_protocol::dock_screen`]. The timing is the one of the
//! official program, as used by the Linux app of this project.
//!
//! A new picture makes the dock show a short progress bar, and going
//! back to the clock takes the dock about nine seconds.

use crate::{FeatureDevice, HidError};
use ajazz_protocol::apex_request::{frame_reply, MIN_REQUEST_LEN};
use ajazz_protocol::dock_screen::{
    clock_confirmed, header_accepted, is_approved_message, is_whole_picture, show_clock_request,
};
use std::time::Duration;

pub use crate::dock_clock::{check_endpoint, is_clock_endpoint as is_screen_endpoint};

/// Pause before reading the dock's answer.
const REPLY_DELAY: Duration = Duration::from_millis(30);
/// Extra pause after the answer to the header, before the first frame.
const FIRST_FRAME_DELAY: Duration = Duration::from_millis(200);
/// Pause between data frames.
const FRAME_DELAY: Duration = Duration::from_millis(14);
/// Report IDs to read the answer with, as for the battery.
const REPLY_REPORT_IDS: [u8; 2] = [0x05, 0x00];

/// A device wrapper that lets only the screen messages through. It sits
/// directly in front of the operating system calls.
pub struct ScreenOnly<D>(D);

impl<D> ScreenOnly<D> {
    /// Wrap a device.
    pub fn new(device: D) -> Self {
        Self(device)
    }
}

impl<D: FeatureDevice> FeatureDevice for ScreenOnly<D> {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        if !is_approved_message(report) {
            return Err(HidError::NotApproved);
        }
        self.0.send_feature(report)
    }

    /// Only the dock's answer may be read: report `05` or `00`, in a
    /// buffer of exactly 65 bytes.
    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        if !REPLY_REPORT_IDS.contains(&report_id) || length != MIN_REQUEST_LEN {
            return Err(HidError::NotApproved);
        }
        self.0.get_feature(report_id, length)
    }
}

/// Send one message, wait a moment and say whether the dock's answer
/// passes `confirms`.
fn send_and_confirm(
    device: &mut dyn FeatureDevice,
    message: &[u8],
    wait: &dyn Fn(Duration),
    confirms: fn(&[u8]) -> bool,
) -> Result<(), HidError> {
    if !is_approved_message(message) {
        return Err(HidError::NotApproved);
    }
    device.send_feature(message)?;
    wait(REPLY_DELAY);
    for report_id in REPLY_REPORT_IDS {
        let answer = device.get_feature(report_id, MIN_REQUEST_LEN);
        if answer.is_ok_and(|raw| confirms(&frame_reply(report_id, &raw))) {
            return Ok(());
        }
    }
    Err(HidError::NotConfirmed)
}

/// Send one picture (header first, then its data frames) to an open
/// dock. The whole list is checked before anything is sent: it must be
/// exactly one complete picture (see [`is_whole_picture`]). The data is
/// sent only after the dock accepted the header.
pub fn show_picture(
    device: &mut dyn FeatureDevice,
    messages: &[Vec<u8>],
    wait: &dyn Fn(Duration),
) -> Result<(), HidError> {
    let (Some((header, frames)), true) = (messages.split_first(), is_whole_picture(messages))
    else {
        return Err(HidError::NotApproved);
    };
    send_and_confirm(device, header, wait, header_accepted)?;
    wait(FIRST_FRAME_DELAY);
    for frame in frames {
        device.send_feature(frame)?;
        wait(FRAME_DELAY);
    }
    Ok(())
}

/// Make an open dock drop the picture and show its date and time again.
pub fn show_clock(device: &mut dyn FeatureDevice, wait: &dyn Fn(Duration)) -> Result<(), HidError> {
    send_and_confirm(device, &show_clock_request(), wait, clock_confirmed)
}
