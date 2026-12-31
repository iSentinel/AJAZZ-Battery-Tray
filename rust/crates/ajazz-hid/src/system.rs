//! Real HID access through the `hidapi` library.

use crate::aula_l99::{self, ApprovedReportsOnly, ReportDevice};
use crate::dock_clock::{self, ClockOnly};
use crate::dock_screen::{self, ScreenOnly};
use crate::mouse_model::ModelOnly;
use crate::{
    check_endpoint, ApprovedOnly, DeviceId, FeatureDevice, HidBackend, HidError, InterfaceDetails,
    InterfaceInfo,
};
use hidapi::{BusType, HidApi, HidDevice};
use sha2::{Digest, Sha256};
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
    /// Path and description of every interface of the latest listing.
    listed: RefCell<Vec<(CString, InterfaceInfo)>>,
    /// Extra facts of the same interfaces, in the same order.
    details: RefCell<Vec<InterfaceDetails>>,
}

/// The key under which the regular Windows app keeps its choices for the
/// receiver at `path`: the SHA-256 checksum of the path in capitals.
fn regular_app_key(path: &[u8]) -> String {
    let checksum = Sha256::digest(path.to_ascii_uppercase());
    checksum.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// Plain name of a connection type.
fn bus_name(bus: BusType) -> &'static str {
    match bus {
        BusType::Usb => "USB",
        BusType::Bluetooth => "Bluetooth",
        BusType::I2c => "I2C",
        BusType::Spi => "SPI",
        BusType::Unknown => "unknown",
    }
}

impl SystemHid {
    /// Connect to the operating system HID service.
    pub fn new() -> Result<Self, HidError> {
        let api = HidApi::new().map_err(system_error)?;
        Ok(Self {
            api: RefCell::new(api),
            listed: RefCell::new(Vec::new()),
            details: RefCell::new(Vec::new()),
        })
    }
}

/// A rule that says whether an interface may be opened.
type EndpointCheck = fn(&InterfaceInfo) -> Result<(), HidError>;

impl SystemHid {
    /// The battery interfaces of the latest listing with the keys the
    /// regular Windows app uses for them. A key is only good for finding
    /// that app's files on this computer; do not show or send it.
    pub fn regular_app_keys(&self) -> Vec<(DeviceId, String)> {
        let listed = self.listed.borrow();
        let batteries = listed.iter().filter(|(_, info)| info.is_battery_endpoint());
        batteries
            .map(|(path, info)| (info.identity, regular_app_key(path.to_bytes())))
            .collect()
    }

    /// Open the interface at `position` of the latest listing, but only
    /// if `check` allows that kind of interface.
    fn open_device(&self, position: usize, check: EndpointCheck) -> Result<SystemDevice, HidError> {
        let listed = self.listed.borrow();
        let (path, info) = listed
            .get(position)
            .ok_or_else(|| HidError::System("interface is no longer listed".into()))?;
        check(info)?;
        let device = self.api.borrow().open_path(path).map_err(system_error)?;
        Ok(SystemDevice(device))
    }
}

impl HidBackend for SystemHid {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        let mut api = self.api.borrow_mut();
        api.refresh_devices().map_err(system_error)?;
        let mut listed = Vec::new();
        let mut details = Vec::new();
        for (position, device) in api.device_list().enumerate() {
            details.push(InterfaceDetails {
                release: device.release_number(),
                manufacturer: device.manufacturer_string().map(str::to_owned),
                bus: bus_name(device.bus_type()),
            });
            let info = InterfaceInfo {
                position,
                identity: DeviceId::of(device.path().to_bytes()),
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
        *self.details.borrow_mut() = details;
        Ok(found)
    }

    fn details(&self, position: usize) -> Option<InterfaceDetails> {
        self.details.borrow().get(position).cloned()
    }

    /// Open a battery interface of the latest listing. Any other
    /// interface is refused, and the returned device passes on only the
    /// approved battery request.
    fn open(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        let device = self.open_device(position, check_endpoint)?;
        Ok(Box::new(ApprovedOnly::new(device)))
    }

    /// Open a dock of the latest listing for its screen clock. Any other
    /// interface is refused, and the returned device passes on only a
    /// well-formed clock message.
    fn open_clock(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        let device = self.open_device(position, dock_clock::check_endpoint)?;
        Ok(Box::new(ClockOnly::new(device)))
    }

    /// Open a dock of the latest listing for its screen. Any other
    /// interface is refused, and the returned device passes on only the
    /// screen messages.
    fn open_screen(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        let device = self.open_device(position, dock_screen::check_endpoint)?;
        Ok(Box::new(ScreenOnly::new(device)))
    }

    /// Open a dock of the latest listing to ask for the mouse model. Any
    /// other interface is refused (the rule is the same as for the
    /// clock), and the returned device passes on only this question.
    fn open_model(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        let device = self.open_device(position, dock_clock::check_endpoint)?;
        Ok(Box::new(ModelOnly::new(device)))
    }

    /// Open the AULA L99 dongle battery interface of the latest listing.
    /// Any other interface is refused, and the returned device passes on
    /// only the approved L99 battery query.
    fn open_reports(&self, position: usize) -> Result<Box<dyn ReportDevice>, HidError> {
        let device = self.open_device(position, aula_l99::check_endpoint)?;
        Ok(Box::new(ApprovedReportsOnly::new(device)))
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
    fn write_output(&mut self, report: &[u8]) -> Result<usize, HidError> {
        self.0.write(report).map_err(system_error)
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

#[cfg(test)]
mod tests {
    use super::regular_app_key;

    #[test]
    fn the_key_is_the_one_of_the_regular_app() {
        let path =
            r"\\?\hid#vid_3151&pid_5007&mi_02#7&abc&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        // Made with another program from the path in capitals.
        let key = "7EF9FDF204682456819BDFB06B62D8139DC0E4CBF7D624B7C515867023D3FB84";
        assert_eq!(regular_app_key(path.as_bytes()), key);
        assert_eq!(regular_app_key(path.to_uppercase().as_bytes()), key);
    }
}
