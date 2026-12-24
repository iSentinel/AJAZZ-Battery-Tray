//! Pictures for the 128 x 128 screen of the AJAZZ 8K dock: the mouse
//! charge as a number, and the message that brings back the dock's own
//! date and time.
//!
//! The layout was taken from a USB capture of the official AJAZZ program
//! and is the one the Linux app of this project already uses (checked on
//! a dock on 2026-12-14):
//!
//! 1. a header (`A5`) with the size in bytes and the screen rectangle
//!    (left, top, right, bottom; right and bottom are not included);
//! 2. data frames (`25`) of up to 56 bytes, numbered from 0.
//!
//! Pixels go column by column, each column from top to bottom, 2 bytes
//! per pixel (RGB565, high byte first). "Show your clock again" is the
//! official program's "Clear Screen" message (`AC`).
//!
//! Two kinds of pictures can be built here: a number of up to three
//! digits with a percent sign in the middle of the screen, and a picture
//! the caller has drawn ([`picture`]).
//!
//! ```
//! use ajazz_protocol::dock_screen::{charge_picture, is_approved_message, Width};
//!
//! let messages = charge_picture(9, Width::Narrow).unwrap();
//! assert_eq!(&messages[0][..5], &[0x00, 0xA5, 0x00, 0x01, 0x00]);
//! assert!(messages.iter().all(|message| is_approved_message(message)));
//! ```

use crate::apex_request::MIN_REQUEST_LEN;

/// Command byte of the picture header.
pub const HEADER_COMMAND: u8 = 0xA5;
/// Command byte of a picture data frame.
pub const DATA_COMMAND: u8 = 0x25;
/// Command byte of "show your date and time again".
pub const SHOW_CLOCK_COMMAND: u8 = 0xAC;
/// Data bytes carried by one data frame.
const CHUNK: usize = 56;
/// The screen is 128 x 128 pixels.
const EDGE: usize = 128;
/// Position of the check byte (message byte 7).
const CHECK_INDEX: usize = 8;
/// First data byte of a data frame.
const DATA_START: usize = 9;
/// The fixed bytes that follow the command in a header or data frame.
const FIXED: [u8; 3] = [0x00, 0x01, 0x00];
/// One font dot is drawn as 4 x 4 pixels.
const SCALE: usize = 4;
/// The font is 5 dots wide and 7 dots high.
const GLYPH_WIDTH: usize = 5;
/// Height of the font in dots.
const GLYPH_HEIGHT: usize = 7;

/// Colors as RGB565, high byte first.
const BLACK: [u8; 2] = [0x00, 0x00];
/// Below 10 %: red (`FF2020`).
const RED: [u8; 2] = [0xF9, 0x04];
/// 10 to 25 %: yellow (`FFC000`).
const YELLOW: [u8; 2] = [0xFE, 0x00];
/// Above 25 %: white.
const WHITE: [u8; 2] = [0xFF, 0xFF];

/// How many characters the number takes on the screen. Every picture of
/// one width covers the same rectangle, so a new number fully replaces
/// the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    /// Three characters (` 9%`, `25%`): for values up to 99 %, the same
    /// picture the Linux app shows for a low charge.
    Narrow,
    /// Four characters (`  9%`, `100%`): for any value.
    Wide,
}

/// The seven rows of one character of the dot font; bit 4 is the left
/// dot. Only digits, the percent sign and the space exist.
fn glyph(character: u8) -> [u8; GLYPH_HEIGHT] {
    match character {
        b'0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        b'1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        b'2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        b'3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        b'4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        b'5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        b'6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        b'7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        b'8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        b'9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        b'%' => [0x18, 0x19, 0x02, 0x04, 0x08, 0x13, 0x03],
        _ => [0; GLYPH_HEIGHT],
    }
}

/// True when the dot at (`column`, `row`) of the text is lit. Letters
/// are one empty dot apart.
fn is_lit(text: &[u8], column: usize, row: usize) -> bool {
    let (index, inside) = (column / (GLYPH_WIDTH + 1), column % (GLYPH_WIDTH + 1));
    inside < GLYPH_WIDTH && glyph(text[index])[row] & (0x10 >> inside) != 0
}

