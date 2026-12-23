//! Setting the clock on the screen of the AJAZZ 8K dock.
//!
//! Only the dock (`3151:5007`) has a screen; a mouse on a cable has no
//! clock, so it is never opened for this. The device handed out for the
//! clock lets through nothing but a well-formed clock message
//! ([`ajazz_protocol::dock_clock::is_approved_clock`]).
//!
//! The dock sends no confirmation: "sent" means the operating system
//! accepted the message. Look at the dock screen to be sure.

use crate::{FeatureDevice, HidError, InterfaceInfo, DOCK_PRODUCT_ID};
use ajazz_protocol::apex_request::MIN_REQUEST_LEN;
use ajazz_protocol::dock_clock::{clock_request, is_approved_clock, ClockTime};

/// True for the command interface of a dock with a screen clock.
pub fn is_clock_endpoint(info: &InterfaceInfo) -> bool {
    info.is_battery_endpoint() && info.product_id == DOCK_PRODUCT_ID
}

/// Say whether an interface may be opened for the clock message.
pub fn check_endpoint(info: &InterfaceInfo) -> Result<(), HidError> {
    if is_clock_endpoint(info) {
        Ok(())
    } else {
        Err(HidError::UnsupportedEndpoint)
    }
}

/// A device wrapper that lets only the clock message through and reads
/// nothing. It sits directly in front of the operating system calls.
pub struct ClockOnly<D>(D);

impl<D> ClockOnly<D> {
    /// Wrap a device.
    pub fn new(device: D) -> Self {
        Self(device)
    }
}

impl<D: FeatureDevice> FeatureDevice for ClockOnly<D> {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        if !is_approved_clock(report) {
            return Err(HidError::NotApproved);
        }
        self.0.send_feature(report)
    }

    fn get_feature(&mut self, _report_id: u8, _length: usize) -> Result<Vec<u8>, HidError> {
        Err(HidError::NotApproved)
    }
}

/// Send the clock message with the given local time to an open dock.
///
/// A time that does not exist (or a year outside 2020..=2099) is refused
/// before anything is sent.
pub fn sync_clock(device: &mut dyn FeatureDevice, time: ClockTime) -> Result<(), HidError> {
    let request = clock_request(time, MIN_REQUEST_LEN).ok_or(HidError::NotApproved)?;
    device.send_feature(&request)
}
