//! Mockup row 71 (#2927): the palette's window draws a content-sized card,
//! centred on the scrim, in a window larger than the card, in the main,
//! coloured and empty states.

use iced::{Color, Rectangle, Size};
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet};
use signex_types::theme::{ThemeId, theme_tokens};

use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::editing_commands::net_color_palette::{
    PALETTE_WIDTH, palette_window_height,
};
use crate::app::state::{ModalId, WindowKind};
use crate::app::view::dialogs::DIALOG_TITLE_BAR_H;
use crate::app::{Message, NetColorMsg, Signex};
use crate::layout_probe::{draw_pixels, find, lay_out_texts};
use crate::styles::{ti, tokens::resolve};

/// A window much larger than the card, as a maximised palette window.
const LARGE: Size = Size::new(1000.0, 720.0);

/// `app` with a sheet holding one net label per name in `nets`, in `theme`.
fn app_with_nets(nets: &[&str], theme: ThemeId) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.ui_scale = 1.0;
    app.document_view.panel_ctx.tokens = theme_tokens(theme);
    let mut sheet = SchematicSheet::default();
    for (i, net) in nets.iter().enumerate() {
        let at = Point::new(0.0, 10.0 * i as f64);
        sheet.wires.push(signex_types::schematic::Wire {
            uuid: uuid::Uuid::now_v7(),
            start: at,
            end: Point::new(10.0, at.y),
            ..Default::default()
        });
        sheet.labels.push(Label::new(*net, at, LabelType::Net));
    }
    add_sheet_with(&mut app, std::path::Path::new("window.snxsch"), sheet);
    app
}

/// A borderless palette window registered in `app`.
fn palette_window(app: &mut Signex) -> iced::window::Id {
    let id = iced::window::Id::unique();
    app.ui_state
        .windows
        .insert(id, WindowKind::DetachedModal(ModalId::NetColorPalette));
    app.ui_state.borderless_dialog_windows.insert(id);
    id
}

/// The card's bounds centred in `window`.
fn centred(card: Size, window: Size) -> Rectangle {
    Rectangle {
        x: ((window.width - card.width) / 2.0).round(),
        y: ((window.height - card.height) / 2.0).round(),
        width: card.width,
        height: card.height,
    }
}

/// Whether `inner` lies inside `outer`, to half a pixel.
fn inside(inner: Rectangle, outer: Rectangle) -> bool {
    inner.x >= outer.x - 0.5
        && inner.y >= outer.y - 0.5
        && inner.x + inner.width <= outer.x + outer.width + 0.5
        && inner.y + inner.height <= outer.y + outer.height + 0.5
}

fn rgb8(c: Color) -> [u8; 3] {
    let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    [channel(c.r), channel(c.g), channel(c.b)]
}

