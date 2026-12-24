//! Asking the mouse behind an AJAZZ 8K dock for its model.
//!
//! Only the dock (`3151:5007`) is asked. The device handed out for this
//! lets through nothing but the three messages of the question
//! ([`ajazz_protocol::mouse_model::is_approved_model_request`]).
//!
//! A sleeping mouse cannot answer, so ask right after a fresh battery
//! value. The waiting times and numbers of tries are those of the
//! Windows app.

use crate::{FeatureDevice, HidError, REPLY_DELAY, REPLY_REPORT_IDS};
use ajazz_protocol::apex_request::{battery_request, frame_reply, MIN_REQUEST_LEN};
use ajazz_protocol::mouse_model::{
    fetch_request, identity_request, is_answer_ready, is_approved_model_request, parse_model,
};
use std::time::Duration;

/// How often to look whether the mouse has answered (about a second).
const READY_ATTEMPTS: usize = 30;
/// How often to read the answer once it is there.
const READ_ATTEMPTS: usize = 5;
/// Pause before each reading of the answer.
const READ_DELAY: Duration = Duration::from_millis(80);

/// A device wrapper that lets only the messages of the model question
/// through. It sits directly in front of the operating system calls.
pub struct ModelOnly<D>(D);

impl<D> ModelOnly<D> {
    /// Wrap a device.
    pub fn new(device: D) -> Self {
        Self(device)
    }
}

impl<D: FeatureDevice> FeatureDevice for ModelOnly<D> {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        if !is_approved_model_request(report) {
            return Err(HidError::NotApproved);
        }
        self.0.send_feature(report)
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        self.0.get_feature(report_id, length)
    }
}

/// Read as report `05`, then as `00`, and return the first reply that
/// `decode` understands. A failed read counts as "not understood".
fn read_either<T>(
    device: &mut dyn FeatureDevice,
    decode: impl Fn(&[u8]) -> Option<T>,
) -> Option<T> {
    REPLY_REPORT_IDS.iter().find_map(|id| {
        let raw = device.get_feature(*id, MIN_REQUEST_LEN).ok()?;
        decode(&frame_reply(*id, &raw))
    })
}

/// Ask for the dock status until it says that the mouse has answered.
/// False when that does not happen in time.
fn wait_until_ready(
    device: &mut dyn FeatureDevice,
    wait: &dyn Fn(Duration),
) -> Result<bool, HidError> {
    let status = battery_request(MIN_REQUEST_LEN).ok_or(HidError::NotApproved)?;
    for _ in 0..READY_ATTEMPTS {
        device.send_feature(&status)?;
        wait(REPLY_DELAY);
        if read_either(device, |reply| is_answer_ready(reply).then_some(())).is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Ask the mouse behind an open dock for its model name.
///
/// The question is sent once. `Ok(None)` means that the mouse gave no
/// usable answer in time.
pub fn query_model(
    device: &mut dyn FeatureDevice,
    wait: &dyn Fn(Duration),
) -> Result<Option<String>, HidError> {
    device.send_feature(&identity_request())?;
    if !wait_until_ready(device, wait)? {
        return Ok(None);
    }
    device.send_feature(&fetch_request())?;
    for _ in 0..READ_ATTEMPTS {
        wait(READ_DELAY);
        if let Some(model) = read_either(device, parse_model) {
            return Ok(Some(model));
        }
    }
    Ok(None)
}
