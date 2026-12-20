//! Draws the battery level onto the tray icon, as a small number in the corner.

/// Digits 0-9, 3x5 pixels, one row per entry, most significant bit left.
const DIGITS: [[u8; 5]; 10] = [
    [0b111, 0b101, 0b101, 0b101, 0b111],
    [0b010, 0b110, 0b010, 0b010, 0b111],
    [0b111, 0b001, 0b111, 0b100, 0b111],
    [0b111, 0b001, 0b111, 0b001, 0b111],
    [0b101, 0b101, 0b111, 0b001, 0b001],
    [0b111, 0b100, 0b111, 0b001, 0b111],
    [0b111, 0b100, 0b111, 0b101, 0b111],
    [0b111, 0b001, 0b001, 0b001, 0b001],
    [0b111, 0b101, 0b111, 0b101, 0b111],
    [0b111, 0b101, 0b111, 0b001, 0b111],
];

const NORMAL: [u8; 4] = [0x1c, 0x1c, 0x1e, 0xf0];
const ALARM: [u8; 4] = [0xff, 0x3b, 0x30, 0xff];
const TEXT: [u8; 4] = [0xff, 0xff, 0xff, 0xff];

struct Canvas {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
}

impl Canvas {
    fn fill(&mut self, x: u32, y: u32, width: u32, height: u32, color: [u8; 4]) {
        for row in y..(y + height).min(self.height) {
            for column in x..(x + width).min(self.width) {
                let index = ((row * self.width + column) * 4) as usize;
                self.rgba[index..index + 4].copy_from_slice(&color);
            }
        }
    }
}

/// Returns `rgba` (`width` x `height`, RGBA8) with `level` drawn in the bottom right corner, on a
/// red badge when `low`.
#[must_use]
pub fn render(rgba: &[u8], width: u32, height: u32, level: u8, low: bool) -> Vec<u8> {
    if rgba.len() != (width * height * 4) as usize {
        log::warn!("Tray icon has {} bytes, expected {width}x{height} RGBA", rgba.len());
        return rgba.to_vec();
    }
    let mut canvas = Canvas { rgba: rgba.to_vec(), width, height };
    let digits: Vec<usize> = level.min(100).to_string().bytes().map(|digit| usize::from(digit - b'0')).collect();
    let count = u32::try_from(digits.len()).unwrap_or(3);
    let scale = (width / 16).max(1);
    let text_width = count * 3 * scale + (count - 1) * scale;
    let badge_width = (text_width + 2 * scale).min(width);
    let badge_height = (5 * scale + 2 * scale).min(height);
    let left = width - badge_width;
    let top = height - badge_height;

    canvas.fill(left, top, badge_width, badge_height, if low { ALARM } else { NORMAL });
    for (index, digit) in digits.iter().enumerate() {
        let origin = left + scale + u32::try_from(index).unwrap_or(0) * 4 * scale;
        for (row, bits) in DIGITS[*digit].iter().enumerate() {
            for column in 0..3u32 {
                if bits & (0b100 >> column) != 0 {
                    let x = origin + column * scale;
                    let y = top + scale + u32::try_from(row).unwrap_or(0) * scale;
                    canvas.fill(x, y, scale, scale, TEXT);
                }
            }
        }
    }
    canvas.rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
        let index = ((y * width + x) * 4) as usize;
        rgba[index..index + 4].try_into().unwrap()
    }

    #[test]
    fn draws_into_the_corner() {
        let blank = vec![0u8; 32 * 32 * 4];
        let icon = render(&blank, 32, 32, 7, false);
        assert_eq!(pixel(&icon, 32, 0, 0), [0, 0, 0, 0]);
        assert_eq!(pixel(&icon, 32, 31, 31), NORMAL);
        // Top row of the 7 is solid.
        assert_eq!(pixel(&icon, 32, 32 - 5 * 2 + 2, 32 - 7 * 2 + 2), TEXT);
    }

    #[test]
    fn fits_three_digits_and_marks_low_levels() {
        let blank = vec![0u8; 32 * 32 * 4];
        let icon = render(&blank, 32, 32, 100, true);
        assert_eq!(pixel(&icon, 32, 31, 31), ALARM);
        assert_eq!(pixel(&icon, 32, 32 - 26, 31), ALARM);
        assert_eq!(pixel(&icon, 32, 32 - 27, 31), [0, 0, 0, 0]);
    }

    #[test]
    fn leaves_malformed_input_alone() {
        assert_eq!(render(&[1, 2, 3], 32, 32, 50, false), vec![1, 2, 3]);
    }
}
