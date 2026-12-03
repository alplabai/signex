//! A kit button with a 12 px leading glyph and a label (mockup `.btn` with
//! `svg.i`): the glyph is tinted with the label's ink, so the face reads the
//! same hovered, pressed or disabled.

use iced::widget::{Row, button, svg};
use iced::{Alignment, Color, Element, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::button as look;
use super::metrics::{BUTTON_GAP, BUTTON_GLYPH};
use crate::styles::tokens::resolve;
use crate::styles::{TypeScale, ti, tinted_glyph};

const TS: TypeScale = TypeScale::DEFAULT;

/// Which kit button look and size the face is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphButtonKind {
    /// `.btn`: field fill, border, 26 px.
    Regular,
    /// `.btn.sm`: field fill, border, 22 px.
    Small,
    /// `.btn.primary`: the primary fill, 26 px.
    Primary,
    /// `.btn.ghost` accent text, 26 px, no border.
    Link,
}

/// The ink of the face: the primary ink on a primary button, the accent text
/// on a link, the body ink otherwise; the faded ink when `live` is false.
fn ink(tokens: &ThemeTokens, kind: GlyphButtonKind, live: bool) -> Color {
    let r = resolve(tokens);
    match (live, kind) {
        (_, GlyphButtonKind::Primary) => r.primary_ink,
        (false, _) => r.ink4,
        (true, GlyphButtonKind::Link) => r.accent_text,
        (true, _) => ti(tokens.text),
    }
}

/// A button of `kind` with `glyph` (if any) before `label`. Without
/// `on_press` it is disabled.
pub fn glyph_button<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    kind: GlyphButtonKind,
    glyph: Option<svg::Handle>,
    label: impl Into<Label<'a>>,
    on_press: Option<M>,
) -> Element<'a, M> {
    let ink = ink(tokens, kind, on_press.is_some());
    let mut face = Row::<Element<'a, M>>::new()
        .spacing(BUTTON_GAP)
        .align_y(Alignment::Center);
    if let Some(glyph) = glyph {
        face = face.push(tinted_glyph(glyph, BUTTON_GLYPH, ink));
    }
    face = face.push(text(label).size(TS.body).color(ink).boxed());
    let size = look::size(kind == GlyphButtonKind::Small);
    let base = button(face).height(size.height).padding(size.padding);
    let base = match kind {
        GlyphButtonKind::Regular => base.style(look::secondary(tokens)),
        GlyphButtonKind::Small => base.style(look::small(tokens)),
        GlyphButtonKind::Primary => base.style(look::primary(tokens)),
        GlyphButtonKind::Link => base.style(look::link(tokens)),
    };
    base.on_press_maybe(on_press).boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::root_size;
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// A glyph does not change the button's height: 26 px regular and
    /// primary, 22 px small, in both Graphite themes.
    #[test]
    fn a_glyph_keeps_the_kit_height() {
        let glyph = svg::Handle::from_memory(
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"/>"#.as_slice(),
        );
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            for (kind, height) in [
                (GlyphButtonKind::Regular, 26.0),
                (GlyphButtonKind::Primary, 26.0),
                (GlyphButtonKind::Link, 26.0),
                (GlyphButtonKind::Small, 22.0),
            ] {
                for icon in [None, Some(glyph.clone())] {
                    let b = glyph_button(&t, kind, icon, UserText::new("Run"), Some(()));
                    let size = root_size(b, iced::Size::new(300.0, 100.0));
                    assert!(
                        (size.height - height).abs() < 0.5,
                        "{id:?} {kind:?} {size:?}"
                    );
                }
            }
        }
    }
}
