//! How much room words take, without a window to draw them in: whether a text fits its box can be said by
//! `stack.check`, and to an agent that sees nothing. The widths are those of the font apps are drawn in
//! (Ubuntu Light), or of another font once they were read from it; a test beside the drawing code holds them to it.

use crate::Style;

/// How wide the characters from space to `~` are, in thousandths of the font size.
const WIDTHS: [u16; 95] = [
    228, 274, 392, 653, 564, 831, 648, 240, 310, 310, 472, 564, 246, 282, 246, 359, 564, 564, 564, 564, 564, 564, 564, 564, 564, 564, 246, 246, 564,
    564, 564, 380, 940, 641, 630, 609, 702, 555, 520, 658, 692, 248, 487, 599, 502, 865, 709, 774, 592, 774, 618, 517, 548, 680, 624, 921, 608, 569,
    560, 310, 359, 310, 564, 490, 376, 509, 583, 460, 583, 548, 376, 573, 569, 237, 237, 495, 255, 863, 569, 582, 583, 583, 374, 428, 387, 569, 480,
    775, 499, 474, 455, 319, 262, 319, 564,
];

/// How much room a box leaves on the left and on the right of the words in it.
pub const INSET: f64 = 4.0;

/// How wide a font's letters are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Letters([u16; 95]);

impl Default for Letters {
    fn default() -> Letters {
        Letters(WIDTHS)
    }
}

impl Letters {
    /// The widths of the characters from space to `~`, in thousandths of the font size.
    pub fn of(widths: [u16; 95]) -> Letters {
        Letters(widths)
    }

    fn letter(&self, c: char) -> f64 {
        let known = |c: char| u32::from(c).checked_sub(32).and_then(|i| self.0.get(i as usize)).map(|w| f64::from(*w) / 1000.0);
        // Letters with accents are as wide as an `n`; pictures and signs from other fonts are as wide as high.
        known(c).or_else(|| known('n').filter(|_| c.is_alphabetic() && u32::from(c) < 0x3000)).unwrap_or(1.0)
    }

    /// How wide `text` is on one line.
    pub fn width(&self, text: &str, style: &Style) -> f64 {
        text.chars().map(|c| self.letter(c) * style.font_size + style.letter_spacing).sum()
    }

    /// How wide the widest line is and how many there are when `text` is wrapped at `room`.
    pub fn wrapped(&self, text: &str, style: &Style, room: f64) -> (f64, usize) {
        let (mut widest, mut lines) = (0.0_f64, 0);
        for line in text.split('\n') {
            lines += 1;
            let mut at = 0.0;
            for word in line.split_inclusive(' ') {
                // A word stays on a line when the space after it does too: so the drawing library breaks them.
                let (whole, inked) = (self.width(word, style), self.width(word.trim_end(), style));
                if at > 0.0 && at + whole > room {
                    lines += 1;
                    at = 0.0;
                }
                widest = widest.max((at + inked).min(room));
                at += whole;
                // A word that is wider than the box is broken.
                while at > room && room > 0.0 {
                    lines += 1;
                    at -= room;
                }
            }
        }
        (widest, lines)
    }
}

/// Whether words in a box this high start at its top, also while there is only one line of them: in a box for a
/// story they must not jump when it grows. In a label, a heading or an input one line sits in the middle.
pub fn from_the_top(box_height: f64, line: f64) -> bool {
    box_height >= 2.6 * line + crate::roles::TEXT_TOP
}

/// How high `lines` lines are.
pub fn height(lines: usize, style: &Style) -> f64 {
    lines as f64 * style.font_size * style.line_height
}

#[cfg(test)]
mod tests {
    use super::{Letters, from_the_top};
    use crate::Style;

    fn width(text: &str, s: &Style) -> f64 {
        Letters::default().width(text, s)
    }

    fn wrapped(text: &str, s: &Style, room: f64) -> (f64, usize) {
        Letters::default().wrapped(text, s, room)
    }

    #[test]
    fn words_wrap_where_the_box_ends() {
        let s = Style { font_size: 20.0, ..Style::default() };
        assert!((width("Hello", &s) - 20.0 * (0.692 + 0.548 + 0.255 * 2.0 + 0.582)).abs() < 1e-9);
        assert_eq!(wrapped("Hello", &s, 500.0).1, 1);
        assert_eq!(wrapped("Hello there you", &s, width("Hello there", &s) + 1.0).1, 2);
        assert_eq!(wrapped("Hello there you", &s, width("Hello there ", &s) + 1.0).1, 2);
        assert_eq!(wrapped("Hi Hello you", &s, width("Hi Hello", &s) + 1.0).1, 3);
        assert_eq!(wrapped("a\n\nb", &s, 500.0).1, 3);
        assert_eq!(wrapped("", &s, 500.0).1, 1);
        assert!(from_the_top(130.0, 24.0) && !from_the_top(44.0, 19.0));
        assert_eq!(wrapped("mmmmmmmmmm", &s, 100.0).1, 2);
        assert!(wrapped("mmmmmmmmmm", &s, 100.0).0 <= 100.0);
    }
}
