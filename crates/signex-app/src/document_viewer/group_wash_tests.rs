//! #4189: a review group's wash lies under the drawing and its dashed line
//! over it, and the groups of one ink whose boxes meet are one area. Drawn
//! on the software renderer and read back, so no adapter is needed. The
//! editor canvas's twins (`canvas::ext_marks::group_wash_tests`) share the
//! fixtures and probes below.

use iced::widget::canvas;
use iced::{Color, Length, Point, Rectangle, Renderer, Size, Theme, Widget as _, mouse};
use signex_types::schematic::{
    FillType, Graphic, LibGraphic, LibSymbol, Point as SchPoint, SchematicSheet, Symbol,
};
use signex_types::theme::{ThemeId, canvas_colors};
use uuid::Uuid;

use super::program::{DocumentViewer, ViewCamera};
use super::style::{HighlightMark, HighlightStyle, highlight_marks, paint_highlights};
use super::{ViewedDocument, ViewerState, highlight_boxes, view};
use crate::canvas::WheelMode;
use crate::layout_probe::{pixel_at, software_pixels};

/// The picture's size, px.
pub(crate) const VIEW: Size = Size {
    width: 400.0,
    height: 300.0,
};
const WIDTH: u32 = VIEW.width as u32;
const RED: Color = Color::from_rgb(1.0, 0.0, 0.0);
const BLUE: Color = Color::from_rgb(0.0, 0.0, 1.0);
pub(crate) const WHITE_PX: [u8; 4] = [255, 255, 255, 255];

/// The small part, drawn over the big one: its body at x 45..55, y 47..53
/// mm, filled.
pub(crate) const SMALL: u128 = 2;

/// A library part named `id` whose body is a filled rectangle `half` mm out
/// from its origin on each side.
fn filled_lib(id: &str, half: (f64, f64)) -> LibSymbol {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": id })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: SchPoint::new(-half.0, -half.1),
            end: SchPoint::new(half.0, half.1),
            width: 0.254,
            fill: FillType::Background,
        },
        authored_fill: None,
    });
    lib
}

/// Two filled parts at (50, 50) mm: a big one (body 30..70 by 35..65 mm)
/// and, drawn over it, the small one ([`SMALL`]). At 4 px per mm with
/// (50, 50) mm at (200, 150) px, the small body is x 180..220, y 138..162
/// px.
pub(crate) fn nested_parts_sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    for (n, lib) in [
        (1, filled_lib("T:Big", (20.0, 15.0))),
        (SMALL, filled_lib("T:Small", (5.0, 3.0))),
    ] {
        sheet.symbols.push(Symbol {
            uuid: Uuid::from_u128(n),
            lib_id: lib.id.clone(),
            position: SchPoint::new(50.0, 50.0),
            unit: 1,
            ..Symbol::default()
        });
        sheet.lib_symbols.insert(lib.id.clone(), lib);
    }
    sheet
}

/// The pixels inside the small body, clear of its edge and its middle.
pub(crate) const IN_SMALL_BODY: ((u32, u32), (u32, u32)) = ((183, 190), (141, 146));
/// The band a group line 4 px above the small body crosses, over the big
/// part's body (the canvas's; the viewer's own is [`group_top_band`]).
pub(crate) const SMALL_BODY_TOP_BAND: ((u32, u32), (u32, u32)) = ((186, 214), (131, 136));

/// The sum of the RGB differences of two pixels.
pub(crate) fn gap(a: [u8; 4], b: [u8; 4]) -> u32 {
    (0..3).map(|i| u32::from(a[i].abs_diff(b[i]))).sum()
}

/// The pixels of the box `x` by `y` (both ends in).
pub(crate) fn area(x: (u32, u32), y: (u32, u32)) -> impl Iterator<Item = (u32, u32)> {
    let row = move |py: u32| (x.0..=x.1).map(move |px| (px, py));
    (y.0..=y.1).flat_map(row)
}

/// How many pixels of `band` differ by more than `by` between two
/// pictures.
pub(crate) fn changed(a: &[u8], b: &[u8], band: ((u32, u32), (u32, u32)), by: u32) -> usize {
    area(band.0, band.1)
        .filter(|&(x, y)| gap(pixel_at(a, WIDTH, x, y), pixel_at(b, WIDTH, x, y)) > by)
        .count()
}

/// The viewer's picture of the nested parts centred on (50, 50) mm at 4 px
/// per mm, the small part highlighted as a red review group when `marked`.
fn viewed(marked: bool) -> Vec<u8> {
    let sheet = nested_parts_sheet();
    let mut state = ViewerState::new();
    state.centre_on([30.0, 30.0, 70.0, 70.0], 4.0);
    if marked {
        state.highlight([Uuid::from_u128(SMALL)]);
        state.set_highlight_style(HighlightStyle::ReviewGroup);
        state.set_highlight_ink(Some(RED));
    }
    let colors = canvas_colors(ThemeId::GraphiteLight);
    let document = ViewedDocument::Schematic(&sheet);
    software_pixels(view(document, 0, &state, colors, WheelMode::Zoom), VIEW)
}

#[test]
fn a_review_group_leaves_a_body_fill_in_its_own_colour() {
    let (marked, plain) = (viewed(true), viewed(false));
    let washed = changed(&marked, &plain, IN_SMALL_BODY, 3);
    assert_eq!(washed, 0, "body pixels washed over by the group");
}

