//! When the service asks a mouse for its model, with a fake dock.

use ajazz_hid::{DeviceId, FeatureDevice, HidBackend, HidError, InterfaceInfo};
use ajazz_protocol::mouse_model::fetch_request;
use ajazz_service::Service;
use std::cell::Cell;

/// Reply starts: an awake mouse at 60 %, a sleeping one, and the model
/// answers of two mice.
const AWAKE: [u8; 8] = [0, 1, 0, 60, 1, 0, 1, 2];
const ASLEEP: [u8; 8] = [0, 0, 0, 60, 1, 1, 1, 2];
const AJ159: [u8; 9] = [0, 0x8F, 0xDB, 0x06, 0, 0, 0x05, 0, 0x70];
const AJ179: [u8; 9] = [0, 0x8F, 0x3C, 0x07, 0, 0, 0x05, 0, 0x70];

/// One open fake dock; `fetched` is set once the answer was asked for.
struct Opened {
    status: [u8; 8],
    answer: [u8; 9],
    fetched: bool,
}

impl FeatureDevice for Opened {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        self.fetched = report == fetch_request();
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        let mut reply = match self.fetched {
            true => self.answer.to_vec(),
            false => self.status.to_vec(),
        };
        reply[0] = report_id;
        reply.resize(length, 0);
        Ok(reply)
    }
}

/// Fake system with one device that can be unplugged.
struct Fake {
    product_id: u16,
    plugged: Cell<bool>,
    status: Cell<[u8; 8]>,
    answer: Cell<[u8; 9]>,
    asked: Cell<usize>,
}

impl HidBackend for Fake {
    fn interfaces(&self) -> Result<Vec<InterfaceInfo>, HidError> {
        let device = InterfaceInfo {
            position: 0,
            identity: DeviceId::of(b"dock"),
            vendor_id: 0x3151,
            product_id: self.product_id,
            usage_page: 0xFFFF,
            usage: 0x02,
            interface_number: 2,
            product: None,
        };
        Ok(self.plugged.get().then_some(device).into_iter().collect())
    }

    fn open(&self, _: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        Ok(Box::new(Opened {
            status: self.status.get(),
            answer: self.answer.get(),
            fetched: false,
        }))
    }

    fn open_model(&self, position: usize) -> Result<Box<dyn FeatureDevice>, HidError> {
        self.asked.set(self.asked.get() + 1);
        self.open(position)
    }
}

/// A fake with one awake device of the given product.
fn plugged_in(product_id: u16) -> Fake {
    Fake {
        product_id,
        plugged: Cell::new(true),
        status: Cell::new(AWAKE),
        answer: Cell::new(AJ159),
        asked: Cell::new(0),
    }
}

/// Poll once and return the known models as `device: model` lines.
fn poll(service: &mut Service, fake: &Fake) -> Vec<String> {
    service.poll(fake, &|_| {}).unwrap();
    let models = service.models().into_iter();
    models
        .map(|(name, model)| format!("{name}: {model}"))
        .collect()
}

/// A service that asks for models.
fn asking() -> Service {
    let mut service = Service::new();
    service.set_ask_models(true);
    service
}

const KNOWN: &str = "2.4 GHz dock 3151:5007 #1: AJAZZ AJ159 APEX";

#[test]
fn the_model_is_asked_once_and_the_device_name_stays() {
    let (fake, mut service) = (plugged_in(0x5007), asking());
    assert_eq!(poll(&mut service, &fake), [KNOWN]);
    assert_eq!(poll(&mut service, &fake), [KNOWN]);
    assert_eq!(fake.asked.get(), 1);
    assert_eq!(service.states()[0].0, "2.4 GHz dock 3151:5007 #1");
    let model = service.model_of(DeviceId::of(b"dock"));
    assert_eq!(model, Some("AJAZZ AJ159 APEX"));
    assert_eq!(service.model_of(DeviceId::of(b"other")), None);
}

#[test]
fn nobody_is_asked_unless_it_is_turned_on() {
    let fake = plugged_in(0x5007);
    assert!(poll(&mut Service::new(), &fake).is_empty());
    assert_eq!(fake.asked.get(), 0);
}

#[test]
fn a_sleeping_mouse_is_asked_only_after_it_wakes_up() {
    let (fake, mut service) = (plugged_in(0x5007), asking());
    fake.status.set(ASLEEP);
    assert!(poll(&mut service, &fake).is_empty());
    assert_eq!(fake.asked.get(), 0);
    fake.status.set(AWAKE);
    assert_eq!(poll(&mut service, &fake), [KNOWN]);
}

#[test]
fn a_mouse_on_a_cable_is_not_asked() {
    let fake = plugged_in(0x4026);
    assert!(poll(&mut asking(), &fake).is_empty());
    assert_eq!(fake.asked.get(), 0);
}

#[test]
fn an_unplugged_dock_is_asked_again_when_it_comes_back() {
    let (fake, mut service) = (plugged_in(0x5007), asking());
    poll(&mut service, &fake);
    fake.plugged.set(false);
    assert!(poll(&mut service, &fake).is_empty());
    fake.plugged.set(true);
    assert_eq!(poll(&mut service, &fake), [KNOWN]);
    assert_eq!(fake.asked.get(), 2);
}

#[test]
fn another_mouse_on_the_same_dock_is_noticed_after_the_link_was_lost() {
    let (fake, mut service) = (plugged_in(0x5007), asking());
    poll(&mut service, &fake);
    // The first mouse is off: its name stays next to its last value.
    fake.status.set(ASLEEP);
    assert_eq!(poll(&mut service, &fake), [KNOWN]);
    assert_eq!(fake.asked.get(), 1);
    fake.status.set(AWAKE);
    fake.answer.set(AJ179);
    let other = "2.4 GHz dock 3151:5007 #1: AJAZZ AJ179 APEX";
    assert_eq!(poll(&mut service, &fake), [other]);
}

#[test]
fn an_old_name_is_dropped_when_the_mouse_gives_no_whole_answer() {
    let (fake, mut service) = (plugged_in(0x5007), asking());
    poll(&mut service, &fake);
    fake.status.set(ASLEEP);
    poll(&mut service, &fake);
    fake.status.set(AWAKE);
    fake.answer.set([0, 0x8F, 0xDB, 0x06, 0, 0, 0, 0, 0]);
    assert!(poll(&mut service, &fake).is_empty());
    // Not asked again at once.
    assert!(poll(&mut service, &fake).is_empty());
    assert_eq!(fake.asked.get(), 2);
}

#[test]
fn a_reading_left_out_by_an_own_interval_is_no_lost_link() {
    use std::time::Duration;
    let (fake, mut service) = (plugged_in(0x5007), asking());
    let dock = "2.4 GHz dock 3151:5007 #1".to_owned();
    service.set_device_intervals([(dock, Duration::from_secs(60))].into());
    for seconds in [0, 30, 60] {
        let now = Duration::from_secs(seconds);
        service.poll_at(&fake, &|_| {}, now).unwrap();
    }
    assert_eq!(fake.asked.get(), 1);
}
