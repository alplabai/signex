//! #3068: how a mark is placed and inked, whatever canvas draws it.

use signex_i18n::I18n;
use signex_i18n_ids::Translatable;
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;

/// The inks at the default text size, as a canvas layer sets them.
fn ink() -> MarkInk {
    MarkInk::from_tokens(&theme_tokens(ThemeId::GraphiteDark)).at_scale(TextScale::DEFAULT)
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
    let scale = TextScale::DEFAULT;
    let layer = MarkLayer::of(&marks, &i18n, &tokens, scale).expect("a layer");
    assert_eq!(layer.inputs[0].kind, MarkKind::Badge(label.render(&*i18n)));
    assert_eq!(
        MarkLayer::of(std::iter::empty(), &i18n, &tokens, scale),
        None
    );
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

fn ghost_at(min_x_mm: f64, min_y_mm: f64, max_x_mm: f64, max_y_mm: f64) -> MarkAnchor {
    MarkAnchor::Ghost {
        min_x_mm,
        min_y_mm,
        max_x_mm,
        max_y_mm,
    }
}

/// #3896: a ghost mark is drawn at the removed object's last outline, with
/// no object to look up, and as a ghost, never as a live object's outline
/// or tint; a badge on it sits at the box's top right.
#[test]
fn a_ghost_draws_at_its_last_outline_apart_from_a_live_mark() {
    let gone = ghost_at(1.0, 2.0, 3.0, 4.0);
    let marks = [
        input(gone, MarkKind::Outline, MarkTone::Error),
        input(gone, MarkKind::Tint, MarkTone::Error),
        input(gone, MarkKind::Badge("removed".into()), MarkTone::Error),
    ];
    let no_object = |_: Uuid| -> Option<WorldBox> { None };
    let placed = place(&marks, no_object, camera((0.0, 0.0), 10.0), &ink());

    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let rect = Rectangle::new(Point::new(6.0, 16.0), Size::new(28.0, 28.0));
    let ghost = ScreenMark::Ghost {
        rect,
        edge: to_iced(&tokens.error),
        wash: resolve(&tokens).err_soft,
    };
    assert_eq!(placed.len(), 3, "{placed:?}");
    assert_eq!(placed[0], ghost, "an outline on a ghost is the ghost");
    assert_eq!(placed[1], ghost, "a tint on a ghost is the ghost");
    assert!(
        matches!(&placed[2], ScreenMark::Badge { at, text, .. }
            if *at == Point::new(34.0, 16.0) && text == "removed"),
        "{:?}",
        placed[2]
    );

    let live_id = Uuid::from_u128(7);
    let live = [input(
        MarkAnchor::Object(live_id),
        MarkKind::Outline,
        MarkTone::Error,
    )];
    let live_box = |id: Uuid| (id == live_id).then_some([1.0, 2.0, 3.0, 4.0]);
    let drawn = place(&live, live_box, camera((0.0, 0.0), 10.0), &ink());
    assert_eq!(
        drawn,
        vec![ScreenMark::Outline {
            rect,
            ink: to_iced(&tokens.error),
        }],
        "the same box on a live object stays an outline"
    );
}

/// #3896: a ghost follows the camera like any mark, and one with a
/// non-finite corner is not drawn.
#[test]
fn a_ghost_follows_the_camera_and_a_non_finite_one_is_not_drawn() {
    let marks = [input(
        ghost_at(3.0, 4.0, 1.0, 2.0),
        MarkKind::Outline,
        MarkTone::Accent,
    )];
    let placed = place(&marks, |_| None, camera((100.0, -50.0), 20.0), &ink());
    let [ScreenMark::Ghost { rect, .. }] = placed.as_slice() else {
        panic!("one ghost, got {placed:?}");
    };
    assert_eq!(
        *rect,
        Rectangle::new(Point::new(116.0, -14.0), Size::new(48.0, 48.0)),
        "corners given in any order frame the same box"
    );

    for bad in [f64::NAN, f64::INFINITY] {
        let marks = [input(
            ghost_at(bad, 0.0, 1.0, 1.0),
            MarkKind::Outline,
            MarkTone::Accent,
        )];
        let placed = place(&marks, |_| None, camera((0.0, 0.0), 10.0), &ink());
        assert!(placed.is_empty(), "{bad}: {placed:?}");
    }
}

/// #4150: a group mark frames its object's group box (the object with its
/// texts); an outline on the same object keeps the object's own box.
#[test]
fn a_group_mark_frames_the_group_box_and_an_outline_the_object_box() {
    let id = Uuid::from_u128(4);
    let marks = [
        input(MarkAnchor::Object(id), MarkKind::Group, MarkTone::Info),
        input(MarkAnchor::Object(id), MarkKind::Outline, MarkTone::Info),
    ];
    let object_box = |found: Uuid| (found == id).then_some([1.0, 2.0, 3.0, 4.0]);
    let group_box = |found: Uuid| (found == id).then_some([0.0, 1.0, 5.0, 6.0]);
    let ink = ink();
    let pad = GroupLook::at(TextScale::DEFAULT).pad;
    let placed = place_with_group_boxes(
        &marks,
        object_box,
        group_box,
        camera((0.0, 0.0), 10.0),
        &ink,
    );
    let [
        ScreenMark::Group { rect: group, .. },
        ScreenMark::Outline { rect: outline, .. },
    ] = placed.as_slice()
    else {
        panic!("a group and an outline: {placed:?}");
    };
    assert_eq!(
        *group,
        Rectangle::new(
            Point::new(-pad, 10.0 - pad),
            Size::new(50.0 + 2.0 * pad, 50.0 + 2.0 * pad)
        ),
        "the group box grown by the group's pad"
    );
    assert_eq!(
        *outline,
        Rectangle::new(Point::new(6.0, 16.0), Size::new(28.0, 28.0)),
        "the object's own box grown by an outline's pad"
    );
}

/// #4150: an extension's group mark is the object's box padded past its
/// bounds, in the tone's strong ink, following the camera; on a point it is
/// a ring, as an outline.
#[test]
fn a_group_mark_is_a_padded_box_around_its_object() {
    let i18n = I18n::en_us();
    let id = Uuid::from_u128(3);
    let mark = CanvasMark::new(MarkAnchor::Object(id), MarkStyle::Group, MarkTone::Info);
    let marks = inputs([&mark], &i18n);
    assert_eq!(
        marks[0].kind,
        MarkKind::Group,
        "the style reaches the canvas"
    );

    let object_box = |found: Uuid| (found == id).then_some([1.0, 2.0, 3.0, 4.0]);
    let info = ink().of(MarkTone::Info).0;
    let look = GroupLook::at(TextScale::DEFAULT);
    let (pad, radius) = (look.pad, look.radius);
    let placed = place(&marks, object_box, camera((0.0, 0.0), 10.0), &ink());
    assert_eq!(
        placed,
        vec![ScreenMark::Group {
            rect: Rectangle::new(
                Point::new(10.0 - pad, 20.0 - pad),
                Size::new(20.0 + 2.0 * pad, 20.0 + 2.0 * pad)
            ),
            ink: info,
            radius,
        }],
        "the object's 20 px box grown by the group's pad on every side"
    );
    let moved = place(&marks, object_box, camera((100.0, -50.0), 20.0), &ink());
    assert_eq!(
        moved,
        vec![ScreenMark::Group {
            rect: Rectangle::new(
                Point::new(120.0 - pad, -10.0 - pad),
                Size::new(40.0 + 2.0 * pad, 40.0 + 2.0 * pad)
            ),
            ink: info,
            radius,
        }]
    );

    let point = [input(
        MarkAnchor::Point {
            x_mm: 1.0,
            y_mm: 1.0,
        },
        MarkKind::Group,
        MarkTone::Info,
    )];
    let placed = place(&point, |_| None, camera((0.0, 0.0), 10.0), &ink());
    assert_eq!(
        placed,
        vec![ScreenMark::Ring {
            at: Point::new(10.0, 10.0),
            ink: info,
        }]
    );
}

/// #4150: a group leaves room for its object's designator and value (about
/// 16 to 20 px at the default text size, far past an outline's pad) and has
/// rounded corners of about 8 px; both grow with the text size.
#[test]
fn a_group_box_is_roomy_and_rounded_and_grows_with_the_text() {
    let look = GroupLook::at(TextScale::DEFAULT);
    assert!((16.0..=20.0).contains(&look.pad), "pad {}", look.pad);
    assert!(look.pad > 3.0 * PAD_PX, "past an outline's pad");
    assert!((look.radius - 8.0).abs() < 1e-4, "radius {}", look.radius);
    let large = GroupLook::at(TextScale::from_base(16.0));
    assert!(large.pad > look.pad && large.radius > look.radius);

    // The live text size reaches a layer's group box.
    let ink = ink().at_scale(TextScale::from_base(16.0));
    let id = Uuid::from_u128(5);
    let marks = [input(
        MarkAnchor::Object(id),
        MarkKind::Group,
        MarkTone::Info,
    )];
    let object_box = |found: Uuid| (found == id).then_some([0.0, 0.0, 1.0, 1.0]);
    let placed = place(&marks, object_box, camera((0.0, 0.0), 10.0), &ink);
    let ScreenMark::Group { rect, radius, .. } = placed[0] else {
        panic!("a group: {placed:?}");
    };
    assert!((rect.x + large.pad).abs() < 1e-4, "{rect:?}");
    assert_eq!(radius, large.radius);

    // An extension's layer takes the scale it is built at.
    let i18n = I18n::en_us();
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let mark = CanvasMark::new(MarkAnchor::Object(id), MarkStyle::Group, MarkTone::Info);
    let layer = MarkLayer::of([&mark], &i18n, &tokens, TextScale::from_base(16.0));
    assert_eq!(layer.expect("a layer").ink.group, large);
}

/// #4150: a group's wash is the ink at about 9 %, fainter than a tint and a
/// ghost's wash, and its line is 1 px in a 4 / 3 dash, finer than the 5 / 3
/// the other dashed marks keep.
#[test]
fn a_group_is_a_faint_wash_inside_a_thin_dashed_line() {
    let info = ink().of(MarkTone::Info).0;
    let wash = group_wash(info);
    assert_eq!((wash.r, wash.g, wash.b), (info.r, info.g, info.b));
    assert!((wash.a - 0.09).abs() < 1e-6, "about 9 %: {}", wash.a);
    assert!(wash.a < GHOST_WASH_ALPHA.min(TINT_ALPHA));

    let line = group_line(info);
    assert_eq!(line.width, 1.0, "a 1 px line");
    assert_eq!(line.line_dash.segments, [4.0, 3.0].as_slice());
    let outline = dashed(info, OUTLINE_PX);
    assert_eq!(outline.line_dash.segments, [5.0, 3.0].as_slice());
}

/// The solid vertex colours `paint` records on a bare wgpu frame.
fn painted(
    paint: impl FnOnce(&mut canvas::Frame<crate::canvas::grid_order_tests::MeshOnly>),
) -> Vec<[f32; 4]> {
    use crate::canvas::grid_order_tests::MeshOnly;
    use iced::advanced::graphics::Mesh;
    let mut frame = canvas::Frame::<MeshOnly>::new(&MeshOnly, Size::new(200.0, 200.0));
    paint(&mut frame);
    let iced_wgpu::Geometry::Live { sections } = frame.into_geometry() else {
        panic!("a fresh frame is live geometry");
    };
    sections
        .iter()
        .flat_map(|s| s.meshes.iter())
        .filter_map(|mesh| match mesh {
            Mesh::Solid { buffers, .. } => Some(buffers.vertices.iter()),
            Mesh::Gradient { .. } => None,
        })
        .flatten()
        .map(|v| v.color.components())
        .collect()
}

fn packed(c: Color) -> [f32; 4] {
    iced::advanced::graphics::color::pack(c).components()
}

/// #4150: what a group draws is the 9 % wash and a dashed line of the ink:
/// many dash segments, not the one ring a solid line is.
#[test]
fn a_drawn_group_records_the_faint_wash_and_a_dashed_line() {
    let info = ink().of(MarkTone::Info).0;
    let rect = Rectangle::new(Point::new(20.0, 20.0), Size::new(120.0, 80.0));
    let group = painted(|frame| draw_group(frame, rect, info, 8.0));
    let wash = Color { a: 0.09, ..info };
    assert!(group.contains(&packed(wash)), "the 9 % wash is drawn");
    let line: Vec<_> = group.iter().filter(|c| **c == packed(info)).collect();
    let solid = painted(|frame| {
        let path = Path::rectangle(rect.position(), rect.size());
        frame.stroke(&path, Stroke::default().with_color(info).with_width(1.0));
    });
    assert!(
        line.len() > solid.len() + 40,
        "dash segments are many strokes: {} vertices against {} for a solid line",
        line.len(),
        solid.len()
    );
}

/// #4150: a group's wash and line follow rounded corners: a square box
/// fills with its four corners, a rounded one with many more.
#[test]
fn a_drawn_group_has_rounded_corners() {
    let info = ink().of(MarkTone::Info).0;
    let rect = Rectangle::new(Point::new(20.0, 20.0), Size::new(120.0, 80.0));
    let wash = packed(group_wash(info));
    let washed = |radius: f32| {
        painted(|frame| draw_group(frame, rect, info, radius))
            .into_iter()
            .filter(|c| *c == wash)
            .count()
    };
    let square = painted(|frame| {
        frame.fill(
            &Path::rectangle(rect.position(), rect.size()),
            group_wash(info),
        );
    })
    .len();
    let rounded = washed(GroupLook::at(TextScale::DEFAULT).radius);
    assert!(
        rounded > square + 8,
        "a rounded wash: {rounded} vertices against {square} for a square box"
    );
}
