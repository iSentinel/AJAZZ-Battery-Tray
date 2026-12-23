//! Draws the tray icon: a colored square with the battery number.
//!
//! The picture is made in memory (no image files and no font files), so
//! the program stays a single small file.

use crate::view::Badge;

/// Width and height of the icon in pixels.
pub const SIZE: usize = 32;

/// One color as red, green, blue.
type Rgb = [u8; 3];

const GREEN: Rgb = [0x2E, 0x9E, 0x44];
const ORANGE: Rgb = [0xE0, 0x8A, 0x00];
const RED: Rgb = [0xD1, 0x2F, 0x2F];
const GRAY: Rgb = [0x6E, 0x6E, 0x6E];
const WHITE: Rgb = [0xFF, 0xFF, 0xFF];

/// Width and height of one character of the built-in font, in dots.
const GLYPH_WIDTH: usize = 3;
const GLYPH_HEIGHT: usize = 5;

/// The dots of one character: five rows, three bits each (left dot is
/// the highest bit). Unknown characters are drawn as a dash.
fn glyph(character: char) -> [u8; GLYPH_HEIGHT] {
    match character {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        _ => [0b000, 0b000, 0b111, 0b000, 0b000],
    }
}

/// The text and the background color for a badge. Fresh values are red
/// up to 10 %, orange up to 25 % and green above; old values are gray.
pub fn badge_style(badge: Badge) -> (String, Rgb) {
    match badge {
        Badge::Fresh(percent) => {
            let color = match percent {
                0..=10 => RED,
                11..=25 => ORANGE,
                _ => GREEN,
            };
            (percent.to_string(), color)
        }
        Badge::Cached(percent) => (percent.to_string(), GRAY),
        Badge::Unknown => ("--".into(), GRAY),
    }
}

/// Set one pixel of the picture.
fn put(pixels: &mut [u8], x: usize, y: usize, color: Rgb) {
    let start = (y * SIZE + x) * 4;
    pixels[start..start + 3].copy_from_slice(&color);
    pixels[start + 3] = 0xFF;
}

/// Draw `text` in white, centered, as large as fits.
fn draw_text(pixels: &mut [u8], text: &str) {
    let count = text.chars().count().max(1);
    // Each character is 3 dots wide with a 1-dot gap between characters.
    let dots_wide = count * (GLYPH_WIDTH + 1) - 1;
    let scale = ((SIZE - 4) / dots_wide).min((SIZE - 4) / GLYPH_HEIGHT);
    let left = (SIZE - dots_wide * scale) / 2;
    let top = (SIZE - GLYPH_HEIGHT * scale) / 2;
    for (index, character) in text.chars().enumerate() {
        let rows = glyph(character);
        for dot in 0..GLYPH_WIDTH * GLYPH_HEIGHT {
            let (column, row) = (dot % GLYPH_WIDTH, dot / GLYPH_WIDTH);
            if rows[row] & (0b100 >> column) == 0 {
                continue;
            }
            let x = left + (index * (GLYPH_WIDTH + 1) + column) * scale;
            let y = top + row * scale;
            for offset in 0..scale * scale {
                put(pixels, x + offset % scale, y + offset / scale, WHITE);
            }
        }
    }
}

/// Draw the icon for a badge. Returns `SIZE * SIZE` pixels, four bytes
/// each (red, green, blue, opacity), row by row from the top.
pub fn render(badge: Badge) -> Vec<u8> {
    let (text, background) = badge_style(badge);
    let mut pixels = vec![0u8; SIZE * SIZE * 4];
    for index in 0..SIZE * SIZE {
        put(&mut pixels, index % SIZE, index / SIZE, background);
    }
    draw_text(&mut pixels, &text);
    pixels
}
