//! Real HID access through the `hidapi` library.

use crate::{check_endpoint, ApprovedOnly, FeatureDevice, HidBackend, HidError, InterfaceInfo};
use hidapi::{HidApi, HidDevice};
use std::cell::RefCell;
use std::ffi::CString;

/// Turn a `hidapi` error into this crate's error type.
fn system_error(error: hidapi::HidError) -> HidError {
    HidError::System(error.to_string())
}

/// HID interfaces of this computer.
///
/// Device paths stay inside this type: they can contain serial numbers,
/// so they are used only to open a device and are never shown.
pub struct SystemHid {
    api: RefCell<HidApi>,
    /// Path and description of every interface of the latest listing.
    listed: RefCell<Vec<(CString, InterfaceInfo)>>,
}

impl SystemHid {
    /// Connect to the operating system HID service.
    pub fn new() -> Result<Self, HidError> {
        let api = HidApi::new().map_err(system_error)?;
        Ok(Self {
            api: RefCell::new(api),
            listed: RefCell::new(Vec::new()),
        })
    }
}

impl HidBackend for SystemHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        let mut api = self.api.borrow_mut();
        api.refresh_devices().map_err(system_error)?;
        let mut listed = Vec::new();
        for (position, device) in api.device_list().enumerate() {
            let info = InterfaceInfo {
                position,
                vendor_id: device.vendor_id(),
                product_id: device.product_id(),
                usage_page: device.usage_page(),
                usage: device.usage(),
                interface_number: device.interface_number(),
                product: device.product_string().map(str::to_owned),
            };
            listed.push((device.path().to_owned(), info));
        }
        let found = listed.iter().map(|(_, info)| info.clone()).collect();
        *self.listed.borrow_mut() = listed;
        Ok(found)
    }

    /// Open a battery interface of the latest listing. Any other
    /// interface is refused, and the returned device passes on only the
    /// approved battery request.
    fn open(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        let listed = self.listed.borrow();
        let (path, info) = listed
            .get(position)
            .ok_or_else(|| HidError::System("interface is no longer listed".into()))?;
        check_endpoint(info)?;
        let device = self.api.borrow().open_path(path).map_err(system_error)?;
        Ok(Box::new(ApprovedOnly::new(SystemDevice(device))))
    }
}

/// One open HID interface.
struct SystemDevice(HidDevice);

impl FeatureDevice for SystemDevice {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        self.0.send_feature_report(report).map_err(system_error)
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let mut buffer = vec![0u8; length];
        buffer[0] = report_id;
        let count = self
            .0
            .get_feature_report(&mut buffer)
            .map_err(system_error)?;
        buffer.truncate(count);
        Ok(buffer)
    }
}