fn distance(a: [u8; 3], b: [u8; 3]) -> u8 {
    (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
}

fn pixel(pixels: &[u8], window: Size, x: f32, y: f32) -> [u8; 3] {
    let i = (y as usize * window.width as usize + x as usize) * 4;
    [pixels[i], pixels[i + 1], pixels[i + 2]]
}

/// The scrim over the window's paper, as the backdrop draws it.
fn backdrop(app: &Signex) -> [u8; 3] {
    let tokens = &app.document_view.panel_ctx.tokens;
    let (paper, scrim) = (ti(tokens.paper), resolve(tokens).scrim);
    let mix = |s: f32, p: f32| s * scrim.a + p * (1.0 - scrim.a);
    rgb8(Color::from_rgb(
        mix(scrim.r, paper.r),
        mix(scrim.g, paper.g),
        mix(scrim.b, paper.b),
    ))
}

/// The card of a palette of `rows` nets in `window`: its size is pinned,
/// every text of `labels` (and the title) lies inside it, and the scrim
/// shows on each side of it and not just inside its edges.
fn assert_card(app: &mut Signex, rows: usize, labels: &[&str], window: Size) {
    let card = app.net_color_palette_card_size(true);
    assert_eq!(card.width, PALETTE_WIDTH, "the card is the mockup's width");
    let want = DIALOG_TITLE_BAR_H + palette_window_height(rows);
    assert!(
        (card.height - want).abs() <= 2.0,
        "card height {} for {rows} rows, content {want}",
        card.height
    );
    let id = palette_window(app);
    let bounds = centred(card, window);
    let texts = lay_out_texts(app.view_dialog_window(id, ModalId::NetColorPalette), window);
    for label in labels.iter().chain(&["Net Colors", "Clear all colors"]) {
        let laid = find(&texts, label).bounds;
        assert!(inside(laid, bounds), "{label}: {laid:?} in {bounds:?}");
    }

    // The probe draws the card's floating shadow, which only darkens the
    // scrim: a pixel outside is nearer the scrim than the paper, one inside
    // nearer the paper.
    let pixels = draw_pixels(app.view_dialog_window(id, ModalId::NetColorPalette), window);
    let (scrim, paper) = (backdrop(app), paper_of(app));
    assert!(distance(scrim, paper) > 8, "the scrim shows against the card");
    let (mid_x, mid_y) = (bounds.center_x(), bounds.center_y());
    let outside = [
        (2.0, 2.0),
        (bounds.x - 3.0, mid_y),
        (bounds.x + bounds.width + 3.0, mid_y),
        (mid_x, bounds.y - 3.0),
        (mid_x, bounds.y + bounds.height + 3.0),
    ];
    for (x, y) in outside {
        let got = pixel(&pixels, window, x, y);
        assert!(
            distance(got, scrim) < distance(got, paper),
            "({x}, {y}) is {got:?}: scrim {scrim:?}, paper {paper:?}"
        );
    }
    for (x, y) in [
        (bounds.x + 3.0, mid_y),
        (bounds.x + bounds.width - 3.0, mid_y),
        (mid_x, bounds.y + 3.0),
    ] {
        let got = pixel(&pixels, window, x, y);
        assert!(
            distance(got, paper) < distance(got, scrim),
            "({x}, {y}) inside the card is {got:?}: scrim {scrim:?}, paper {paper:?}"
        );
    }
}

fn paper_of(app: &Signex) -> [u8; 3] {
    rgb8(ti(app.document_view.panel_ctx.tokens.paper))
}

#[test]
fn a_large_window_keeps_the_palette_a_centred_card_in_both_themes() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut app = app_with_nets(&["A", "B", "C"], theme);
        assert_card(&mut app, 3, &["A", "B", "C"], LARGE);
    }
}

#[test]
fn a_large_window_keeps_the_coloured_palette_a_centred_card() {
    let mut app = app_with_nets(&["A", "B"], ThemeId::GraphiteLight);
    let _ = app.update(Message::NetColor(NetColorMsg::Set {
        net: "A".into(),
        color: Some(signex_types::theme::Color::new(0xE0, 0x54, 0x54, 255)),
    }));
    assert_card(&mut app, 2, &["A", "B"], LARGE);
}

#[test]
fn a_large_window_keeps_the_empty_palette_a_centred_card() {
    let mut app = app_with_nets(&[], ThemeId::GraphiteDark);
    assert_eq!(app.palette_net_count(), 0);
    assert_card(
        &mut app,
        0,
        &["No net labels on the active sheet."],
        LARGE,
    );
}

/// A window at the size the palette opens at is all card: no scrim at its
/// edges.
#[test]
fn a_window_of_the_card_size_shows_no_scrim() {
    let mut app = app_with_nets(&["A"], ThemeId::GraphiteLight);
    let card = app.net_color_palette_card_size(true);
    let id = palette_window(&mut app);
    let window = Size::new(card.width.ceil(), card.height.ceil());
    let pixels = draw_pixels(app.view_dialog_window(id, ModalId::NetColorPalette), window);
    let (scrim, paper) = (backdrop(&app), paper_of(&app));
    for (x, y) in [
        (window.width / 2.0, 1.0),
        (2.0, window.height / 2.0),
        (window.width - 3.0, window.height / 2.0),
    ] {
        let got = pixel(&pixels, window, x, y);
        assert!(
            distance(got, paper) < distance(got, scrim),
            "({x}, {y}) is {got:?}: scrim {scrim:?}, paper {paper:?}"
        );
    }
}
