//! #4191: the canvas legend keeps clear of the corner cluster (the zoom
//! pill and the Home button left of it) in a narrow canvas: beside it, its
//! long rows wrapped, or stacked above it when there is no room beside it;
//! a wide canvas, and a window with no cluster, lay it out as before.

use iced::{Color, Point};
use signex_i18n::UserText;
use signex_i18n_ids::Translatable;
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::state::WindowKind;
use crate::extension::points::{CanvasLegend, LegendIcon, MarkTone};
use crate::kit::canvas_legend::card_spacing;
use crate::layout_probe::{LaidOutText, find, lay_out_frames, lay_out_texts};
use crate::styles::TextScale;

const LONG: &str = "Added by the command client and waiting for review, not kept yet";
const SHORT: &str = "Second";

/// The canvas heights the checks use: tall enough for the legend above
/// the cluster.
const HEIGHT: f32 = 600.0;

fn row(text: &'static str) -> LegendRow<'static> {
    LegendRow {
        glyph: LegendGlyph::Swatch,
        text: UserText::new(text).into(),
        ink: Color::BLACK,
    }
}

fn rows(first: &'static str) -> Vec<LegendRow<'static>> {
    vec![row(first), row(SHORT)]
}

/// What a legend lays out to on a canvas of `width` by [`HEIGHT`]: its
/// texts and its frames.
struct Laid {
    texts: Vec<LaidOutText>,
    frames: Vec<Rectangle>,
}

fn laid(legend: impl Fn() -> Element<'static, ()>, width: f32) -> Laid {
    let size = Size::new(width, HEIGHT);
    Laid {
        texts: lay_out_texts(legend(), size),
        frames: lay_out_frames(legend(), size),
    }
}

/// The legend as the sheet and board canvases draw it beside the cluster.
fn beside_the_cluster(first: &'static str, width: f32) -> Laid {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let scale = TextScale::DEFAULT;
    laid(
        || canvas_legend_clear_of(&tokens, scale, rows(first), corner_cluster_in),
        width,
    )
}

/// The legend as it was drawn before #4191, with nothing to keep clear of.
fn as_before(first: &'static str, width: f32) -> Laid {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let scale = TextScale::DEFAULT;
    laid(|| canvas_legend(&tokens, scale, rows(first)), width)
}

/// The card around `label`: the smallest frame holding it with the card's
/// padding above and below (the row around the label holds no padding).
fn card(laid: &Laid, label: &str) -> Rectangle {
    let text = find(&laid.texts, label).bounds;
    let (_, padding) = card_spacing(TextScale::DEFAULT);
    let lift = padding.top - 0.5;
    let padded = Rectangle::new(
        Point::new(text.x, text.y - lift),
        Size::new(text.width, text.height + 2.0 * lift),
    );
    laid.frames
        .iter()
        .filter(|f| f.x <= padded.x && f.y <= padded.y)
        .filter(|f| f.x + f.width >= padded.x + padded.width)
        .filter(|f| f.y + f.height >= padded.y + padded.height)
        .min_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
        .copied()
        .unwrap_or_else(|| panic!("no card around {label:?} in {:#?}", laid.frames))
}

/// The zoom pill and the Home button on a canvas `width` px wide, in its
/// own coordinates.
fn pill_and_home(width: f32) -> [Rectangle; 2] {
    let rects = corner_cluster_rects(Rectangle::with_size(Size::new(width, HEIGHT)), None);
    [rects.pill, rects.home]
}

fn cluster(width: f32) -> Rectangle {
    corner_cluster_in(Size::new(width, HEIGHT))
}

fn apart(a: Rectangle, b: Rectangle) -> bool {
    a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y
}

/// The cluster is the pill and Home: one box from Home's left edge to the
/// pill's right edge, holding both.
#[test]
fn the_cluster_runs_from_home_to_the_pill() {
    let [pill, home] = pill_and_home(440.0);
    let cluster = cluster(440.0);
    assert_eq!(cluster.x, home.x);
    assert_eq!(cluster.x + cluster.width, pill.x + pill.width);
    assert!(home.x + home.width < pill.x, "Home is left of the pill");
}

/// A canvas where the legend as it was runs under the cluster: beside it
/// now, every card is clear of the pill and of Home, one body size left
/// of Home.
#[test]
fn a_narrow_canvas_keeps_the_legend_clear_of_the_pill_and_home() {
    let width = 440.0;
    let before = card(&as_before(LONG, width), LONG);
    assert!(!apart(before, cluster(width)), "the fixture overlapped");
    let now = beside_the_cluster(LONG, width);
    let gap = TextScale::DEFAULT.type_scale.body;
    for label in [LONG, SHORT] {
        let card = card(&now, label);
        for corner in pill_and_home(width) {
            assert!(apart(card, corner), "{label:?}: {card:?} under {corner:?}");
        }
        let [_, home] = pill_and_home(width);
        assert!(card.x + card.width <= home.x - gap + 0.5, "{card:?}");
    }
}

/// A row longer than the room left of the cluster wraps inside the
/// legend's narrowed area instead of running under Home or the pill.
#[test]
fn a_long_row_wraps_inside_the_room_left_of_the_cluster() {
    let width = 440.0;
    let now = beside_the_cluster(LONG, width);
    let (long, short) = (
        find(&now.texts, LONG).bounds,
        find(&now.texts, SHORT).bounds,
    );
    let gap = TextScale::DEFAULT.type_scale.body;
    let (_, padding) = card_spacing(TextScale::DEFAULT);
    let room_right = cluster(width).x - gap - padding.right;
    assert!(long.x + long.width <= room_right + 0.5, "{long:?}");
    assert!(long.height > 1.5 * short.height, "wrapped: {long:?}");
}

/// A canvas too narrow for a legend beside the cluster: the legend stacks
/// above it, one body size over its top edge.
#[test]
fn a_canvas_too_narrow_stacks_the_legend_above_the_cluster() {
    let width = 260.0;
    let cluster = cluster(width);
    let gap = TextScale::DEFAULT.type_scale.body;
    let now = beside_the_cluster(LONG, width);
    for label in [LONG, SHORT] {
        let card = card(&now, label);
        for corner in pill_and_home(width) {
            assert!(apart(card, corner), "{label:?}: {card:?} under {corner:?}");
        }
        assert!(card.y + card.height <= cluster.y - gap + 0.5, "{card:?}");
        assert!(card.x + card.width <= width - gap + 0.5, "{card:?}");
    }
}

/// A wide canvas: the legend's cards are where they were.
#[test]
fn a_wide_canvas_lays_the_legend_out_as_before() {
    for first in [LONG, "Added, not kept yet"] {
        let (now, before) = (beside_the_cluster(first, 900.0), as_before(first, 900.0));
        for label in [first, SHORT] {
            assert_eq!(card(&now, label), card(&before, label), "{label:?}");
            let text = |laid: &Laid| find(&laid.texts, label).bounds;
            assert_eq!(text(&now), text(&before), "{label:?}");
        }
    }
}

/// `app` with the legend extension of the #4150 checks installed, showing
/// [`LONG`] on `sheet`.
fn with_legend(app: Signex, sheet: &Path) -> Signex {
    let mut f = super::super::canvas_legend_tests::fixture_on(app);
    let text = Translatable::verbatim(UserText::new(LONG));
    let legend = CanvasLegend::new(LegendIcon::Swatch, text, MarkTone::Info);
    let _ = f.app.update(f.slot.set(sheet, legend));
    f.app
}

/// A tiled main window: the focused pane, narrowed by the pane beside it,
/// draws the legend clear of the pill and Home placed on its own canvas.
#[test]
fn a_focused_narrow_pane_keeps_the_legend_clear_of_its_cluster() {
    let (app, main) = crate::canvas::overlay_camera_tests::graphite_app_showing(|_| {});
    let sheet = app
        .document_state
        .active_path
        .clone()
        .expect("the sheet in view");
    let mut app = with_legend(app, &sheet);
    let window = Size::new(1000.0, 700.0);
    app.ui_state.window_size = (window.width, window.height);
    super::super::active_bar_span_tests::tile_beside(&mut app);
    let canvas = app.canvas_bounds();
    assert!(canvas.width < window.width / 2.0, "{canvas:?}");

    let texts = lay_out_texts(app.view(main), window);
    let legend = find(&texts, LONG).bounds;
    let rects = corner_cluster_rects(canvas, None);
    for corner in [rects.pill, rects.home] {
        assert!(apart(legend, corner), "{legend:?} under {corner:?}");
    }
    assert!(
        legend.x >= canvas.x,
        "in the pane: {legend:?} in {canvas:?}"
    );
}

/// An undocked window shows no zoom pill or Home: its legend is laid out
/// as before, however narrow the window.
#[test]
fn an_undocked_narrow_window_lays_the_legend_out_as_before() {
    let sheet = path("a.snxsch");
    let mut app = with_legend(app_with(&[("a.snxsch", 100)]), &sheet);
    let undocked = iced::window::Id::unique();
    app.ui_state.windows.insert(
        undocked,
        WindowKind::UndockedTab {
            path: sheet.clone(),
            title: String::new(),
        },
    );
    let size = Size::new(300.0, 400.0);
    let now = lay_out_texts(app.sheet_canvas_legend(undocked), size);
    let before = lay_out_texts(app.canvas_legend(Some(&sheet)), size);
    assert_eq!(find(&now, LONG).bounds, find(&before, LONG).bounds);
}
