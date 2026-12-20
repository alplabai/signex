//! A round title bar item: its hover and open fill is a circle of its
//! width, and while its popover is open a 2 px ring in the theme's selected
//! colour sits just outside that circle, over the gap, without moving the
//! item or its neighbours. An item that is not round is drawn as before.

use iced::{Element, Size, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::{button, text};

use super::graphite::CLUSTER_PAD;
use super::item_ring::{RING_W, circle_radius, ring_bounds};
use super::item_sizes::{control_w, item_width, square_h};
use super::items::{ITEM_GAP, ITEM_W, open_ring, square_face, square_radius};
use crate::app::{Message, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemShape, TitleBarView,
    ViewContext,
};
use crate::layout_probe::draw_pixels;
use crate::styles::tokens::resolve;
use crate::styles::{ChromeMetrics, Radii, ti};

const PLAIN: &str = "ext.round.plain";
const ROUND: &str = "ext.round.round";
const FACE: MessageId = ids::PANELS_KIND_ERC;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
const SIDE: u16 = 28;
const WIDTH: f32 = 1280.0;

fn round_shape() -> TitleBarItemShape {
    TitleBarItemShape::SQUARE.with_control_width(SIDE).round()
}

struct Face;

impl TitleBarView for Face {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE))
            .size(crate::styles::TypeScale::DEFAULT.badge)
            .boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, FACE)).boxed()
    }
}

struct RoundItems;

impl Extension for RoundItems {
    fn name(&self) -> &str {
        "round"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points.title_bar.add(PLAIN, TIP, Face).expect("the plain");
        points
            .title_bar
            .add_next_shaped(ROUND, TIP, round_shape(), Face)
            .expect("the round");
    }
}

fn app() -> Signex {
    let host = ExtensionHost::install(vec![Box::new(RoundItems)]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    app
}

fn pixels(app: &Signex) -> Vec<u8> {
    let chrome: Element<'_, Message> =
        app.view_graphite_window_chrome(None, &app.document_view.panel_ctx.tokens);
    draw_pixels(chrome, Size::new(WIDTH, 900.0))
}

fn at(pixels: &[u8], x: f32, y: f32) -> [u8; 3] {
    let i = ((y as usize) * WIDTH as usize + x as usize) * 4;
    [pixels[i], pixels[i + 1], pixels[i + 2]]
}

fn rgb(color: iced::Color) -> [u8; 3] {
    let channel = |c: f32| (c * 255.0).round() as u8;
    [channel(color.r), channel(color.g), channel(color.b)]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= 6)
}

fn open(app: &mut Signex, key: &str) {
    let message = app
        .extensions
        .visible_title_bar_items()
        .into_iter()
        .find(|item| item.key == key)
        .expect("the item")
        .pressed();
    let _ = app.update(message);
    assert_eq!(app.extensions.open_title_bar_item(), Some(key));
}

/// The left edge, top and height of item `index` of `shape`.
fn placed(app: &Signex, index: usize, shape: TitleBarItemShape) -> (f32, f32, f32) {
    let sizes = app.title_bar_item_sizes(None);
    let controls = super::buttons::extents_for(&app.window_controls_layout(), false, true).1;
    let left = WIDTH - sizes.right_inset(index, controls) - sizes.width(index);
    let height = square_h(shape);
    let top = crate::menu_bar::MENU_BAR_HEIGHT / 2.0 - height / 2.0;
    (left, top, height)
}

#[test]
fn the_round_option_is_off_by_default_and_changes_no_size() {
    let square = TitleBarItemShape::SQUARE;
    assert!(!square.is_round());
    assert_eq!(square_h(square), ChromeMetrics::DEFAULT.field, "as before");
    assert!(round_shape().is_round());
    assert_eq!(square_radius(square, ITEM_W), Radii::GRAPHITE.control);
    assert_eq!(
        item_width(square.round(), None),
        item_width(square, None),
        "round takes no width"
    );
    assert_eq!(
        item_width(round_shape(), None),
        item_width(TitleBarItemShape::SQUARE.with_control_width(SIDE), None)
    );
    let app = app();
    let sizes = app.title_bar_item_sizes(None);
    assert_eq!(sizes.width(0), ITEM_W, "the neighbour keeps its square");
    assert_eq!(sizes.width(1), f32::from(SIDE));
    let tokens = &app.document_view.panel_ctx.tokens;
    assert_eq!(
        open_ring(square, true, tokens),
        None,
        "no ring unless round"
    );
}

/// A round item without its own control width is a circle too: as high as
/// the default 28 px width, not the text-field height.
#[test]
fn a_round_item_without_a_control_width_is_a_circle() {
    let round = TitleBarItemShape::SQUARE.round();
    assert_eq!(control_w(round), ITEM_W);
    assert_eq!(square_h(round), control_w(round), "as high as wide");
    assert_eq!(square_radius(round, ITEM_W), circle_radius(ITEM_W));
    let sided = round_shape();
    assert_eq!(square_h(sided), control_w(sided));
    assert!(ITEM_W <= f32::from(TitleBarItemShape::MAX_CONTROL_WIDTH));
}

