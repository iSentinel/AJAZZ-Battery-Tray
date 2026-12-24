//! HID access for the AJAZZ APEX dock (and, in [`aula_l99`], the AULA
//! L99 keyboard dongle).
//!
//! This crate is the only place that touches hardware. It can do these
//! things:
//!
//! 1. list HID interfaces (vendor and product ID, usage, product name);
//! 2. send the single approved "battery status" request to the dock's
//!    command interface and read the reply;
//! 3. when the user asks for it, set the clock on the dock screen
//!    ([`dock_clock`]), through a separate device that passes on only a
//!    well-formed clock message;
//! 4. when the user turns it on, show the mouse charge on the dock
//!    screen ([`dock_screen`]), again through a separate device that
//!    passes on only the screen messages;
//! 5. ask the mouse behind a dock for its model name ([`mouse_model`]),
//!    through one more separate device for this question alone.
//!
//! Every outgoing report is checked with
//! [`ajazz_protocol::apex_request::is_approved_request`] twice: in
//! [`query_battery`], and again at the last step before the operating
//! system by [`ApprovedOnly`], which wraps every device the real backend
//! hands out. The real backend also refuses to open anything that is not
//! a battery interface ([`check_endpoint`]). So a device opened for the
//! battery can get no other command through this crate, even by calling
//! the device directly. Serial numbers
//! and device paths are never returned to callers.
//!
//! The battery logic ([`query_battery`]) works on the small
//! [`FeatureDevice`] trait, so it is tested with a fake device and needs
//! no hardware. [`system::SystemHid`] is the real implementation.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod aula_l99;
pub mod catalogue;
pub mod dock_clock;
pub mod dock_screen;
pub mod mouse_model;
pub mod system;

use ajazz_protocol::apex_request::{battery_request, frame_reply, is_approved_request};
use ajazz_protocol::{decode_feature_report, BatteryReading, Rejection};
use aula_l99::ReportDevice;
use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::BuildHasher;
use std::sync::OnceLock;
use std::time::Duration;

/// USB vendor ID of AJAZZ APEX docks and mice.
pub const VENDOR_ID: u16 = 0x3151;
/// Product ID of the 2.4 GHz / 8K dock.
pub const DOCK_PRODUCT_ID: u16 = 0x5007;
/// Product ID of an AJ159 / AJ179 APEX mouse plugged in with a cable.
pub const CABLE_PRODUCT_ID: u16 = 0x4026;
/// Vendor usage page of the command interface.
pub const COMMAND_USAGE_PAGE: u16 = 0xFFFF;
/// Usage of the command interface inside that page.
pub const COMMAND_USAGE: u16 = 0x02;

/// Request sizes to try, as the existing apps do.
const REQUEST_LENGTHS: [usize; 2] = [65, 67];
/// Report IDs to read the reply with: `05` first, then the unnumbered `00`.
const REPLY_REPORT_IDS: [u8; 2] = [0x05, 0x00];
/// Pause between the request and reading the reply.
const REPLY_DELAY: Duration = Duration::from_millis(30);
/// Most rounds [`query_battery_repeated`] ever makes. One round is one
/// [`query_battery`] call: up to two requests, so 40 requests at most.
pub const MAX_REPEAT_ROUNDS: usize = 20;
/// Pause between two rounds. The vendor driver asks about once a second.
const REPEAT_PAUSE: Duration = Duration::from_secs(1);

/// Tells one plugged-in interface from another, even when both belong
/// to the same product. It stays the same from one listing to the next
/// while the device stays plugged in, however the listing is ordered.
///
/// It is made from details that must stay private (such as the system
/// path of the device), so it only supports comparing: the details
/// cannot be read back, it prints as `DeviceId(..)`, and its value is
/// different in every run of the program.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeviceId(u64);

impl DeviceId {
    /// Make an identity from private details of one interface. The same
    /// details give the same identity for as long as the program runs.
    pub fn of(private_details: &[u8]) -> Self {
        static KEYS: OnceLock<RandomState> = OnceLock::new();
        Self(KEYS.get_or_init(RandomState::new).hash_one(private_details))
    }
}

impl fmt::Debug for DeviceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("DeviceId(..)")
    }
}

/// One HID interface as the operating system describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceInfo {
    /// Position in the listing; pass it to [`HidBackend::open`].
    pub position: usize,
    /// Which plugged-in interface this is. Use it, not the position, to
    /// recognise the same device in a later listing.
    pub identity: DeviceId,
    /// USB vendor ID.
    pub vendor_id: u16,
    /// USB product ID.
    pub product_id: u16,
    /// HID usage page of this interface (0 when the system does not say).
    pub usage_page: u16,
    /// HID usage of this interface (0 when the system does not say).
    pub usage: u16,
    /// USB interface number, or -1 when the system does not say.
    pub interface_number: i32,
    /// Product name reported by the device, if any.
    pub product: Option<String>,
}