/// Draw the text in the order the dock wants: column by column, each
/// column from top to bottom. Returns (width, height, pixel bytes).
fn draw(text: &[u8], color: [u8; 2]) -> (usize, usize, Vec<u8>) {
    let dots_wide = text.len() * (GLYPH_WIDTH + 1) - 1;
    let (width, height) = (dots_wide * SCALE, GLYPH_HEIGHT * SCALE);
    let mut pixels = Vec::with_capacity(width * height * 2);
    for x in 0..width {
        for y in 0..height {
            let lit = is_lit(text, x / SCALE, y / SCALE);
            pixels.extend_from_slice(if lit { &color } else { &BLACK });
        }
    }
    (width, height, pixels)
}

/// The check byte of a message: `FF` minus the sum of message bytes
/// 0..=6 (buffer bytes 1..=7), low 8 bits.
fn check_byte(report: &[u8]) -> u8 {
    let sum = report[1..CHECK_INDEX]
        .iter()
        .fold(0u8, |sum, byte| sum.wrapping_add(*byte));
    0xFF - sum
}

/// A message of 65 zero bytes that starts with `command` and the fixed
/// bytes of a picture message.
fn picture_message(command: u8) -> Vec<u8> {
    let mut report = vec![0u8; MIN_REQUEST_LEN];
    report[1] = command;
    report[2..5].copy_from_slice(&FIXED);
    report
}

/// The messages that show a drawn picture: the header first, then the
/// data frames.
///
/// `rectangle` is left, top, right, bottom (right and bottom are not
/// included). `pixels` holds 2 bytes per pixel, column by column.
/// Returns `None` when the rectangle does not lie on the screen or the
/// number of pixels does not match it.
///
/// The dock paints everything outside the rectangle black (seen on a
/// dock on 2026-12-24), so a part of a picture cannot be replaced alone.
pub fn picture(rectangle: [usize; 4], pixels: &[u8]) -> Option<Vec<Vec<u8>>> {
    let edges = rectangle.map(|edge| u8::try_from(edge).unwrap_or(u8::MAX));
    let size = rectangle_size(&edges);
    (size != 0 && size == pixels.len()).then(|| upload(edges, pixels))
}

/// Build the header and the data frames for a picture in `rectangle`.
fn upload(rectangle: [u8; 4], pixels: &[u8]) -> Vec<Vec<u8>> {
    let mut header = picture_message(HEADER_COMMAND);
    header[5..7].copy_from_slice(&(pixels.len() as u16).to_le_bytes());
    header[9..13].copy_from_slice(&rectangle);
    header[CHECK_INDEX] = check_byte(&header);
    let mut messages = vec![header];
    for (number, chunk) in pixels.chunks(CHUNK).enumerate() {
        let mut frame = picture_message(DATA_COMMAND);
        frame[5..7].copy_from_slice(&(number as u16).to_le_bytes());
        frame[7] = chunk.len() as u8;
        frame[CHECK_INDEX] = check_byte(&frame);
        frame[DATA_START..DATA_START + chunk.len()].copy_from_slice(chunk);
        messages.push(frame);
    }
    messages
}

/// The messages that show `percent` as a number in the middle of the
/// dock screen: the header first, then the data frames.
///
/// Red below 10 %, yellow up to 25 %, white above. Returns `None` for a
/// value outside 1..=100, or for 100 with [`Width::Narrow`] (it does not
/// fit in three characters).
pub fn charge_picture(percent: u8, width: Width) -> Option<Vec<Vec<u8>>> {
    let fits = match width {
        Width::Narrow => (1..=99).contains(&percent),
        Width::Wide => (1..=100).contains(&percent),
    };
    if !fits {
        return None;
    }
    let text = match width {
        Width::Narrow => format!("{percent:>2}%"),
        Width::Wide => format!("{percent:>3}%"),
    };
    let color = match percent {
        0..=9 => RED,
        10..=25 => YELLOW,
        _ => WHITE,
    };
    let (width, height, pixels) = draw(text.as_bytes(), color);
    let (left, top) = ((EDGE - width) / 2, (EDGE - height) / 2);
    picture([left, top, left + width, top + height], &pixels)
}

/// The message that makes the dock drop the picture and show its own
/// date and time again: `00 AC 00 00 00 00 00 00 53 00 ...`.
pub fn show_clock_request() -> Vec<u8> {
    let mut report = vec![0u8; MIN_REQUEST_LEN];
    report[1] = SHOW_CLOCK_COMMAND;
    report[CHECK_INDEX] = check_byte(&report);
    report
}

/// True when the dock's answer to a picture header says "send the data".
/// `reply` is in the common layout, report ID first.
pub fn header_accepted(reply: &[u8]) -> bool {
    reply.get(1) == Some(&HEADER_COMMAND) && reply.get(2) == Some(&1)
}

