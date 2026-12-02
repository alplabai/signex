//! The lock glyph of the edit-lock surfaces: the Library Browser's row mark and
//! the Component editor's read-only banner (#3437, mockup row 219).

use iced::widget::svg;
use iced::{Color, Theme};

const LOCK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><rect x="3.5" y="7" width="9" height="6.5" rx="1.5" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M5.5 7V5a2.5 2.5 0 015 0v2" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>"#;

/// A lock `side` px square, drawn in `ink`.
pub(crate) fn lock_glyph(side: f32, ink: Color) -> svg::Svg<'static> {
    svg(crate::icons::static_glyph(LOCK))
        .width(side)
        .height(side)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..Default::default()
        })
}