impl InterfaceInfo {
    /// How a supported product is connected, or `None` for other products.
    pub fn connection(&self) -> Option<&'static str> {
        match (self.vendor_id, self.product_id) {
            (VENDOR_ID, DOCK_PRODUCT_ID) => Some("2.4 GHz dock"),
            (VENDOR_ID, CABLE_PRODUCT_ID) => Some("USB cable"),
            _ => None,
        }
    }

    /// True for the command interface that answers the battery request.
    pub fn is_battery_endpoint(&self) -> bool {
        self.connection().is_some()
            && self.usage_page == COMMAND_USAGE_PAGE
            && self.usage == COMMAND_USAGE
    }
}

/// Extra facts about one interface, for diagnostic reports only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceDetails {
    /// USB revision of the device (`bcdDevice`), for example `0x0300`.
    pub release: u16,
    /// Maker name reported by the device, if any.
    pub manufacturer: Option<String>,
    /// How the device is connected: `USB`, `Bluetooth`, `I2C`, `SPI` or
    /// `unknown`.
    pub bus: &'static str,
}

/// Why a HID operation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HidError {
    /// The report is not an approved message for this device; nothing
    /// was sent.
    NotApproved,
    /// The system accepted only a part of a report, so no reply is read.
    ShortWrite {
        /// Bytes the system accepted.
        sent: usize,
        /// Bytes that had to be sent.
        expected: usize,
    },
    /// The dock did not confirm a message, so the rest was not sent.
    NotConfirmed,
    /// The interface is not a supported battery interface; not opened.
    UnsupportedEndpoint,
    /// The operating system or the device reported an error.
    System(String),
}

impl fmt::Display for HidError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotApproved => f.write_str("request is not approved; nothing was sent"),
            Self::ShortWrite { sent, expected } => {
                write!(
                    f,
                    "only {sent} of {expected} bytes were sent; no reply read"
                )
            }
            Self::NotConfirmed => f.write_str("the dock did not confirm the message"),
            Self::UnsupportedEndpoint => {
                f.write_str("not a supported battery interface; it was not opened")
            }
            Self::System(message) => write!(f, "HID error: {message}"),
        }
    }
}

impl std::error::Error for HidError {}

/// An open HID interface that can exchange feature reports.
pub trait FeatureDevice {
    /// Send one feature report. Byte 0 is the report ID.
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError>;
    /// Read the feature report with the given ID into a buffer of
    /// `length` bytes and return the bytes the device gave back.
    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError>;
}

/// A source of HID interfaces: the real system or a test fake.
pub trait HidBackend {
    /// List every HID interface the system shows.
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError>;
    /// Open the interface at `position` of the latest listing.
    fn open(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError>;
    /// Extra facts about the interface at `position` of the latest
    /// listing, read from the listing itself (no device is opened).
    /// `None` when the backend does not know them.
    fn details(&self, position: usize) -> Option<InterfaceDetails> {
        let _ = position;
        None
    }
    /// Open the interface at `position` for input and output reports
    /// (used only for the AULA L99 dongle).
    fn open_reports(&self, position: usize) -> Result<Box<dyn ReportDevice>, HidError> {
        let _ = position;
        Err(HidError::System(
            "input and output reports are not available here".into(),
        ))
    }
    /// Open the dock at `position` for the clock message only (see
    /// [`dock_clock`]).
    fn open_clock(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        let _ = position;
        Err(HidError::System(
            "the dock clock is not available here".into(),
        ))
    }
    /// Open the dock at `position` for the screen messages only (see
    /// [`dock_screen`]).
    fn open_screen(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        let _ = position;
        Err(HidError::System(
            "the dock screen is not available here".into(),
        ))
    }
    /// Open the dock at `position` for the question about the mouse
    /// model only (see [`mouse_model`]).
    fn open_model(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        let _ = position;
        Err(HidError::System(
            "the mouse model is not available here".into(),
        ))
    }
}

/// Allow opening only a supported battery interface.
///
/// The real backend calls this before it opens anything, so keyboards,
/// other vendors' devices and the other interfaces of a dock can never
/// be opened through this crate.
pub fn check_endpoint(info: &InterfaceInfo) -> Result<(), HidError> {
    if info.is_battery_endpoint() {
        Ok(())
    } else {
        Err(HidError::UnsupportedEndpoint)
    }
}

/// A device wrapper that lets only the approved battery request through.
///
/// It sits directly in front of the operating system calls, so the rule
/// holds for every caller, not only for [`query_battery`].
pub struct ApprovedOnly<D>(D);

impl<D> ApprovedOnly<D> {
    /// Wrap a device.
    pub fn new(device: D) -> Self {
        Self(device)
    }
}

impl<D: FeatureDevice> FeatureDevice for ApprovedOnly<D> {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        if !is_approved_request(report) {
            return Err(HidError::NotApproved);
        }
        self.0.send_feature(report)
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        self.0.get_feature(report_id, length)
    }
}

