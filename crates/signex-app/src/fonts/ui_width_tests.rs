//! #4171: UI text is estimated in the UI font. With no family, or a blank
//! one, `signex_widgets::ui_font::estimate_ui_text_width_px` measures in
//! the UI family, so its estimate is never narrower than iced lays the
//! same text out at in the UI font, at the regular, medium and semibold
//! weights the chrome draws, at 12 px and at the largest text size, 16 px.
//! A UI family no installed font has is measured in the bundled UI face;
//! the canvas estimate keeps the bundled canvas face.

use iced::font::Weight;
use signex_types::font::{BUNDLED_DEFAULT_FAMILY, estimate_text_width_px};
use signex_widgets::ui_font::{self, estimate_ui_text_width_px};

const TEXTS: [&str; 3] = ["Changes", "Checks", "sensor-node.snxsch"];
const SIZES: [f32; 2] = [12.0, 16.0];

#[test]
fn a_ui_estimate_with_no_family_is_at_least_the_laid_out_ui_width() {
    super::measure::install_hermetic();
    for text in TEXTS {
        for size in SIZES {
            for family in [None, Some(""), Some("  ")] {
                let estimate = estimate_ui_text_width_px(text, size, family);
                for weight in [Weight::Normal, Weight::Medium, Weight::Semibold] {
                    let font = ui_font::at(weight);
                    let laid_out = crate::dock::measure::text_width_in(text, size, font);
                    assert!(
                        estimate >= laid_out,
                        "{text:?} at {size} px, family {family:?}, {weight:?}: \
                         estimate {estimate} < laid out {laid_out}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_ui_family_no_font_has_is_measured_in_the_bundled_ui_face() {
    super::measure::install_hermetic();
    for text in TEXTS {
        let missing = estimate_ui_text_width_px(text, 12.0, Some("No Such Face 9f2"));
        let bundled = estimate_ui_text_width_px(text, 12.0, Some(ui_font::DEFAULT_FAMILY));
        assert_eq!(missing, bundled, "{text:?}");
    }
}

#[test]
fn the_canvas_estimate_keeps_the_bundled_canvas_face() {
    super::measure::install_hermetic();
    for text in TEXTS {
        let canvas = estimate_text_width_px(text, 12.0, None);
        assert_eq!(
            canvas,
            estimate_text_width_px(text, 12.0, Some(BUNDLED_DEFAULT_FAMILY)),
            "{text:?}"
        );
        // A UI family named as the canvas face still measures in it.
        assert_eq!(
            canvas,
            estimate_ui_text_width_px(text, 12.0, Some(BUNDLED_DEFAULT_FAMILY)),
            "{text:?}"
        );
    }
}
