//! The icon of each annotation kind (mockup row 165, #3398): one glyph per
//! kind from `assets/icons/annotations/`, drawn on the kind's colour box in
//! the list rows, the kind chips and the badge hover card lines. A Hazard
//! box is safety yellow with a dark glyph and a dark edge.

use iced::widget::{container, svg};
use iced::{Background, Border, Color, Element, Theme, Widget as _};
use signex_notebook::AnnotationKind;
use signex_types::theme::ThemeTokens;
use signex_widgets::chips::IconBox;
use signex_widgets::theme_ext::{
    annotation_kind_colour, annotation_kind_edge, annotation_kind_glyph_colour,
};

use super::tone;

const NOTE: &[u8] = include_bytes!("../../../assets/icons/annotations/note.svg");
const CALCULATION: &[u8] = include_bytes!("../../../assets/icons/annotations/calculation.svg");
const MEASUREMENT: &[u8] = include_bytes!("../../../assets/icons/annotations/measurement.svg");
const ISSUE: &[u8] = include_bytes!("../../../assets/icons/annotations/issue.svg");
const DECISION: &[u8] = include_bytes!("../../../assets/icons/annotations/decision.svg");
const BUG: &[u8] = include_bytes!("../../../assets/icons/annotations/bug.svg");
const HAZARD: &[u8] = include_bytes!("../../../assets/icons/annotations/hazard.svg");
const WARNING: &[u8] = include_bytes!("../../../assets/icons/annotations/warning.svg");

/// The SVG of `kind`'s glyph, drawn in `currentColor`.
pub(crate) fn kind_glyph(kind: AnnotationKind) -> &'static [u8] {
    match kind {
        AnnotationKind::Note => NOTE,
        AnnotationKind::Calculation => CALCULATION,
        AnnotationKind::Measurement => MEASUREMENT,
        AnnotationKind::Issue => ISSUE,
        AnnotationKind::Decision => DECISION,
        AnnotationKind::Bug => BUG,
        AnnotationKind::Hazard => HAZARD,
        AnnotationKind::Warning => WARNING,
    }
}

/// The colours of `kind`'s icon box: its fill, the glyph's ink and its
/// edge (a Hazard's only).
pub(crate) fn kind_icon_box(kind: AnnotationKind, tokens: &ThemeTokens) -> IconBox {
    IconBox {
        fill: annotation_kind_colour(tone(kind), tokens),
        ink: annotation_kind_glyph_colour(tone(kind), tokens),
        edge: annotation_kind_edge(tone(kind), tokens),
    }
}

/// `kind`'s glyph alone, `size` square, in `ink`.
pub(crate) fn kind_glyph_mark<'a, M: 'a>(
    kind: AnnotationKind,
    size: f32,
    ink: Color,
) -> Element<'a, M> {
    svg(crate::icons::static_glyph(kind_glyph(kind)))
        .width(size)
        .height(size)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..svg::Style::default()
        })
        .boxed()
}

/// `kind`'s glyph, `glyph` square, centred on its colour box, `side`
/// square with a `radius` corner.
pub(crate) fn kind_box<'a, M: 'a>(
    kind: AnnotationKind,
    tokens: &ThemeTokens,
    side: f32,
    glyph: f32,
    radius: f32,
) -> Element<'a, M> {
    let icon = kind_icon_box(kind, tokens);
    container(kind_glyph_mark(kind, glyph, icon.ink))
        .center(side)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(icon.fill)),
            border: Border {
                radius: radius.into(),
                width: if icon.edge.is_some() { 1.0 } else { 0.0 },
                color: icon.edge.unwrap_or(Color::TRANSPARENT),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};
    use signex_widgets::theme_ext::annotation_hazard_ink;

    #[test]
    fn every_kind_has_its_own_glyph_drawn_in_the_current_colour() {
        let mut seen: Vec<&[u8]> = Vec::new();
        for kind in AnnotationKind::ALL {
            let glyph = kind_glyph(kind);
            let text = std::str::from_utf8(glyph).expect("an SVG");
            assert!(text.starts_with("<svg"), "{kind:?}");
            assert!(text.contains("currentColor"), "{kind:?} takes its ink");
            assert!(!seen.contains(&glyph), "{kind:?} has a glyph of its own");
            seen.push(glyph);
        }
    }

    #[test]
    fn a_hazard_box_is_yellow_with_a_dark_glyph_and_edge() {
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(theme);
            let hazard = kind_icon_box(AnnotationKind::Hazard, &tokens);
            assert_eq!(hazard.ink, annotation_hazard_ink(&tokens));
            assert_eq!(hazard.edge, Some(hazard.ink));
            let issue = kind_icon_box(AnnotationKind::Issue, &tokens);
            assert_ne!(hazard.fill, issue.fill, "{theme:?}");
            assert_eq!(issue.edge, None);
        }
    }

    /// The card lines, rows and chips draw a kind's glyph on its box, never
    /// in the box colour itself: a bare safety-yellow Hazard glyph would
    /// not read on a light card.
    #[test]
    fn no_glyph_is_drawn_in_its_own_box_colour() {
        for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(theme);
            for kind in AnnotationKind::ALL {
                let icon = kind_icon_box(kind, &tokens);
                assert_ne!(icon.ink, icon.fill, "{theme:?} {kind:?}");
            }
            let hazard = kind_icon_box(AnnotationKind::Hazard, &tokens);
            let yellow = annotation_kind_colour(tone(AnnotationKind::Hazard), &tokens);
            assert_ne!(hazard.ink, yellow, "{theme:?}: the Hazard glyph is dark");
        }
    }
}
