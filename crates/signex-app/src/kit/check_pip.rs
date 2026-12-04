//! The checkbox pip a dialog table draws in its tick column: the accent
//! fill with a tick (or a dash over a mixed column) when on, an empty field
//! box with a strong hairline when off, and a greyed pip for an option that
//! cannot be changed yet. The pip only draws; a bare button around it
//! ([`super::button::bare`]) takes the press.

use iced::widget::container;
use iced::{Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, raw, text};

use crate::styles::TypeScale;
use crate::styles::tokens::{accent_fill, on_accent, resolve};

const TS: TypeScale = TypeScale::DEFAULT;

/// Edge of a pip: the body size and a pixel either side.
pub const SIDE: f32 = TS.body + 2.0;
/// Corner radius of a pip.
pub const RADIUS: f32 = 4.0;

/// What a pip shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipMark {
    /// Ticked.
    On,
    /// A header over rows that are partly ticked: a dash.
    Mixed,
    /// Not ticked: an empty box.
    Off,
}

/// The look of a pip: `fill` inside a 1 px `edge` at [`RADIUS`].
pub fn style(fill: Color, edge: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width: 1.0,
            color: edge,
            radius: RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The fill and edge of a live pip showing `mark`.
pub fn colors(tokens: &ThemeTokens, mark: PipMark) -> (Color, Color) {
    if mark == PipMark::Off {
        let r = resolve(tokens);
        (r.field, r.line_strong)
    } else {
        let accent = accent_fill(tokens);
        (accent, accent)
    }
}

/// A live pip showing `mark`.
pub fn check_pip<'a, M: 'a>(tokens: &ThemeTokens, mark: PipMark) -> Element<'a, M> {
    let glyph = match mark {
        PipMark::On => "\u{2713}",
        PipMark::Mixed => "\u{2013}",
        PipMark::Off => " ",
    };
    let (fill, edge) = colors(tokens, mark);
    // raw: a tick glyph (or a dash, or a blank), not language.
    pip(raw(glyph), on_accent(tokens), fill, edge)
}

/// A greyed pip for an option that cannot be changed yet: the sunken fill,
/// a soft hairline and a faint tick, so it never reads as live.
pub fn disabled_pip<'a, M: 'a>(tokens: &ThemeTokens, on: bool) -> Element<'a, M> {
    let r = resolve(tokens);
    let glyph = if on { "\u{2713}" } else { " " };
    // raw: a tick glyph (or a blank), not language.
    pip(raw(glyph), r.ink4, r.sunken, r.line_soft)
}

/// `glyph` in `ink` at the caption size, centred in a pip of `fill` inside
/// `edge`.
fn pip<'a, M: 'a>(glyph: Label<'a>, ink: Color, fill: Color, edge: Color) -> Element<'a, M> {
    container(text(glyph).size(TS.caption).color(ink))
        .width(Length::Fixed(SIDE))
        .height(Length::Fixed(SIDE))
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Center)
        .style(style(fill, edge))
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::root_size;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// On and mixed take the accent fill and edge, off the field box with a
    /// strong edge; every pip is the pip side square.
    #[test]
    fn a_pip_is_the_accent_when_on_and_a_field_box_when_off() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let r = resolve(&t);
            let accent = accent_fill(&t);
            assert_eq!(colors(&t, PipMark::On), (accent, accent), "{id:?}");
            assert_eq!(colors(&t, PipMark::Mixed), (accent, accent), "{id:?}");
            assert_eq!(colors(&t, PipMark::Off), (r.field, r.line_strong), "{id:?}");
            let s = style(r.field, r.line_strong)(&Theme::Dark);
            assert_eq!(s.background, Some(Background::Color(r.field)), "{id:?}");
            assert_eq!(s.border.radius, RADIUS.into(), "{id:?}");
            assert_eq!(s.border.width, 1.0, "{id:?}");
            for el in [
                check_pip::<()>(&t, PipMark::On),
                check_pip::<()>(&t, PipMark::Off),
                disabled_pip::<()>(&t, true),
            ] {
                let size = root_size(el, iced::Size::new(100.0, 100.0));
                assert!(
                    (size.width - SIDE).abs() < 0.5 && (size.height - SIDE).abs() < 0.5,
                    "{id:?} {size:?}"
                );
            }
        }
    }
}
