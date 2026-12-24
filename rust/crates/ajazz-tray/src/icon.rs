//! Draws the tray icon: a colored square with the battery number.
//!
//! The picture is made in memory (no image files and no font files), so
//! the program stays a single small file.

use crate::view::Badge;

/// Width and height of the icon in pixels.
pub const SIZE: usize = 32;

/// One color as red, green, blue.
type Rgb = [u8; 3];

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

/// The color of the icon while the battery is fine, chosen in the
/// menu. Low, old and missing values keep their warning colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IconColor {
    /// The usual color.
    #[default]
    Green,
    /// Blue.
    Blue,
    /// Purple.
    Purple,
    /// Teal (blue-green).
    Teal,
    /// Pink.
    Pink,
    /// Slate (gray-blue).
    Slate,
}

impl IconColor {
    /// Every color with its name in the settings file and its shade.
    /// The names and shades are the ones of the Windows app, except
    /// green, which stays the shade this icon always had.
    pub const ALL: [(IconColor, &'static str, Rgb); 6] = [
        (IconColor::Green, "green", [0x2E, 0x9E, 0x44]),
        (IconColor::Blue, "blue", [0x24, 0x64, 0xC7]),
        (IconColor::Purple, "purple", [0x78, 0x44, 0xB3]),
        (IconColor::Teal, "teal", [0x08, 0x7E, 0x8B]),
        (IconColor::Pink, "pink", [0xB8, 0x32, 0x80]),
        (IconColor::Slate, "slate", [0x46, 0x5B, 0x78]),
    ];

    /// The name of this color in the settings file.
    pub fn code(self) -> &'static str {
        let found = Self::ALL.iter().find(|(color, _, _)| *color == self);
        found.map_or("green", |(_, code, _)| code)
    }

    /// The color for a name; anything unknown means green.
    pub fn from_code(code: &str) -> Self {
        let found = Self::ALL.iter().find(|(_, known, _)| *known == code);
        found.map_or(IconColor::Green, |(color, _, _)| *color)
    }

    /// The shade of this color as red, green, blue.
    fn rgb(self) -> Rgb {
        let found = Self::ALL.iter().find(|(color, _, _)| *color == self);
        found.map_or([0x2E, 0x9E, 0x44], |(_, _, rgb)| *rgb)
    }
}

/// The text and the background color for a badge. Fresh values are red
/// up to 10 %, orange up to 25 % and `fine` (the chosen color) above;
/// old values are gray.
pub fn badge_style(badge: Badge, fine: IconColor) -> (String, Rgb) {
    match badge {
        Badge::Fresh(percent) => {
            let color = match percent {
                0..=10 => RED,
                11..=25 => ORANGE,
                _ => fine.rgb(),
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

/// Draw the icon for a badge, in the color `fine` while the battery is
/// fine. Returns `SIZE * SIZE` pixels, four bytes each (red, green,
/// blue, opacity), row by row from the top.
pub fn render(badge: Badge, fine: IconColor) -> Vec<u8> {
    let (text, background) = badge_style(badge, fine);
    let mut pixels = vec![0u8; SIZE * SIZE * 4];
    for index in 0..SIZE * SIZE {
        put(&mut pixels, index % SIZE, index / SIZE, background);
    }
    draw_text(&mut pixels, &text);
    pixels
}
