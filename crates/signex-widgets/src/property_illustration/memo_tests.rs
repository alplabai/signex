use iced::{Point, Size};
use signex_types::theme::{ThemeId, theme_tokens};

use super::super::callout_layout::fitted_height;
use super::super::*;
use super::{DrawKey, Memo};

const W: FieldId = FieldId::new("w");

/// A drawing with one labelled part linked to `W`.
fn drawing(label: &'static str) -> Illustration {
    let text = TextLabel {
        at: Point::new(20.0, 20.0),
        text: crate::label::raw(label),
        anchor: Anchor::default(),
        role: TextRole::Caption,
    };
    Illustration::new(100.0, 60.0).part(Part::label(text, Ink::Secondary).linked(W))
}

fn key(illustration: Illustration, hover: IllustrationHover, size: Size) -> DrawKey {
    DrawKey {
        illustration,
        hover,
        palette: Palette::from_tokens(&theme_tokens(ThemeId::DEFAULT)),
        metrics: Metrics::new(10.0),
        size,
    }
}

/// The height kept is the one worked out for these very inputs.
#[test]
fn the_height_is_kept_for_the_same_inputs_only() {
    let memo = Memo::default();
    let metrics = Metrics::new(10.0);
    let (a, b) = (drawing("Width"), drawing("A much longer label here"));
    for (illustration, width) in [
        (&a, 300.0),
        (&a, 300.0),
        (&a, 80.0),
        (&b, 80.0),
        (&a, 300.0),
    ] {
        assert_eq!(
            memo.fitted_height(illustration, width, &metrics),
            fitted_height(illustration, width, &metrics),
            "{width}"
        );
    }
    let larger = Metrics::new(20.0);
    assert_eq!(
        memo.fitted_height(&a, 300.0, &larger),
        fitted_height(&a, 300.0, &larger)
    );
}

/// The drawing is drawn again whenever anything it shows changes, and only
/// then: the same frame twice keeps it.
#[test]
fn the_drawing_is_forgotten_whenever_what_it_shows_changes() {
    let memo = Memo::default();
    let size = Size::new(240.0, 120.0);
    let none = IllustrationHover::default();
    let mut lit = IllustrationHover::default();
    lit.update(IllustrationMsg::FieldHovered(W));
    assert!(
        memo.keep_if_same(key(drawing("Width"), none.clone(), size)),
        "first frame"
    );
    assert!(
        !memo.keep_if_same(key(drawing("Width"), none.clone(), size)),
        "same frame"
    );
    assert!(
        memo.keep_if_same(key(drawing("Width"), lit.clone(), size)),
        "a hovered field"
    );
    assert!(
        memo.keep_if_same(key(drawing("Width"), none.clone(), size)),
        "hover gone"
    );
    assert!(
        memo.keep_if_same(key(drawing("Height"), none.clone(), size)),
        "another label"
    );
    let wider = Size::new(300.0, 120.0);
    assert!(
        memo.keep_if_same(key(drawing("Height"), none.clone(), wider)),
        "another size"
    );
    let mut dark = key(drawing("Height"), none, wider);
    dark.palette = Palette::from_tokens(&theme_tokens(ThemeId::GraphiteDark));
    assert!(memo.keep_if_same(dark), "another theme");
}
