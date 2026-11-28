//! Pixel-aligned charge numerals for the Windows notification area.

const SIDE: usize = 16;
type Pixel = [u8; 4];
const INK: Pixel = [250, 251, 253, 255];
const OUTLINE: Pixel = [20, 24, 31, 255];

// Four columns leave room for all three digits of 100 at native tray size.
const DIGITS: [[u8; 9]; 10] = [
    [0x6, 0xf, 0x9, 0x9, 0x9, 0x9, 0x9, 0xf, 0x6],
    [0x4, 0xc, 0x4, 0x4, 0x4, 0x4, 0x4, 0x4, 0xe],
    [0x6, 0xf, 0x9, 0x1, 0x2, 0x4, 0x8, 0xf, 0xf],
    [0x6, 0xf, 0x9, 0x1, 0x6, 0x1, 0x9, 0xf, 0x6],
    [0x2, 0x6, 0x6, 0xa, 0xa, 0xf, 0xf, 0x2, 0x2],
    [0xf, 0xf, 0x8, 0xe, 0xf, 0x1, 0x9, 0xf, 0x6],
    [0x6, 0xf, 0x8, 0xe, 0xf, 0x9, 0x9, 0xf, 0x6],
    [0xf, 0xf, 0x1, 0x2, 0x2, 0x4, 0x4, 0x8, 0x8],
    [0x6, 0xf, 0x9, 0xf, 0x6, 0xf, 0x9, 0xf, 0x6],
    [0x6, 0xf, 0x9, 0x9, 0xf, 0x7, 0x1, 0xf, 0x6],
];
const DASH: [u8; 9] = [0, 0, 0, 0, 0xf, 0, 0, 0, 0];

pub fn render(size: usize, percent: Option<u8>) -> Vec<u8> {
    let percent = percent.map(|p| p.min(100));
    let glyphs: Vec<&[u8; 9]> = match percent {
        Some(p) => p
            .to_string()
            .bytes()
            .map(|b| &DIGITS[(b - b'0') as usize])
            .collect(),
        None => vec![&DASH],
    };

    let mut icon = [[[0; 4]; SIDE]; SIDE];
    let x0 = (SIDE - (glyphs.len() * 5 - 1)) / 2;
    let mut text = [[false; SIDE]; SIDE];
    for (i, glyph) in glyphs.iter().enumerate() {
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..4 {
                text[row + 2][x0 + i * 5 + col] = bits & (0b1000 >> col) != 0;
            }
        }
    }
    for (y, row) in text.iter().enumerate() {
        for (x, &on) in row.iter().enumerate() {
            if on {
                for outline_row in &mut icon[y - 1..=y + 1] {
                    outline_row[x - 1..=x + 1].fill(OUTLINE);
                }
            }
        }
    }
    for (pixels, row) in icon.iter_mut().zip(text) {
        for (pixel, on) in pixels.iter_mut().zip(row) {
            if on {
                *pixel = INK;
            }
        }
    }

    if let Some(p) = percent {
        let color = match p {
            0..=15 => [255, 105, 113, 255],
            16..=35 => [255, 196, 88, 255],
            _ => [115, 224, 163, 255],
        };
        for row in &mut icon[12..=15] {
            row[1..15].fill(OUTLINE);
        }
        let filled = (12 * usize::from(p)).div_ceil(100);
        for row in &mut icon[13..=14] {
            row[2..14].fill([125, 134, 147, 255]);
            row[2..2 + filled].fill(color);
        }
    }

    // Scale the grid without blurring the digit strokes.
    let source = |v| (2 * v + 1) * SIDE / (2 * size);
    let mut rgba = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            rgba.extend_from_slice(&icon[source(y)][source(x)]);
        }
    }
    rgba
}