/// True when the dock's answer confirms "show your clock again".
pub fn clock_confirmed(reply: &[u8]) -> bool {
    reply.get(1) == Some(&SHOW_CLOCK_COMMAND)
}

/// Bytes of a rectangle on the screen (2 per pixel); 0 if it does not
/// lie on the screen.
fn rectangle_size(rectangle: &[u8]) -> usize {
    let [left, top, right, bottom] = [0, 1, 2, 3].map(|index| usize::from(rectangle[index]));
    if left < right && right <= EDGE && top < bottom && bottom <= EDGE {
        (right - left) * (bottom - top) * 2
    } else {
        0
    }
}

/// True for a picture header whose size matches its rectangle.
fn is_header(report: &[u8]) -> bool {
    let size = usize::from(u16::from_le_bytes([report[5], report[6]]));
    report[7] == 0
        && size != 0
        && size == rectangle_size(&report[9..13])
        && report[13..].iter().all(|byte| *byte == 0)
}

/// True for a data frame with a possible length and zero padding.
fn is_data_frame(report: &[u8]) -> bool {
    let length = usize::from(report[7]);
    (1..=CHUNK).contains(&length) && report[DATA_START + length..].iter().all(|byte| *byte == 0)
}

/// True only for the three screen messages in their exact shape: a
/// picture header, a picture data frame, or "show your clock again".
pub fn is_approved_message(report: &[u8]) -> bool {
    if report.len() != MIN_REQUEST_LEN || report[0] != 0 {
        return false;
    }
    if report[CHECK_INDEX] != check_byte(report) {
        return false;
    }
    match report[1] {
        SHOW_CLOCK_COMMAND => report == show_clock_request(),
        HEADER_COMMAND => report[2..5] == FIXED && is_header(report),
        DATA_COMMAND => report[2..5] == FIXED && is_data_frame(report),
        _ => false,
    }
}

/// True when `frame` is the data frame number `number` and carries
/// exactly `length` bytes.
fn is_frame_number(frame: &[u8], number: usize, length: usize) -> bool {
    is_approved_message(frame)
        && frame[1] == DATA_COMMAND
        && usize::from(u16::from_le_bytes([frame[5], frame[6]])) == number
        && usize::from(frame[7]) == length
}