#[test]
fn a_round_face_is_a_circle_filled_on_hover_and_while_open() {
    let app = app();
    let tokens = &app.document_view.panel_ctx.tokens;
    let (hover, ink) = (ti(tokens.hover), ti(tokens.text));
    let side = f32::from(SIDE);
    let radius = square_radius(round_shape(), side);
    assert_eq!(radius, circle_radius(side));
    assert_eq!(radius, 14.0);
    let theme = iced::Theme::Light;
    let closed = square_face(hover, ink, false, radius);
    let fill = |style: button::Style| style.background;
    assert_eq!(fill(closed(&theme, button::Status::Active)), None);
    assert_eq!(
        fill(closed(&theme, button::Status::Hovered)),
        Some(iced::Background::Color(hover))
    );
    let style = closed(&theme, button::Status::Hovered);
    assert_eq!(style.border.radius, radius.into(), "the fill is a circle");
    let opened = square_face(hover, ink, true, radius);
    assert_eq!(
        fill(opened(&theme, button::Status::Active)),
        Some(iced::Background::Color(hover))
    );
    let selected = resolve(tokens).selected;
    assert_eq!(open_ring(round_shape(), true, tokens), Some(selected));
    assert_eq!(open_ring(round_shape(), false, tokens), None);
}

/// The ring is `RING_W` outside the item on every side, and fits in the
/// gap before the item and the pad after the last one.
#[test]
fn the_ring_sits_in_the_gap_around_the_item() {
    let bounds = iced::Rectangle::new(iced::Point::new(10.0, 5.0), Size::new(28.0, 28.0));
    let ring = ring_bounds(bounds);
    assert_eq!(ring.x, 8.0);
    assert_eq!(ring.y, 3.0);
    assert_eq!(ring.width, 32.0);
    assert_eq!(ring.height, 32.0);
    const {
        assert!(
            RING_W <= ITEM_GAP,
            "the ring stays in the gap before an item"
        );
        assert!(RING_W <= CLUSTER_PAD, "and in the pad after the last one");
    }
    let max = f32::from(TitleBarItemShape::MAX_CONTROL_WIDTH);
    assert!(max + 2.0 * RING_W <= crate::menu_bar::MENU_BAR_HEIGHT);
}

#[test]
fn an_open_round_item_fills_a_circle_and_shows_the_ring() {
    let mut app = app();
    let shape = round_shape();
    let (left, top, height) = placed(&app, 1, shape);
    let mid = top + height / 2.0;
    // Inside the square, clear of the circle and of the ring around it
    // (radius 14 to 16): about 18 px from the centre.
    let corner = (left + 1.0, top + 1.0);
    let inside = (left + 4.0, mid);
    let ring = ((left - 1.0).floor(), mid);
    let bar_at = (left + height / 2.0, 1.0);

    let closed = pixels(&app);
    let bar = at(&closed, bar_at.0, bar_at.1);
    let tokens = app.document_view.panel_ctx.tokens;
    let hover = rgb(ti(tokens.hover));
    let selected = rgb(resolve(&tokens).selected);
    assert!(!near(selected, bar), "fixture: the ring shows on the bar");
    assert!(!near(hover, bar), "fixture: the fill shows on the bar");
    assert!(
        near(at(&closed, ring.0, ring.1), bar),
        "no ring while closed"
    );
    assert!(
        near(at(&closed, inside.0, inside.1), bar),
        "no fill at rest"
    );

    open(&mut app, ROUND);
    let lit = pixels(&app);
    assert!(
        near(at(&lit, inside.0, inside.1), hover),
        "the circle fills"
    );
    assert!(
        near(at(&lit, corner.0, corner.1), bar),
        "the square's corner stays bare: the fill is a circle"
    );
    assert!(
        near(at(&lit, ring.0, ring.1), selected),
        "the ring sits just outside the circle"
    );
    assert_eq!(
        app.title_bar_item_sizes(None).width(1),
        f32::from(SIDE),
        "the ring takes no width"
    );
}

/// An item that is not round is drawn as before: its open fill reaches the
/// square's flat top edge, and it shows no ring.
#[test]
fn an_open_plain_item_keeps_its_rounded_square_and_no_ring() {
    let mut app = app();
    let (left, top, _) = placed(&app, 0, TitleBarItemShape::SQUARE);
    let edge = (left + Radii::GRAPHITE.control + 1.0, top + 1.5);
    let outside = ((left - 1.0).floor(), crate::menu_bar::MENU_BAR_HEIGHT / 2.0);
    let closed = pixels(&app);
    let bar = at(&closed, outside.0, outside.1);
    open(&mut app, PLAIN);
    let lit = pixels(&app);
    let hover = rgb(ti(app.document_view.panel_ctx.tokens.hover));
    assert!(
        near(at(&lit, edge.0, edge.1), hover),
        "a square's open fill"
    );
    assert!(near(at(&lit, outside.0, outside.1), bar), "no ring");
}

/// Every widget's tag, depth first, with its depth.
fn tags(tree: &iced::advanced::widget::Tree, depth: usize, out: &mut Vec<(usize, String)>) {
    out.push((depth, format!("{:?}", tree.tag)));
    for child in &tree.children {
        tags(child, depth + 1, out);
    }
}

/// The title bar items' widget tree as (depth, tag) pairs.
fn tree_shape(app: &Signex) -> Vec<(usize, String)> {
    let mut row = app
        .title_bar_items_row(iced::Color::BLACK)
        .expect("the items");
    let mut tree = iced::advanced::widget::Tree::new(&row);
    tree.diff(&mut row);
    let mut out = Vec::new();
    tags(&tree, 0, &mut out);
    out
}

/// The ring wraps the item open or closed, so opening the popover does not
/// change the widget tree and reset the button's state.
#[test]
fn an_item_has_the_same_widget_tree_open_and_closed() {
    for key in [PLAIN, ROUND] {
        let mut app = app();
        let closed = tree_shape(&app);
        open(&mut app, key);
        assert_eq!(tree_shape(&app), closed, "{key}");
    }
}