/// What happened when one reply was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadOutcome {
    /// A reply arrived and was decoded (accepted or rejected).
    Decoded {
        /// Reply bytes in the common layout, report ID first.
        reply: Vec<u8>,
        /// Decoder result for those bytes.
        result: Result<BatteryReading, Rejection>,
    },
    /// The request or the read failed.
    Failed(HidError),
}

/// One request/read step of a battery query, kept for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    /// Total size of the request that was sent.
    pub request_length: usize,
    /// Report ID the reply was read with.
    pub report_id: u8,
    /// What came back.
    pub outcome: ReadOutcome,
}

impl Attempt {
    /// The trusted reading of this attempt, if it produced one.
    pub fn trusted(&self) -> Option<BatteryReading> {
        match &self.outcome {
            ReadOutcome::Decoded {
                result: Ok(reading),
                ..
            } if reading.is_trusted() => Some(*reading),
            _ => None,
        }
    }
}

/// Send a report only when it is the approved battery request.
fn send_approved(device: &mut dyn FeatureDevice, report: &[u8]) -> Result<(), HidError> {
    if !is_approved_request(report) {
        return Err(HidError::NotApproved);
    }
    device.send_feature(report)
}

/// Read one reply and decode it.
fn read_reply(device: &mut dyn FeatureDevice, report_id: u8, length: usize) -> ReadOutcome {
    match device.get_feature(report_id, length) {
        Ok(raw) => {
            let reply = frame_reply(report_id, &raw);
            let result = decode_feature_report(&reply);
            ReadOutcome::Decoded { reply, result }
        }
        Err(error) => ReadOutcome::Failed(error),
    }
}

/// Ask an open dock interface for the battery level.
///
/// Sends the approved request (65 bytes, then 67), waits 30 ms through
/// `wait`, and reads the reply as report `05` and then `00`. Stops at the
/// first trusted value. Every step is returned so callers can show why no
/// value was found. Nothing but the battery request is ever sent.
pub fn query_battery(device: &mut dyn FeatureDevice, wait: &dyn Fn(Duration)) -> Vec<Attempt> {
    let mut attempts = Vec::new();
    for request_length in REQUEST_LENGTHS {
        let Some(request) = battery_request(request_length) else {
            continue;
        };
        if let Err(error) = send_approved(device, &request) {
            let outcome = ReadOutcome::Failed(error);
            attempts.push(Attempt {
                request_length,
                report_id: 0,
                outcome,
            });
            continue;
        }
        wait(REPLY_DELAY);
        for report_id in REPLY_REPORT_IDS {
            let outcome = read_reply(device, report_id, request_length);
            attempts.push(Attempt {
                request_length,
                report_id,
                outcome,
            });
            if attempts.last().and_then(Attempt::trusted).is_some() {
                return attempts;
            }
        }
    }
    attempts
}

/// True when a round is worth repeating: every reply arrived and each
/// one carried a zero battery byte. Other projects and the vendor driver
/// treat that as "charge not reported yet". An error, a sleeping mouse
/// or any other reply ends the repeating.
fn charge_not_reported(attempts: &[Attempt]) -> bool {
    let zero = |attempt: &Attempt| {
        matches!(
            attempt.outcome,
            ReadOutcome::Decoded {
                result: Err(Rejection::F7ZeroBatteryField | Rejection::ZeroBatteryField),
                ..
            }
        )
    };
    !attempts.is_empty() && attempts.iter().all(zero)
}

/// Ask for the battery level again while the dock answers with a zero
/// charge, as the vendor driver does.
///
/// Makes at most `rounds` rounds of [`query_battery`] (never more than
/// [`MAX_REPEAT_ROUNDS`], at least one), one second apart. Stops at the
/// first round that gives a trusted value, an error or any reply other
/// than a zero charge. Returns the attempts of every round, in order.
/// Only the approved battery request is sent.
pub fn query_battery_repeated(
    device: &mut dyn FeatureDevice,
    wait: &dyn Fn(Duration),
    rounds: usize,
) -> Vec<Vec<Attempt>> {
    let mut done = Vec::new();
    for round in 0..rounds.clamp(1, MAX_REPEAT_ROUNDS) {
        if round > 0 {
            wait(REPEAT_PAUSE);
        }
        let attempts = query_battery(device, wait);
        let again = charge_not_reported(&attempts);
        done.push(attempts);
        if !again {
            break;
        }
    }
    done
}

/// The first trusted reading among the attempts, if any.
pub fn trusted_reading(attempts: &[Attempt]) -> Option<BatteryReading> {
    attempts.iter().find_map(Attempt::trusted)
}