/// The band along the top of the small part's group line, as the viewer
/// places it: above the small body, over the big one.
fn group_top_band() -> ((u32, u32), (u32, u32)) {
    let sheet = nested_parts_sheet();
    let ids = [Uuid::from_u128(SMALL)];
    let mut state = ViewerState::new();
    state.highlight(ids);
    state.set_highlight_style(HighlightStyle::ReviewGroup);
    let viewer = DocumentViewer {
        document: ViewedDocument::Schematic(&sheet),
        state: &state,
        colors: canvas_colors(ThemeId::GraphiteLight),
        wheel_mode: WheelMode::Zoom,
        revision: 0,
    };
    let camera = ViewCamera {
        scale: 4.0,
        offset: Point::new(0.0, -50.0),
    };
    let boxes = highlight_boxes(viewer.document, &ids);
    let marks = viewer.marks(camera, &viewer.mark_boxes(boxes));
    let [mark] = marks.as_slice() else {
        panic!("one group: {marks:?}");
    };
    let rect = mark.rect;
    // Above the small body, on the big one.
    assert!(rect.y > 92.0 && rect.y < 136.0, "{rect:?}");
    let top = rect.y.round() as u32;
    let x = ((rect.x + 8.0) as u32, (rect.x + rect.width - 8.0) as u32);
    (x, (top - 2, top + 2))
}

#[test]
fn a_review_groups_dashed_line_is_drawn_over_the_drawing() {
    let (marked, plain) = (viewed(true), viewed(false));
    let inked = changed(&marked, &plain, group_top_band(), 90);
    assert!(inked >= 6, "{inked} line pixels over the big body");
}

/// A canvas that paints white, then `marks` whole.
struct Marked(Vec<HighlightMark>);

impl canvas::Program<()> for Marked {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color::WHITE);
        paint_highlights(&mut frame, &self.0);
        vec![frame.into_geometry()]
    }
}

/// Two group boxes (mm) that overlap: at 4 px per mm from the origin,
/// padded 4 px, A spans x 36..164, y 36..124 px and B x 116..244, y 76..164
/// px.
pub(crate) const A_BOX: [f64; 4] = [10.0, 10.0, 40.0, 30.0];
pub(crate) const B_BOX: [f64; 4] = [30.0, 20.0, 60.0, 40.0];

/// Where to look at [`A_BOX`] and [`B_BOX`] drawn: a pixel in A alone and
/// one in the overlap, the bands of A's right edge inside B and of B's top
/// edge inside A, and of A's left and B's right edge, outside the other.
pub(crate) struct OverlapProbe {
    pub(crate) a_alone: (u32, u32),
    pub(crate) overlap: (u32, u32),
    pub(crate) a_edge_in_b: ((u32, u32), (u32, u32)),
    pub(crate) b_edge_in_a: ((u32, u32), (u32, u32)),
    pub(crate) a_outer: ((u32, u32), (u32, u32)),
    pub(crate) b_outer: ((u32, u32), (u32, u32)),
}

pub(crate) const PROBE: OverlapProbe = OverlapProbe {
    a_alone: (70, 60),
    overlap: (140, 100),
    a_edge_in_b: ((162, 166), (84, 116)),
    b_edge_in_a: ((124, 156), (74, 78)),
    a_outer: ((34, 38), (50, 110)),
    b_outer: ((242, 246), (90, 150)),
};

/// How many pixels of `band` are inked: far from the overlap's wash.
pub(crate) fn inked(picture: &[u8], band: ((u32, u32), (u32, u32))) -> usize {
    let wash = pixel_at(picture, WIDTH, PROBE.overlap.0, PROBE.overlap.1);
    area(band.0, band.1)
        .filter(|&(x, y)| gap(pixel_at(picture, WIDTH, x, y), wash) > 60)
        .count()
}

/// The pixel at `at` of `picture`.
pub(crate) fn px(picture: &[u8], at: (u32, u32)) -> [u8; 4] {
    pixel_at(picture, WIDTH, at.0, at.1)
}

/// [`A_BOX`] in `inks.0` and [`B_BOX`] in `inks.1`, as review groups.
fn painted(inks: (Color, Color)) -> Vec<u8> {
    let camera = ViewCamera {
        scale: 4.0,
        offset: Point::ORIGIN,
    };
    let group = |b: [f64; 4], ink| highlight_marks(&[b], camera, HighlightStyle::ReviewGroup, ink);
    let mut marks = group(A_BOX, inks.0);
    marks.extend(group(B_BOX, inks.1));
    let widget = canvas(Marked(marks))
        .width(Length::Fill)
        .height(Length::Fill);
    let element: iced::Element<'_, ()> = widget.boxed();
    software_pixels(element, VIEW)
}

#[test]
fn review_groups_of_one_ink_that_meet_are_one_wash_in_one_outline() {
    let picture = painted((RED, RED));
    let (alone, overlap) = (px(&picture, PROBE.a_alone), px(&picture, PROBE.overlap));
    assert!(gap(alone, WHITE_PX) > 10, "A is washed: {alone:?}");
    assert!(
        gap(overlap, alone) <= 3,
        "the overlap {overlap:?} is washed twice, A alone {alone:?}"
    );
    assert_eq!(inked(&picture, PROBE.a_edge_in_b), 0, "A's edge inside B");
    assert_eq!(inked(&picture, PROBE.b_edge_in_a), 0, "B's edge inside A");
    assert!(inked(&picture, PROBE.a_outer) > 0, "A's outer edge");
    assert!(inked(&picture, PROBE.b_outer) > 0, "B's outer edge");
}

#[test]
fn review_groups_of_two_inks_keep_their_own_wash_and_outline() {
    let picture = painted((RED, BLUE));
    let (alone, overlap) = (px(&picture, PROBE.a_alone), px(&picture, PROBE.overlap));
    assert!(gap(overlap, alone) > 5, "both washes lie on the overlap");
    assert!(inked(&picture, PROBE.a_edge_in_b) > 0, "A's red edge");
    assert!(inked(&picture, PROBE.b_edge_in_a) > 0, "B's blue edge");
}
