//! #3068: how a mark is placed and inked, whatever canvas draws it.

use signex_i18n::I18n;
use signex_i18n_ids::Translatable;
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;

fn ink() -> MarkInk {
    MarkInk::from_tokens(&theme_tokens(ThemeId::GraphiteDark))
}

fn input(anchor: MarkAnchor, kind: MarkKind, tone: MarkTone) -> MarkInput {
    MarkInput { anchor, kind, tone }
}

/// A camera: `offset` in px, `scale` px per mm.
fn camera(offset: (f32, f32), scale: f32) -> impl Fn(f64, f64) -> Point {
    move |x, y| Point::new(x as f32 * scale + offset.0, y as f32 * scale + offset.1)
}

#[test]
fn an_object_box_is_padded_on_the_screen_and_follows_the_camera() {
    let id = Uuid::from_u128(1);
    let marks = [input(
        MarkAnchor::Object(id),
        MarkKind::Outline,
        MarkTone::Error,
    )];
    let object_box = |found: Uuid| (found == id).then_some([1.0, 2.0, 3.0, 4.0]);
    let at = |offset, scale| place(&marks, object_box, camera(offset, scale), &ink());

    let ScreenMark::Outline { rect, ink: drawn } = at((0.0, 0.0), 10.0)[0] else {
        panic!("an outline");
    };
    assert_eq!(
        rect,
        Rectangle::new(Point::new(6.0, 16.0), Size::new(28.0, 28.0))
    );
    assert_eq!(drawn, to_iced(&theme_tokens(ThemeId::GraphiteDark).error));

    let ScreenMark::Outline { rect, .. } = at((100.0, -50.0), 20.0)[0] else {
        panic!("an outline");
    };
    assert_eq!(
        rect,
        Rectangle::new(Point::new(116.0, -14.0), Size::new(48.0, 48.0))
    );
}

#[test]
fn every_style_places_on_a_point_and_the_tones_are_the_theme_inks() {
    let at = MarkAnchor::Point {
        x_mm: 1.0,
        y_mm: 1.0,
    };
    let marks = [
        input(at, MarkKind::Outline, MarkTone::Accent),
        input(at, MarkKind::Tint, MarkTone::Info),
        input(at, MarkKind::Badge("2".into()), MarkTone::Warning),
        input(at, MarkKind::Note("check".into()), MarkTone::Error),
    ];
    let placed = place(&marks, |_| None, camera((0.0, 0.0), 5.0), &ink());
    let p = Point::new(5.0, 5.0);
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let r = resolve(&tokens);
    assert_eq!(
        placed[0],
        ScreenMark::Ring {
            at: p,
            ink: to_iced(&tokens.accent)
        }
    );
    assert_eq!(placed[1], ScreenMark::Dot { at: p, ink: r.info });
    assert!(
        matches!(&placed[2], ScreenMark::Badge { at, text, fill, .. }
            if *at == p && text == "2" && *fill == to_iced(&tokens.warning))
    );
    assert!(
        matches!(&placed[3], ScreenMark::Note { pin, text, edge, fill, .. }
            if *pin == p && text == "check" && *edge == to_iced(&tokens.error) && *fill == r.raised)
    );
}

#[test]
fn a_mark_on_an_object_the_document_lacks_is_not_drawn() {
    let marks = [input(
        MarkAnchor::Object(Uuid::from_u128(9)),
        MarkKind::Tint,
        MarkTone::Accent,
    )];
    assert!(place(&marks, |_| None, camera((0.0, 0.0), 1.0), &ink()).is_empty());
}

#[test]
fn texts_are_rendered_in_the_language_and_no_mark_is_no_layer() {
    let i18n = I18n::en_us();
    let label = Translatable::new(signex_i18n::ids::PANELS_KIND_TODO);
    let marks = [CanvasMark::new(
        MarkAnchor::Point {
            x_mm: 0.0,
            y_mm: 0.0,
        },
        MarkStyle::Badge(label.clone()),
        MarkTone::Info,
    )];
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let layer = MarkLayer::of(&marks, &i18n, &tokens).expect("a layer");
    assert_eq!(layer.inputs[0].kind, MarkKind::Badge(label.render(&*i18n)));
    assert_eq!(MarkLayer::of(std::iter::empty(), &i18n, &tokens), None);
}

/// #3401: the stand-in font mark is a dashed outline in the warning ink
/// around its object, and a ring on a point, like an outline.
#[test]
fn a_dashed_outline_is_placed_like_an_outline() {
    let id = Uuid::from_u128(2);
    let object = [input(
        MarkAnchor::Object(id),
        MarkKind::DashedOutline,
        MarkTone::Warning,
    )];
    let object_box = |found: Uuid| (found == id).then_some([1.0, 2.0, 3.0, 4.0]);
    let placed = place(&object, object_box, camera((0.0, 0.0), 10.0), &ink());
    let warn = to_iced(&theme_tokens(ThemeId::GraphiteDark).warning);
    assert_eq!(
        placed,
        vec![ScreenMark::DashedOutline {
            rect: Rectangle::new(Point::new(6.0, 16.0), Size::new(28.0, 28.0)),
            ink: warn,
        }]
    );

    let point = [input(
        MarkAnchor::Point {
            x_mm: 1.0,
            y_mm: 1.0,
        },
        MarkKind::DashedOutline,
        MarkTone::Warning,
    )];
    let placed = place(&point, |_| None, camera((0.0, 0.0), 10.0), &ink());
    assert_eq!(
        placed,
        vec![ScreenMark::Ring {
            at: Point::new(10.0, 10.0),
            ink: warn,
        }]
    );
}

/// #4039: a success mark is drawn in the theme's success ink and its soft
/// fill, in the light and the dark theme, apart from every other tone.
#[test]
fn a_success_mark_takes_the_success_inks_in_both_themes() {
    assert_eq!(MarkTone::default(), MarkTone::Accent, "the default stays");
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let ink = MarkInk::from_tokens(&tokens);
        let success = (to_iced(&tokens.success), resolve(&tokens).ok_soft);
        assert_eq!(ink.of(MarkTone::Success), success, "{id:?}");
        for other in [
            MarkTone::Accent,
            MarkTone::Info,
            MarkTone::Warning,
            MarkTone::Error,
        ] {
            assert_ne!(ink.of(other).0, success.0, "{id:?}: {other:?}");
        }
        let at = MarkAnchor::Point {
            x_mm: 1.0,
            y_mm: 1.0,
        };
        let marks = [input(at, MarkKind::Outline, MarkTone::Success)];
        let placed = place(&marks, |_| None, camera((0.0, 0.0), 10.0), &ink);
        assert_eq!(
            placed,
            vec![ScreenMark::Ring {
                at: Point::new(10.0, 10.0),
                ink: success.0,
            }],
            "{id:?}"
        );
    }
}
