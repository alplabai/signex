//! The title-bar search field's lengths along its row at the live text
//! scale (#4153). The field is drawn with them and its minimum width is
//! their sum around the measured placeholder and key cap, so the window
//! width below which the search becomes its button follows the Text size
//! preference and its preview.

use iced::advanced::text::Shaping;

use crate::kit::metrics::{
    FIELD_BORDER, FIELD_BUTTON_GAP, FIELD_BUTTON_WIDTH, FIELD_GAP, FIELD_KEY_CAP_PAD_X,
    FIELD_PAD_END, FIELD_PAD_X, KEY_CAP_BORDER,
};
use crate::styles::{ChromeMetrics, TextScale};

/// A kit length, authored in px at the default text size, at `scale`.
const fn scaled(scale: TextScale, px_at_default: f32) -> f32 {
    scale.chrome_px(px_at_default * 11.0 / 12.0)
}

/// The search button the field collapses to (#4153): its width (it is as
/// tall as the field) and the gap to the control right of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SearchButton {
    pub w: f32,
    pub gap: f32,
}

impl SearchButton {
    /// The button at `scale`.
    pub(super) const fn at(scale: TextScale) -> Self {
        Self {
            w: scaled(scale, FIELD_BUTTON_WIDTH),
            gap: scaled(scale, FIELD_BUTTON_GAP),
        }
    }
}

/// Lengths of the search field along its row, at one text scale. A
/// container's border is drawn over its padding, so each padding counts
/// the 1 px border it sits inside; the borders stay 1 px at any scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SearchFieldMetrics {
    /// From the field's outer edge to the search icon: its border and the
    /// padding inside it.
    pub pad_left: f32,
    /// From the key cap to the field's outer edge: the padding and the
    /// field's border.
    pub pad_right: f32,
    /// Side of the search icon: as tall as title text.
    pub icon: f32,
    /// Gap between the icon, the input and the key cap.
    pub gap: f32,
    /// Size of the input's text and placeholder.
    pub input_text: f32,
    /// Size of the key cap's text.
    pub cap_text: f32,
    /// From the key cap's outer edge to its text, either side: its border
    /// and the padding inside it.
    pub cap_pad: f32,
    /// Height of the key cap, so its text line fits at any scale.
    pub cap_h: f32,
    /// Height of the field.
    pub field_h: f32,
    /// The search button the field collapses to.
    pub button: SearchButton,
}

/// The fonts the field draws its input and its key cap in.
#[derive(Debug, Clone, Copy)]
pub(super) struct SearchFieldFonts {
    pub input: iced::Font,
    pub cap: iced::Font,
}

impl SearchFieldMetrics {
    /// The field's lengths at `scale`.
    pub(super) fn at(scale: TextScale) -> Self {
        let ts = scale.type_scale;
        Self {
            pad_left: FIELD_BORDER + scaled(scale, FIELD_PAD_X),
            pad_right: scaled(scale, FIELD_PAD_END) + FIELD_BORDER,
            icon: ts.title,
            gap: scaled(scale, FIELD_GAP),
            input_text: ts.dense,
            cap_text: ts.caption,
            cap_pad: KEY_CAP_BORDER + scaled(scale, FIELD_KEY_CAP_PAD_X),
            // 18 px and the 26 px text-field height at the default base.
            cap_h: scaled(scale, 18.0),
            field_h: scaled(scale, ChromeMetrics::DEFAULT.field),
            button: SearchButton::at(scale),
        }
    }

    /// Narrowest the field is with `placeholder` whole in its input and a
    /// key cap as wide as the widest of `caps`: the borders and padding, the
    /// icon, both gaps, the placeholder and the cap with its own borders,
    /// each text rounded up to a pixel.
    pub(super) fn content_width(
        &self,
        placeholder: &str,
        caps: &[&str],
        fonts: SearchFieldFonts,
    ) -> f32 {
        let measure = |label: &str, size: f32, font: iced::Font, shaping: Shaping| {
            crate::dock::measure::text_width_shaped(label, size, font, shaping).ceil()
        };
        let cap_text = caps
            .iter()
            .map(|cap| measure(cap, self.cap_text, fonts.cap, Shaping::default()))
            .fold(0.0, f32::max);
        let cap = cap_text + 2.0 * self.cap_pad;
        // A text input shapes its placeholder with advanced shaping.
        let input = measure(placeholder, self.input_text, fonts.input, Shaping::Advanced);
        self.pad_left + self.icon + self.gap + input + self.gap + cap + self.pad_right
    }
}
