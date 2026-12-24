//! The panel: a picture for the 128 x 128 dock screen with the mouse
//! charge, the date and the load of the computer.
//!
//! This module only draws. The dock keeps only the last rectangle it was
//! sent and paints the rest of the screen black (seen on a dock on
//! 2026-12-24), so the panel is always sent whole. That takes about
//! eight seconds, which is why it has no running time.
//!
//! ```
//! use ajazz_core::panel::{Panel, AREA};
//!
//! let panel = Panel {
//!     date: "TH 24.12".into(),
//!     label: "Mouse".into(),
//!     charge: 87,
//!     load: Some((7, 41)),
//! };
//! let pixels = panel.draw();
//! let [left, top, right, bottom] = AREA;
//! assert_eq!(pixels.len(), (right - left) * (bottom - top) * 2);
//! ```

/// The rectangle the panel covers: left, top, right, bottom (right and
/// bottom are not included). The rows above and below it are black.
pub const AREA: [usize; 4] = [0, 6, EDGE, 116];
/// The dock screen is 128 x 128 pixels.
const EDGE: usize = 128;
/// Digits for the charge.
const BIG: &[u8] = include_bytes!("../fonts/big.bin");
/// Date and label.
const MEDIUM: &[u8] = include_bytes!("../fonts/medium.bin");
/// Load of the computer.
const SMALL: &[u8] = include_bytes!("../fonts/small.bin");

/// A color: red, green and blue, 0 to 255 each.
type Color = [u8; 3];
const WHITE: Color = [0xFF, 0xFF, 0xFF];
const DATE_COLOR: Color = [0x8F, 0xC7, 0xFF];
const LABEL_COLOR: Color = [0xB0, 0xB0, 0xB0];
const MEMORY_COLOR: Color = [0xFF, 0xB0, 0x60];
/// The empty part of the charge bar.
const BAR_COLOR: Color = [0x30, 0x30, 0x30];

/// First and last column (not included) of the bar and of the last line.
const SIDES: (usize, usize) = (6, 122);
/// Rows where the parts of the panel begin.
const CHARGE_ROW: usize = 6;
const DATE_ROW: usize = 48;
const LABEL_ROW: usize = 69;
const BAR_ROW: usize = 87;
const LOAD_ROW: usize = 105;
/// Height of the charge bar.
const BAR_HEIGHT: usize = 5;

/// A drawn picture of the whole screen: RGB565 pixels, column by column,
/// each from top to bottom.
struct Picture(Vec<u16>);

/// What the panel shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panel {
    /// The date as text, such as `TH 24.12`.
    pub date: String,
    /// The word above the charge bar, such as `AJ159 APEX`.
    pub label: String,
    /// Charge of the mouse in percent.
    pub charge: u8,
    /// Processor and memory use in percent; `None` leaves the line out.
    pub load: Option<(u8, u8)>,
}

/// Where a text begins.
enum Place {
    /// At this column.
    Left(usize),
    /// So that it ends before this column.
    Right(usize),
    /// In the middle of the screen.
    Middle,
}

/// Turn a color into RGB565.
fn rgb565([red, green, blue]: Color) -> u16 {
    (u16::from(red) >> 3) << 11 | (u16::from(green) >> 2) << 5 | u16::from(blue) >> 3
}

