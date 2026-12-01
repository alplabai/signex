//! #3393 — the seven not-fitted styles: what each draws, their tokens on
//! disk, and the outline and badge geometry on the body box.

use super::*;
use crate::schematic::{FillType, Graphic, LibGraphic};

fn rect_lib() -> LibSymbol {
    let mut lib: LibSymbol = serde_json::from_value(serde_json::json!({ "id": "L:R" })).unwrap();
    lib.graphics = vec![LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 4.0),
            width: 0.25,
            fill: FillType::None,
        },
        authored_fill: None,
    }];
    lib
}

fn at_100() -> Symbol {
    Symbol {
        position: Point::new(100.0, 100.0),
        ..Symbol::default()
    }
}

#[test]
fn grey_and_cross_is_the_default_and_draws_as_before() {
    let style = NotFittedStyle::default();
    assert_eq!(style, NotFittedStyle::GreyCross);
    assert!(style.draws_body() && style.draws_designator());
    assert!(style.greys() && style.crosses());
    assert!(!style.outlines());
    assert_eq!(style.badge(), None);
}

#[test]
fn each_style_draws_what_its_card_shows() {
    use NotFittedStyle::*;
    let drawn = |s: NotFittedStyle| {
        (
            s.draws_body(),
            s.draws_designator(),
            s.greys(),
            s.crosses(),
            s.outlines(),
            s.badge(),
        )
    };
    assert_eq!(drawn(Hidden), (false, false, false, false, false, None));
    assert_eq!(drawn(Greyed), (true, true, true, false, false, None));
    assert_eq!(drawn(Cross), (true, true, false, true, false, None));
    assert_eq!(drawn(Outline), (false, true, false, false, true, None));
    assert_eq!(
        drawn(Marked),
        (
            true,
            true,
            false,
            false,
            false,
            Some(NotFittedBadge::NotFitted)
        )
    );
    assert_eq!(
        drawn(Delta),
        (true, true, false, false, false, Some(NotFittedBadge::Delta))
    );
    assert_eq!(NotFittedBadge::NotFitted.text(), "NF");
    assert_eq!(NotFittedBadge::Delta.text(), "Δ");
}

#[test]
fn the_tokens_on_disk_are_snake_case_and_round_trip() {
    let tokens: Vec<String> = NotFittedStyle::ALL
        .iter()
        .map(|s| {
            serde_json::to_value(s)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(
        tokens,
        [
            "hidden",
            "greyed",
            "cross",
            "grey_cross",
            "outline",
            "marked",
            "delta"
        ]
    );
    for style in NotFittedStyle::ALL {
        let back: NotFittedStyle =
            serde_json::from_value(serde_json::to_value(style).unwrap()).unwrap();
        assert_eq!(back, style);
    }
}

#[test]
fn the_outline_and_the_badge_sit_on_the_body_box() {
    let lib = rect_lib();
    let sym = at_100();
    // Y-up library y 0..4 is world y 96..100 (Y-down), as the cross reads it.
    let edges = not_fitted_outline(&lib, &sym).expect("a body");
    assert_eq!(edges[0], (Point::new(100.0, 96.0), Point::new(110.0, 96.0)));
    assert_eq!(
        edges[2],
        (Point::new(110.0, 100.0), Point::new(100.0, 100.0))
    );
    assert_eq!(
        not_fitted_badge_anchor(&lib, &sym),
        Some(Point::new(110.0, 96.0)),
        "the top right corner"
    );
    let empty: LibSymbol = serde_json::from_value(serde_json::json!({ "id": "L:E" })).unwrap();
    assert_eq!(not_fitted_outline(&empty, &sym), None);
    assert_eq!(not_fitted_badge_anchor(&empty, &sym), None);
}
