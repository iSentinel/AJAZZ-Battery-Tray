//! Battery read for the AULA L99 2.4 GHz dongle.
//!
//! The dongle (`05AC:024F`) answers on USB interface 3, usage
//! `FF60:0061`, with 32-byte input and output reports. Evidence: the
//! owner's keyboard on Windows (see `docs/VALIDATION_MATRIX.md`).
//!
//! The vendor and product ID are shared with other AULA keyboards, so
//! callers must ask the user before using this module (opt-in), as the
//! Windows tray app does. Only the battery status query can be sent:
//! the real backend opens nothing but this interface ([`check_endpoint`])
//! and wraps the device in [`ApprovedReportsOnly`].

use crate::{HidError, InterfaceInfo};
use ajazz_protocol::aula_l99::{
    battery_request, decode_battery_reply, is_approved_request, Rejection,
};
use std::time::Duration;

/// USB vendor ID the dongle reports.
pub const VENDOR_ID: u16 = 0x05AC;
/// USB product ID of the 2.4 GHz dongle.
pub const DONGLE_PRODUCT_ID: u16 = 0x024F;
/// USB interface that answers the battery query.
pub const COMMAND_INTERFACE: i32 = 3;
/// Vendor usage page of that interface.
pub const COMMAND_USAGE_PAGE: u16 = 0xFF60;
/// Usage of that interface inside the page.
pub const COMMAND_USAGE: u16 = 0x61;

/// How long to wait for each reply report. The owner's keyboard answered
/// 0.6-0.9 s after the query through the dongle on Linux, so a shorter
/// wait would take a slow answer for a sleeping keyboard.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(2);
/// How many reports to look at before giving up. The keyboard can send
/// other reports on the same interface; they are skipped.
const MAX_REPLIES: usize = 3;

/// True for the dongle interface that answers the battery query.
pub fn is_battery_endpoint(info: &InterfaceInfo) -> bool {
    info.vendor_id == VENDOR_ID
        && info.product_id == DONGLE_PRODUCT_ID
        && info.interface_number == COMMAND_INTERFACE
        && info.usage_page == COMMAND_USAGE_PAGE
        && info.usage == COMMAND_USAGE
}

/// An open HID interface that exchanges input and output reports.
pub trait ReportDevice {
    /// Send one output report. Byte 0 is the report ID. Returns how
    /// many bytes the system accepted.
    fn write_output(&mut self, report: &[u8]) -> Result<usize, HidError>;
    /// Wait up to `timeout` for one input report. `None` means nothing
    /// arrived in time.
    fn read_input(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, HidError>;
}

/// Allow opening only the dongle's battery interface. The real backend
/// calls this before it opens anything for input and output reports.
pub fn check_endpoint(info: &InterfaceInfo) -> Result<(), HidError> {
    if is_battery_endpoint(info) {
        Ok(())
    } else {
        Err(HidError::UnsupportedEndpoint)
    }
}

/// A device wrapper that lets only the approved L99 battery query
/// through. It sits directly in front of the operating system calls, so
/// the rule holds for every caller, not only for [`query_battery`].
pub struct ApprovedReportsOnly<D>(D);

impl<D> ApprovedReportsOnly<D> {
    /// Wrap a device.
    pub fn new(device: D) -> Self {
        Self(device)
    }
}

impl<D: ReportDevice> ReportDevice for ApprovedReportsOnly<D> {
    fn write_output(&mut self, report: &[u8]) -> Result<usize, HidError> {
        if !is_approved_request(report) {
            return Err(HidError::NotApproved);
        }
        self.0.write_output(report)
    }

    fn read_input(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, HidError> {
        self.0.read_input(timeout)
    }
}

/// One input report read after the query, with its decoded meaning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// The report bytes as received.
    pub bytes: Vec<u8>,
    /// Battery percent, or why this report gave none.
    pub result: Result<u8, Rejection>,
}

/// Everything that happened during one battery query.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    /// Reports received, in order.
    pub replies: Vec<Reply>,
    /// The error that ended the query early, if any.
    pub error: Option<HidError>,
}

impl Query {
    /// The battery percent, if a valid reply arrived.
    pub fn percent(&self) -> Option<u8> {
        self.replies.iter().find_map(|reply| reply.result.ok())
    }
}

/// Ask an open dongle interface for the keyboard battery level.
///
/// Sends the one approved query, then reads up to three reports (up to
/// [`REPLY_TIMEOUT`] each) and stops at the first valid battery reply. A sleeping keyboard
/// does not answer; the result then has no replies and no error. If the
/// system accepted only a part of the query, nothing is read at all.
pub fn query_battery(device: &mut dyn ReportDevice) -> Query {
    let mut query = Query::default();
    // `battery_request` is the only request this module can build, so
    // nothing else can be written from here.
    let request = battery_request();
    let sent = match device.write_output(&request) {
        // A partly sent query is not the approved query, so whatever
        // comes back is not read as its answer.
        Ok(count) if count < request.len() => Err(HidError::ShortWrite {
            sent: count,
            expected: request.len(),
        }),
        Ok(_) => Ok(()),
        Err(error) => Err(error),
    };
    if let Err(error) = sent {
        query.error = Some(error);
        return query;
    }
    for _ in 0..MAX_REPLIES {
        match device.read_input(REPLY_TIMEOUT) {
            Ok(Some(bytes)) => {
                let result = decode_battery_reply(&bytes);
                query.replies.push(Reply { bytes, result });
                if result.is_ok() {
                    break;
                }
            }
            Ok(None) => break,
            Err(error) => {
                query.error = Some(error);
                break;
            }
        }
    }
    query
}
