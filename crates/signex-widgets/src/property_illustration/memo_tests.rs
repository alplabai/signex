use iced::{Point, Size};
use signex_types::theme::{ThemeId, theme_tokens};

use super::super::callout_layout::fitted_height;
use super::super::*;
use super::{DrawInputs, Memo};

const W: FieldId = FieldId::new("w");

/// `notes` notes that all want the middle of a drawing four captions tall,
/// as the callout layout's own test builds it (#3346): the fewer fit in a
/// row, the taller it grows, so the height follows the width, the number
/// of labels and the text size.
fn crowded(notes: usize) -> Illustration {
    (0..notes).fold(
        Illustration::new(200.0, 20.0).height_em(4.0),
        |drawing, i| {
            drawing.part(Part::label(
                TextLabel {
                    at: Point::new(100.0, 10.0),
                    text: signex_i18n::UserText::new(format!("Note {i:02} mm")).into(),
                    anchor: Anchor::Middle,
                    role: TextRole::Note,
                },
                Ink::Faint,
            ))
        },
    )
}

/// A drawing with one labelled part linked to `W`.
fn drawing(label: &'static str) -> Illustration {
    let text = TextLabel {
        at: Point::new(20.0, 20.0),
        text: signex_i18n::UserText::new(label).into(),
        anchor: Anchor::default(),
        role: TextRole::Caption,
    };
    Illustration::new(100.0, 60.0).part(Part::label(text, Ink::Secondary).linked(W))
}

/// The drawing as `illustration`, `hover` and `size` show it, in `theme`.
fn shown(
    memo: &Memo,
    illustration: &Illustration,
    hover: &IllustrationHover,
    size: Size,
    theme: ThemeId,
) -> bool {
    memo.keep_if_same(DrawInputs {
        illustration,
        hover,
        palette: Palette::from_tokens(&theme_tokens(theme)),
        metrics: Metrics::new(10.0),
        size,
    })
}

/// The height kept is the one worked out for these very inputs; each input
/// is changed alone, to a value whose fresh height differs.
#[test]
fn the_height_is_kept_for_the_same_inputs_only() {
    let memo = Memo::default();
    let metrics = Metrics::new(10.0);
    let (long, short) = (crowded(10), crowded(3));
    let (wide, narrow) = (600.0, 120.0);
    assert_ne!(
        fitted_height(&long, wide, &metrics),
        fitted_height(&long, narrow, &metrics),
        "the widths must give different heights"
    );
    assert_ne!(
        fitted_height(&long, narrow, &metrics),
        fitted_height(&short, narrow, &metrics),
        "the labels must give different heights"
    );
    let larger = Metrics::new(20.0);
    assert_ne!(
        fitted_height(&long, wide, &metrics),
        fitted_height(&long, wide, &larger),
        "the text sizes must give different heights"
    );
    for (illustration, width, metrics) in [
        (&long, wide, &metrics),
        (&long, wide, &metrics),
        (&long, narrow, &metrics),
        (&short, narrow, &metrics),
        (&long, wide, &larger),
        (&long, wide, &metrics),
    ] {
        assert_eq!(
            memo.fitted_height(illustration, width, metrics),
            fitted_height(illustration, width, metrics),
            "{width}"
        );
    }
}

/// The drawing is drawn again whenever anything it shows changes, and only
/// then: the same frame twice keeps it.
#[test]
fn the_drawing_is_forgotten_whenever_what_it_shows_changes() {
    let memo = Memo::default();
    let (size, wider) = (Size::new(240.0, 120.0), Size::new(300.0, 120.0));
    let (width, height) = (drawing("Width"), drawing("Height"));
    let none = IllustrationHover::default();
    let mut lit = IllustrationHover::default();
    lit.update(IllustrationMsg::FieldHovered(W));
    let light = ThemeId::GraphiteLight;
    assert!(shown(&memo, &width, &none, size, light), "first frame");
    assert!(!shown(&memo, &width, &none, size, light), "same frame");
    assert!(shown(&memo, &width, &lit, size, light), "a hovered field");
    assert!(shown(&memo, &width, &none, size, light), "hover gone");
    assert!(shown(&memo, &height, &none, size, light), "another label");
    assert!(shown(&memo, &height, &none, wider, light), "another size");
    let dark = ThemeId::GraphiteDark;
    assert!(shown(&memo, &height, &none, wider, dark), "another theme");
    assert!(!shown(&memo, &height, &none, wider, dark), "the same again");
}