/// The brightness bytes of `character` in a glyph file, column by
/// column. `None` when the file does not have it. The file layout is
/// described in `fonts/make_fonts.py`.
fn glyph(font: &'static [u8], character: char) -> Option<&'static [u8]> {
    let (height, mut rest) = font.split_first()?;
    while let Some((head, tail)) = rest.split_at_checked(5) {
        let size = usize::from(head[4]) * usize::from(*height);
        let (pixels, next) = tail.split_at_checked(size)?;
        if head[..4] == u32::from(character).to_le_bytes() {
            return Some(pixels);
        }
        rest = next;
    }
    None
}

/// True when the font of the date and the label has every character of
/// `text`.
pub fn has_glyphs(text: &str) -> bool {
    text.chars()
        .all(|character| glyph(MEDIUM, character).is_some())
}

/// The color for a charge: red below 10 %, yellow up to 25 %, green above.
fn charge_color(percent: u8) -> Color {
    match percent {
        0..=9 => [0xFF, 0x20, 0x20],
        10..=25 => [0xFF, 0xC0, 0x00],
        _ => [0x40, 0xE0, 0x60],
    }
}

impl Picture {
    /// A black screen.
    fn black() -> Self {
        Self(vec![0; EDGE * EDGE])
    }

    /// Color one pixel. Pixels outside the screen are left out.
    fn set(&mut self, x: usize, y: usize, color: Color) {
        if x < EDGE && y < EDGE {
            self.0[x * EDGE + y] = rgb565(color);
        }
    }

    /// Fill `width` columns of the charge bar.
    fn bar(&mut self, width: usize, color: Color) {
        for x in SIDES.0..SIDES.0 + width {
            for y in BAR_ROW..BAR_ROW + BAR_HEIGHT {
                self.set(x, y, color);
            }
        }
    }

    /// Write `text` with its top at row `top`. Characters the font does
    /// not have are left out.
    fn text(&mut self, text: &str, font: &'static [u8], place: Place, top: usize, color: Color) {
        let height = usize::from(font[0]);
        let glyphs = text.chars().filter_map(|character| glyph(font, character));
        let columns: Vec<&[u8]> = glyphs.flat_map(|pixels| pixels.chunks(height)).collect();
        let left = match place {
            Place::Left(column) => column,
            Place::Right(end) => end.saturating_sub(columns.len()),
            Place::Middle => EDGE.saturating_sub(columns.len()) / 2,
        };
        for (x, column) in columns.into_iter().enumerate() {
            for (y, brightness) in column.iter().enumerate() {
                let part = |value: u8| (u16::from(value) * u16::from(*brightness) / 255) as u8;
                self.set(left + x, top + y, color.map(part));
            }
        }
    }

    /// The pixels of [`AREA`] as the dock wants them: column by column,
    /// 2 bytes each, high byte first.
    fn bytes(&self) -> Vec<u8> {
        let [left, top, right, bottom] = AREA;
        let columns = (left..right).map(|x| x * EDGE);
        let pixels = columns.flat_map(|x| &self.0[x + top..x + bottom]);
        pixels.flat_map(|pixel| pixel.to_be_bytes()).collect()
    }
}

impl Panel {
    /// Draw the panel. Returns the pixels of [`AREA`] in the order the
    /// dock wants: column by column, 2 bytes each, high byte first.
    pub fn draw(&self) -> Vec<u8> {
        let mut picture = Picture::black();
        let color = charge_color(self.charge);
        let charge = format!("{}%", self.charge);
        picture.text(&charge, BIG, Place::Middle, CHARGE_ROW, color);
        picture.text(&self.date, MEDIUM, Place::Middle, DATE_ROW, DATE_COLOR);
        picture.text(&self.label, MEDIUM, Place::Middle, LABEL_ROW, LABEL_COLOR);
        let width = SIDES.1 - SIDES.0;
        picture.bar(width, BAR_COLOR);
        picture.bar(width * usize::from(self.charge.min(100)) / 100, color);
        if let Some((processor, memory)) = self.load {
            let (left, right) = (Place::Left(SIDES.0), Place::Right(SIDES.1));
            picture.text(&format!("CPU {processor}%"), SMALL, left, LOAD_ROW, WHITE);
            picture.text(
                &format!("RAM {memory}%"),
                SMALL,
                right,
                LOAD_ROW,
                MEMORY_COLOR,
            );
        }
        picture.bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Width of a text in pixels.
    fn width(font: &'static [u8], text: &str) -> usize {
        let glyphs = text.chars().filter_map(|character| glyph(font, character));
        let widths = glyphs.map(|pixels| pixels.len() / usize::from(font[0]));
        widths.sum()
    }

    /// The row after the last one of a text that begins at `row`.
    fn end(font: &[u8], row: usize) -> usize {
        row + usize::from(font[0])
    }

    #[test]
    fn every_character_of_the_panel_has_a_glyph() {
        for (font, text) in [(BIG, "0123456789%"), (SMALL, "CPU RAM 0123456789%")] {
            for character in text.chars() {
                assert!(glyph(font, character).is_some(), "{character}");
            }
        }
        assert!(has_glyphs("TH 24.12 AJ159 APEX") && !has_glyphs("x"));
        assert!(glyph(BIG, 'x').is_none());
    }

    #[test]
    fn the_parts_fit_and_do_not_touch() {
        assert!(width(BIG, "100%") <= EDGE);
        let load = width(SMALL, "CPU 100%") + width(SMALL, "RAM 100%");
        assert!(load + 4 < SIDES.1 - SIDES.0, "{load}");
        assert!(width(MEDIUM, "AJ159 APEX") <= SIDES.1 - SIDES.0);
        assert!(end(BIG, CHARGE_ROW) < DATE_ROW);
        assert!(end(MEDIUM, DATE_ROW) < LABEL_ROW);
        assert!(end(MEDIUM, LABEL_ROW) < BAR_ROW);
        let rows = AREA[1]..=AREA[3];
        assert!(rows.contains(&CHARGE_ROW) && rows.contains(&end(SMALL, LOAD_ROW)));
    }

    #[test]
    fn the_bytes_go_column_by_column_with_the_high_byte_first() {
        let mut picture = Picture::black();
        picture.set(1, AREA[1] + 2, [0xFF, 0, 0]);
        let bytes = picture.bytes();
        let position = ((AREA[3] - AREA[1]) + 2) * 2;
        assert_eq!(bytes[position..position + 2], [0xF8, 0]);
        assert_eq!(bytes.iter().filter(|byte| **byte != 0).count(), 1);
    }

    #[test]
    fn a_panel_without_load_leaves_that_line_out() {
        let panel = |load| Panel {
            date: "TH 24.12".into(),
            label: "Mouse".into(),
            charge: 9,
            load,
        };
        assert_ne!(panel(None).draw(), panel(Some((1, 2))).draw());
        assert_eq!(panel(None).draw().len(), 28_160);
    }
}
