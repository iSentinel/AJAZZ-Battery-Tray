//! The question about the mouse model, tried with a fake dock.

use ajazz_hid::mouse_model::{query_model, ModelOnly};
use ajazz_hid::{FeatureDevice, HidError};
use ajazz_protocol::apex_request::battery_request;
use ajazz_protocol::dock_screen::show_clock_request;
use ajazz_protocol::mouse_model::{fetch_request, identity_request};

/// Fake dock. It says "ready" after `ready_after` status requests and
/// then hands out `answer` when it is fetched.
struct Dock {
    ready_after: usize,
    answer: [u8; 8],
    sent: Vec<Vec<u8>>,
}

impl Dock {
    fn new(ready_after: usize, answer: [u8; 8]) -> Self {
        let sent = Vec::new();
        Self {
            ready_after,
            answer,
            sent,
        }
    }

    /// How often `report` was sent.
    fn count(&self, report: &[u8]) -> usize {
        self.sent.iter().filter(|sent| *sent == report).count()
    }
}

impl FeatureDevice for &mut Dock {
    fn send_feature(&mut self, report: &[u8]) -> Result<(), HidError> {
        self.sent.push(report.to_vec());
        Ok(())
    }

    fn get_feature(&mut self, report_id: u8, length: usize) -> Result<Vec<u8>, HidError> {
        // This dock answers only as report 00, as on Linux.
        if report_id != 0 {
            return Err(HidError::System("no such report".into()));
        }
        let ready = self.count(&status()) >= self.ready_after;
        let data = if self.sent.last() == Some(&fetch_request()) {
            self.answer
        } else {
            [u8::from(ready), 0, 72, 1, 0, 1, 2, 0]
        };
        let mut reply = vec![0u8; length];
        reply[1..9].copy_from_slice(&data);
        Ok(reply)
    }
}

/// The battery status request, used to look for the answer.
fn status() -> Vec<u8> {
    battery_request(65).unwrap()
}

/// The answer of a real AJ179 through its dock (2026-12-18).
const AJ179: [u8; 8] = [0x8F, 0x3C, 0x07, 0, 0, 0x05, 0, 0x70];

#[test]
fn the_model_is_asked_for_in_three_steps() {
    let mut dock = Dock::new(2, AJ179);
    let model = query_model(&mut ModelOnly::new(&mut dock), &|_| {});
    assert_eq!(model.unwrap().as_deref(), Some("AJAZZ AJ179 APEX"));
    let expected = [identity_request(), status(), status(), fetch_request()];
    assert_eq!(dock.sent, expected);
}

#[test]
fn a_silent_mouse_is_asked_once_and_nothing_is_fetched() {
    let mut dock = Dock::new(usize::MAX, AJ179);
    let model = query_model(&mut ModelOnly::new(&mut dock), &|_| {});
    assert_eq!(model, Ok(None));
    assert_eq!(dock.count(&identity_request()), 1);
    assert_eq!(dock.count(&status()), 30);
    assert_eq!(dock.count(&fetch_request()), 0);
}

#[test]
fn an_answer_without_a_number_gives_no_model() {
    let mut dock = Dock::new(1, [0x8F, 0, 0, 0, 0, 0, 0, 0x70]);
    let model = query_model(&mut ModelOnly::new(&mut dock), &|_| {});
    assert_eq!(model, Ok(None));
    assert_eq!(dock.count(&fetch_request()), 1);
}

#[test]
fn the_model_device_refuses_every_other_message() {
    let mut dock = Dock::new(1, AJ179);
    let mut device = ModelOnly::new(&mut dock);
    let mut other_question = identity_request();
    other_question[1] = 0x80;
    for report in [&other_question[..], &show_clock_request()[..], &[]] {
        assert_eq!(device.send_feature(report), Err(HidError::NotApproved));
    }
    assert!(dock.sent.is_empty());
}