/// True only for one whole picture: a header first, then exactly the
/// data frames it announces, numbered 0, 1, 2, ... without a gap or a
/// repeat, each full except the last, and together as many bytes as the
/// header says. Anything else (a second header, "show your clock again"
/// in the middle, a missing or extra frame) is refused.
pub fn is_whole_picture(messages: &[Vec<u8>]) -> bool {
    let Some((header, frames)) = messages.split_first() else {
        return false;
    };
    if !is_approved_message(header) || header[1] != HEADER_COMMAND {
        return false;
    }
    let size = usize::from(u16::from_le_bytes([header[5], header[6]]));
    if frames.len() != size.div_ceil(CHUNK) {
        return false;
    }
    frames.iter().enumerate().all(|(number, frame)| {
        let length = (size - number * CHUNK).min(CHUNK);
        is_frame_number(frame, number, length)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_picture_in_the_right_order_is_accepted() {
        let picture = charge_picture(9, Width::Narrow).unwrap();
        assert!(is_whole_picture(&picture));
        assert!(is_whole_picture(&charge_picture(100, Width::Wide).unwrap()));
        let changed = |change: fn(&mut Vec<Vec<u8>>)| {
            let mut messages = charge_picture(9, Width::Narrow).unwrap();
            change(&mut messages);
            is_whole_picture(&messages)
        };
        assert!(!is_whole_picture(&[]));
        // No header, a header alone, two headers.
        assert!(!changed(|messages| drop(messages.remove(0))));
        assert!(!changed(|messages| messages.truncate(1)));
        assert!(!changed(|messages| messages[1] = messages[0].clone()));
        // "Show your clock again" in place of a frame.
        assert!(!changed(|messages| messages[2] = show_clock_request()));
        // A missing, repeated, swapped or extra frame.
        assert!(!changed(|messages| drop(messages.remove(3))));
        assert!(!changed(|messages| drop(messages.pop())));
        assert!(!changed(|messages| messages[4] = messages[3].clone()));
        assert!(!changed(|messages| messages.swap(2, 3)));
        assert!(!changed(|messages| messages.push(messages[1].clone())));
    }

    /// A short fingerprint of all bytes (FNV-1a, 64 bits), to compare a
    /// whole upload with the one the Linux app builds.
    fn fingerprint(messages: &[Vec<u8>]) -> u64 {
        let bytes = messages.iter().flatten();
        bytes.fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    #[test]
    fn low_charge_pictures_are_the_same_bytes_as_in_the_linux_app() {
        // Fingerprints of `dock_charge.charge_messages(9)` and `(25)`.
        let nine = charge_picture(9, Width::Narrow).unwrap();
        assert_eq!(
            (nine.len(), fingerprint(&nine)),
            (69, 0x286e_2295_7fc9_4dd4)
        );
        let quarter = charge_picture(25, Width::Narrow).unwrap();
        let expected = (69, 0x5fab_5519_5992_0f14);
        assert_eq!((quarter.len(), fingerprint(&quarter)), expected);
        // Header as captured: size 0x0EE0, rectangle 30,50 - 98,78.
        let header = [0x00, 0xA5, 0x00, 0x01, 0x00, 0xE0, 0x0E, 0x00, 0x6B];
        assert_eq!(nine[0][..9], header);
        assert_eq!(nine[0][9..13], [0x1E, 0x32, 0x62, 0x4E]);
    }

    #[test]
    fn wide_pictures_match_the_linux_drawing_code() {
        // `screen.build_centered(*screen.render_text(" 99%", 4, ...))`.
        let high = charge_picture(99, Width::Wide).unwrap();
        assert_eq!(
            (high.len(), fingerprint(&high)),
            (93, 0x3238_41b9_22b8_9800)
        );
        let full = charge_picture(100, Width::Wide).unwrap();
        assert_eq!(
            (full.len(), fingerprint(&full)),
            (93, 0x429c_48d8_1f37_6bd0)
        );
    }

    #[test]
    fn a_drawn_picture_must_match_its_rectangle() {
        let whole = picture([0, 0, 128, 128], &[0; 32_768]).unwrap();
        assert_eq!(whole.len(), 587);
        assert!(is_whole_picture(&whole));
        assert!(picture([0, 0, 128, 128], &[0; 32_766]).is_none());
        assert!(picture([0, 0, 129, 128], &[0; 33_024]).is_none());
        assert!(picture([5, 5, 5, 9], &[]).is_none());
    }

    #[test]
    fn impossible_values_give_no_picture() {
        assert!(charge_picture(0, Width::Narrow).is_none());
        assert!(charge_picture(100, Width::Narrow).is_none());
        assert!(charge_picture(0, Width::Wide).is_none());
        assert!(charge_picture(101, Width::Wide).is_none());
    }

    #[test]
    fn show_clock_message_matches_the_capture() {
        let request = show_clock_request();
        assert_eq!(request[..10], [0, 0xAC, 0, 0, 0, 0, 0, 0, 0x53, 0]);
        assert!(is_approved_message(&request));
        assert!(clock_confirmed(&[0, 0xAC, 0xAA, 0xAA, 0x55, 0x55]));
        assert!(!clock_confirmed(&[0, 0xA5, 1]));
        assert!(header_accepted(&[0, 0xA5, 1]));
        assert!(!header_accepted(&[0, 0xA5, 0]));
        assert!(!header_accepted(&[]));
    }

    #[test]
    fn every_built_message_is_approved_and_changed_ones_are_not() {
        let messages = charge_picture(100, Width::Wide).unwrap();
        assert!(messages.iter().all(|message| is_approved_message(message)));
        for message in [&messages[0], &messages[1], &show_clock_request()] {
            for index in 0..9 {
                let mut changed = message.clone();
                changed[index] ^= 0x40;
                assert!(!is_approved_message(&changed), "byte {index}");
            }
            assert!(!is_approved_message(&message[..64]));
        }
    }

    #[test]
    fn other_commands_and_wrong_rectangles_are_refused() {
        let battery = crate::apex_request::battery_request(65).unwrap();
        assert!(!is_approved_message(&battery));
        // A rectangle that leaves the screen, with a matching check byte.
        let mut header = charge_picture(9, Width::Narrow).unwrap().remove(0);
        header[11] = 200;
        header[CHECK_INDEX] = check_byte(&header);
        assert!(!is_approved_message(&header));
        // A data frame that claims more bytes than a frame can carry.
        let mut frame = charge_picture(9, Width::Narrow).unwrap().remove(1);
        frame[7] = 57;
        frame[CHECK_INDEX] = check_byte(&frame);
        assert!(!is_approved_message(&frame));
    }
}
