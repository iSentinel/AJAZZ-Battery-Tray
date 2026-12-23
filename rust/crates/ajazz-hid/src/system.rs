//! Real HID access through the `hidapi` library.

use crate::aula_l99::ReportDevice;
use crate::{FeatureDevice, HidBackend, HidError, InterfaceInfo};
use hidapi::{HidApi, HidDevice};
use std::cell::RefCell;
use std::ffi::CString;
use std::time::Duration;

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
    paths: RefCell<Vec<CString>>,
}

impl SystemHid {
    /// Connect to the operating system HID service.
    pub fn new() -> Result<Self, HidError> {
        let api = HidApi::new().map_err(system_error)?;
        Ok(Self {
            api: RefCell::new(api),
            paths: RefCell::new(Vec::new()),
        })
    }
}

impl SystemHid {
    /// Open the interface at `position` of the latest listing.
    fn open_device(&self, position: usize) -> Result<SystemDevice, HidError> {
        let paths = self.paths.borrow();
        let path = paths
            .get(position)
            .ok_or_else(|| HidError::System("interface is no longer listed".into()))?;
        let device = self.api.borrow().open_path(path).map_err(system_error)?;
        Ok(SystemDevice(device))
    }
}

impl HidBackend for SystemHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        let mut api = self.api.borrow_mut();
        api.refresh_devices().map_err(system_error)?;
        let mut paths = Vec::new();
        let mut found = Vec::new();
        for (position, device) in api.device_list().enumerate() {
            paths.push(device.path().to_owned());
            found.push(InterfaceInfo {
                position,
                vendor_id: device.vendor_id(),
                product_id: device.product_id(),
                usage_page: device.usage_page(),
                usage: device.usage(),
                interface_number: device.interface_number(),
                product: device.product_string().map(str::to_owned),
            });
        }
        *self.paths.borrow_mut() = paths;
        Ok(found)
    }

    fn open(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        Ok(Box::new(self.open_device(position)?))
    }

    fn open_reports(&self, position: usize) -> Result<Box<dyn ReportDevice>, HidError> {
        Ok(Box::new(self.open_device(position)?))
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

impl ReportDevice for SystemDevice {
    fn write_output(&mut self, report: &[u8]) -> Result<(), HidError> {
        self.0.write(report).map(|_| ()).map_err(system_error)
    }

    fn read_input(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, HidError> {
        // One byte more than the largest report, so a longer report is
        // seen as such and rejected by the decoder instead of being cut.
        let mut buffer = [0u8; 65];
        let milliseconds = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        let count = self
            .0
            .read_timeout(&mut buffer, milliseconds)
            .map_err(system_error)?;
        Ok((count > 0).then(|| buffer[..count].to_vec()))
    }
}
