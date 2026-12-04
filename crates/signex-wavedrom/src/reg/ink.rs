//! Register text with its measured extent: every text records how far it
//! reaches, so the drawing widens to hold it, and a label can be fitted to
//! its field with an ellipsis. Widths come from the theme's font metrics.

use crate::skin::translate;
use crate::source::reg::js_round;
use crate::svg::{Element, number};
use crate::theme::Font;

/// What a shortened label ends in.
const ELLIPSIS: char = '\u{2026}';

/// The horizontal reach of everything written, in body coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Ink {
    pub min: f64,
    pub max: f64,
}

impl Ink {
    pub fn new() -> Ink {
        Ink {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }

    fn add(&mut self, left: f64, right: f64) {
        self.min = self.min.min(left);
        self.max = self.max.max(right);
    }
}

/// Where a text sits relative to its x.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Anchor {
    Start,
    Middle,
    End,
}

/// Writes texts into one group; `origin` is the group's x in body
/// coordinates.
pub(super) struct Pen<'a> {
    font: &'a Font,
    size: f64,
    origin: f64,
    ink: &'a mut Ink,
}

impl<'a> Pen<'a> {
    pub fn new(font: &'a Font, size: f64, ink: &'a mut Ink) -> Pen<'a> {
        Pen {
            font,
            size,
            origin: 0.0,
            ink,
        }
    }

    /// The pen of a group moved `dx` right.
    pub fn moved(&mut self, dx: f64) -> Pen<'_> {
        Pen {
            font: self.font,
            size: self.size,
            origin: self.origin + dx,
            ink: &mut *self.ink,
        }
    }

    pub fn width(&self, body: &str) -> f64 {
        self.font.width(body, self.size)
    }

    /// Text at (`x`, `y`), both rounded as upstream does, optionally
    /// rotated about that point. The text baseline is 6 below `y`.
    pub fn text(
        &mut self,
        body: &str,
        (x, y): (f64, f64),
        rotate: Option<f64>,
        anchor: Anchor,
    ) -> Element {
        let (x, y) = (js_round(x), js_round(y));
        let width = self.width(body);
        let (left, right) = match anchor {
            Anchor::Start => (x, x + width),
            Anchor::End => (x - width, x),
            Anchor::Middle => {
                let half = half_extent(width, self.size, rotate);
                (x - half, x + half)
            }
        };
        self.ink.add(self.origin + left, self.origin + right);
        let mut text = Element::new("text").num("y", 6.0);
        match anchor {
            Anchor::Start => text = text.attr("text-anchor", "start"),
            Anchor::End => text = text.attr("text-anchor", "end"),
            Anchor::Middle => {}
        }
        if let Some(angle) = rotate {
            text = text.attr("transform", format!("rotate({})", number(angle)));
        }
        Element::new("g")
            .attr("transform", translate(x, y))
            .child(text.text(body))
    }

    /// `body`, or its longest start plus `…`, no wider than `space`;
    /// `None` when not even `…` fits.
    pub fn fit(&self, body: &str, space: f64) -> Option<String> {
        if self.width(body) <= space {
            return Some(body.to_string());
        }
        let chars: Vec<char> = body.chars().collect();
        let shortened = |keep: usize| -> String {
            let mut text: String = chars.iter().take(keep).collect();
            text.push(ELLIPSIS);
            text
        };
        if self.width(&shortened(0)) > space {
            return None;
        }
        // The widest `keep` that fits: widths grow with `keep`.
        let (mut fits, mut too_wide) = (0, chars.len());
        while too_wide - fits > 1 {
            let middle = fits + (too_wide - fits) / 2;
            if self.width(&shortened(middle)) <= space {
                fits = middle;
            } else {
                too_wide = middle;
            }
        }
        Some(shortened(fits))
    }
}

/// Half the horizontal reach of a centred text, rotated or not.
fn half_extent(width: f64, size: f64, rotate: Option<f64>) -> f64 {
    match rotate {
        None => width / 2.0,
        Some(degrees) => {
            let radians = degrees.to_radians();
            (radians.cos().abs() * width + radians.sin().abs() * size) / 2.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pen_width(size: f64) -> (Font, f64) {
        let font = Font::dejavu_sans_mono();
        let advance = font.width("x", size);
        (font, advance)
    }

    #[test]
    fn fit_keeps_text_that_fits_and_ellipsises_the_rest() {
        let (font, advance) = pen_width(10.0);
        let mut ink = Ink::new();
        let pen = Pen::new(&font, 10.0, &mut ink);
        assert_eq!(pen.fit("abc", 3.0 * advance), Some("abc".to_string()));
        let fitted = |space: f64| pen.fit("abcdef", space * advance);
        assert_eq!(fitted(4.0).as_deref(), Some("abc\u{2026}"));
        assert_eq!(fitted(1.0).as_deref(), Some("\u{2026}"));
        assert_eq!(pen.fit("abcdef", 0.5 * advance), None);
    }

    #[test]
    fn texts_record_their_reach_from_the_group_origin() {
        let (font, advance) = pen_width(10.0);
        let mut ink = Ink::new();
        let mut pen = Pen::new(&font, 10.0, &mut ink);
        let mut moved = pen.moved(100.0);
        let _ = moved.text("ab", (10.0, 0.0), None, Anchor::Middle);
        let _ = moved.text("abcd", (-4.0, 0.0), None, Anchor::End);
        assert_eq!(ink.max, 110.0 + advance);
        assert_eq!(ink.min, 96.0 - 4.0 * advance);
    }

    #[test]
    fn a_quarter_turn_reaches_half_the_font_size() {
        assert!((half_extent(80.0, 10.0, Some(-90.0)) - 5.0).abs() < 1e-9);
    }
}
