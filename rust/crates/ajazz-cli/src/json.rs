//! `ajazz battery --json`: the battery state of every device as one
//! line of JSON, for scripts and other programs.
//!
//! The devices are read the same way the tray reads them. The output
//! holds device names and battery values only: no serial numbers, no
//! device paths and no reply bytes.

use crate::device::{open_backend, read_flags};
use crate::{trusted_code, Failure, System};
use ajazz_core::monitor::BatteryState;
use ajazz_service::Service;
use std::io::Write;

/// Put `text` in JSON quotes. Quotes, backslashes and control
/// characters are written in their escaped form.
pub(crate) fn quote(text: &str) -> String {
    let mut quoted = String::from('"');
    for letter in text.chars() {
        match letter {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            control if u32::from(control) < 0x20 => {
                quoted.push_str(&format!("\\u{:04x}", u32::from(control)));
            }
            other => quoted.push(other),
        }
    }
    quoted.push('"');
    quoted
}

/// The JSON object for one device.
///
/// `state` is `fresh` (measured just now), `cached` (an older value),
/// `unknown` (no value yet) or `disconnected`. `percent` is a number
/// for `fresh` and `cached`, otherwise `null`.
fn device_json(name: &str, state: BatteryState) -> String {
    let (label, percent) = match state {
        BatteryState::Fresh { percent } => ("fresh", Some(percent)),
        BatteryState::Cached { percent } => ("cached", Some(percent)),
        BatteryState::Unknown => ("unknown", None),
        BatteryState::Disconnected => ("disconnected", None),
    };
    let percent = percent.map_or("null".to_owned(), |percent| percent.to_string());
    let name = quote(name);
    format!("{{\"name\":{name},\"state\":\"{label}\",\"percent\":{percent}}}")
}

/// The whole output: `{"devices":[...]}`.
pub(crate) fn devices_json(states: &[(String, BatteryState)]) -> String {
    let devices: Vec<String> = states
        .iter()
        .map(|(name, state)| device_json(name, *state))
        .collect();
    format!("{{\"devices\":[{}]}}", devices.join(","))
}

/// Run `ajazz battery --json [--aula-l99]`: read every supported device
/// once and print one line of JSON.
///
/// The exit code is 0 only when every device gave a fresh value. No
/// supported device at all is an error, with nothing printed to `out`.
pub(crate) fn run_battery_json(
    args: &[String],
    out: &mut impl Write,
    system: &System,
) -> Result<i32, Failure> {
    let [_, with_aula] = read_flags(args, ["--json", "--aula-l99"])?;
    let (backend, _) = open_backend(system)?;
    let mut service = Service::new();
    service.set_aula_l99(with_aula);
    let unavailable = |error| Failure::Device(format!("cannot use the HID system: {error}"));
    service
        .poll(backend.as_ref(), system.sleep)
        .map_err(unavailable)?;
    let states = service.states();
    if states.is_empty() {
        return Err(Failure::Device(
            "no supported dock, cabled mouse or asked-for dongle found. Run 'ajazz list --all' to see what is connected."
                .into(),
        ));
    }
    writeln!(out, "{}", devices_json(&states))?;
    let is_fresh =
        |(_, state): &(String, BatteryState)| matches!(state, BatteryState::Fresh { .. });
    Ok(trusted_code(states.iter().all(is_fresh)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn special_characters_are_escaped() {
        assert_eq!(quote("dock #1"), "\"dock #1\"");
        assert_eq!(quote("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(quote("line\nbreak\t"), "\"line\\u000abreak\\u0009\"");
        assert_eq!(quote("док"), "\"док\"");
    }

    #[test]
    fn every_state_has_its_own_form() {
        let states = [
            ("a".to_owned(), BatteryState::Fresh { percent: 57 }),
            ("b".to_owned(), BatteryState::Cached { percent: 99 }),
            ("c".to_owned(), BatteryState::Unknown),
            ("d".to_owned(), BatteryState::Disconnected),
        ];
        let expected = concat!(
            "{\"devices\":[",
            "{\"name\":\"a\",\"state\":\"fresh\",\"percent\":57},",
            "{\"name\":\"b\",\"state\":\"cached\",\"percent\":99},",
            "{\"name\":\"c\",\"state\":\"unknown\",\"percent\":null},",
            "{\"name\":\"d\",\"state\":\"disconnected\",\"percent\":null}",
            "]}"
        );
        assert_eq!(devices_json(&states), expected);
        assert_eq!(devices_json(&[]), "{\"devices\":[]}");
    }
}
