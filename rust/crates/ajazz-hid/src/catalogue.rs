//! Devices that are known by name only: shown in listings, never opened.
//!
//! The IDs come from other projects and from the vendor driver's device
//! table (see `docs/OTHER_PROJECTS_FINDINGS.md`). None of them was tested
//! on our hardware, so this crate sends nothing to them: they are not
//! battery interfaces for [`crate::check_endpoint`], and this file has
//! no code that opens a device. To support one of them, test it with its
//! owner first and then add it to the supported IDs in `lib.rs`.

use crate::VENDOR_ID;

/// USB vendor ID of the AJ159 NearLink mouse and its receiver.
pub const NEARLINK_VENDOR_ID: u16 = 0x7768;

/// Note for receivers found only in the vendor driver's device table.
const VENDOR_LIST_RECEIVER: &str = "receiver from the vendor driver's list; not tested";
/// Note for the two IDs another project treats as supported.
const OTHER_PROJECT_RECEIVER: &str = "receiver in another project's list; not tested";

/// AJAZZ product IDs (vendor 3151) that are listed but not supported.
const AJAZZ_UNTESTED: [(u16, &str); 17] = [
    (0x4006, "cabled mouse in another project's list; not tested"),
    (0x4011, VENDOR_LIST_RECEIVER),
    (0x4014, VENDOR_LIST_RECEIVER),
    (0x4017, VENDOR_LIST_RECEIVER),
    (0x4021, VENDOR_LIST_RECEIVER),
    (0x4027, VENDOR_LIST_RECEIVER),
    (0x402D, VENDOR_LIST_RECEIVER),
    (0x4038, VENDOR_LIST_RECEIVER),
    (0x5006, VENDOR_LIST_RECEIVER),
    (0x5008, VENDOR_LIST_RECEIVER),
    (0x5020, VENDOR_LIST_RECEIVER),
    (0x5026, VENDOR_LIST_RECEIVER),
    (0x502B, VENDOR_LIST_RECEIVER),
    (0x5031, VENDOR_LIST_RECEIVER),
    (0x5037, VENDOR_LIST_RECEIVER),
    (0x5038, VENDOR_LIST_RECEIVER),
    (0x5C2F, OTHER_PROJECT_RECEIVER),
];

/// NearLink product IDs (vendor 7768). They use other messages than the
/// APEX dock, so they are a separate kind of device.
const NEARLINK_UNSUPPORTED: [(u16, &str); 2] = [
    (0x6425, "AJ159 NearLink receiver; not supported yet"),
    (0x6D25, "AJ159 NearLink mouse on a cable; not supported yet"),
];

/// True for the vendors whose devices a default listing shows.
pub fn is_listed_vendor(vendor_id: u16) -> bool {
    vendor_id == VENDOR_ID || vendor_id == NEARLINK_VENDOR_ID
}

/// A short note for a device that is known but not supported, or `None`
/// for supported and for unknown devices.
pub fn untested_note(vendor_id: u16, product_id: u16) -> Option<&'static str> {
    let table: &[(u16, &str)] = match vendor_id {
        VENDOR_ID => &AJAZZ_UNTESTED,
        NEARLINK_VENDOR_ID => &NEARLINK_UNSUPPORTED,
        _ => return None,
    };
    table
        .iter()
        .find(|(product, _)| *product == product_id)
        .map(|(_, note)| *note)
}
