//! #4039: a shaped title bar item is one framed control, like a text field:
//! the field fill inside a hairline of the field border, 24 px tall, in the
//! light and the dark theme. A split item's body and arrow share that one
//! outline and fill, a hairline between them and no gap, off and on (the
//! selected fill). Hover and press show on the part under the pointer only.
//! A square item keeps its look: no frame and no fill at rest.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::{Color, Element, Size, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::text;

use super::item_faces::SHAPED_H;
use super::item_sizes::ARROW_W;
use super::items::{ITEM_GAP, ITEM_W};
use crate::app::{Message, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarItemShape, TitleBarView,
    ViewContext,
};
use crate::layout_probe::{Capture, draw_pixels};
use crate::styles::ti;
use crate::styles::tokens::{composite_over, input_border, resolve};

const SQUARE: &str = "ext.framed.square";
const CONTENT: &str = "ext.framed.content";
const SPLIT: &str = "ext.framed.split";
const TEXT: MessageId = ids::PANELS_KIND_VARIANTS;
const TIP: MessageId = ids::MENU_BAR_SEARCH_BUTTON;
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WIDTH: f32 = 1600.0;
const HEIGHT: f32 = crate::menu_bar::MENU_BAR_HEIGHT;

/// An item with an empty control, so only the frame and the text draw; on
/// while `on` holds.
struct Blank(Arc<AtomicBool>);

impl TitleBarView for Blank {
    fn control<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        iced::widget::Space::new().boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, TEXT)).boxed()
    }

    fn is_on(&self, _cx: ViewContext<'_>) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

struct Framed(Arc<AtomicBool>);

impl Extension for Framed {
    fn name(&self) -> &str {
        "framed"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let item = || Blank(Arc::clone(&self.0));
        let with_text = TitleBarItemShape::SQUARE.with_text(TEXT);
        let added = [
            points.title_bar.add(SQUARE, TIP, item()),
            points
                .title_bar
                .add_next_shaped(CONTENT, TIP, with_text, item()),
            points
                .title_bar
                .add_next_shaped(SPLIT, TIP, with_text.split(), item()),
        ];
        assert!(added.iter().all(Result::is_ok), "{added:?}");
    }
}

fn app(id: ThemeId) -> (Signex, Arc<AtomicBool>) {
    let on = Arc::new(AtomicBool::new(false));
    let host = ExtensionHost::install(vec![Box::new(Framed(Arc::clone(&on)))]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.document_view.panel_ctx.tokens = theme_tokens(id);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    (app, on)
}

fn chrome(app: &Signex) -> Element<'_, Message> {
    app.view_graphite_window_chrome(None, &app.document_view.panel_ctx.tokens)
}

fn strip_pixels(app: &Signex) -> Vec<u8> {
    draw_pixels(chrome(app), Size::new(WIDTH, HEIGHT))
}

fn at(pixels: &[u8], x: usize, y: usize) -> [u8; 3] {
    let i = (y * WIDTH as usize + x) * 4;
    [pixels[i], pixels[i + 1], pixels[i + 2]]
}

fn rgb(color: Color) -> [u8; 3] {
    let channel = |c: f32| (c * 255.0).round() as u8;
    [channel(color.r), channel(color.g), channel(color.b)]
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= 3)
}

fn color_of(pixel: [u8; 3]) -> Color {
    Color::from_rgb8(pixel[0], pixel[1], pixel[2])
}

/// Left and right edge of item `index`.
fn span(app: &Signex, index: usize) -> (f32, f32) {
    let sizes = app.title_bar_item_sizes(None);
    assert!(sizes.with_text(), "fixture: the items show their text");
    let controls = super::buttons::extents_for(&app.window_controls_layout(), false, true).1;
    let right = WIDTH - sizes.right_inset(index, controls);
    (right - sizes.width(index), right)
}

/// The strip's own colour, in the gap before the first item.
fn strip_colour(app: &Signex, pixels: &[u8]) -> [u8; 3] {
    let (left, _) = span(app, 0);
    at(
        pixels,
        (left - ITEM_GAP / 2.0) as usize,
        (HEIGHT / 2.0) as usize,
    )
}

/// A column of item `index` that only its frame draws on: the middle of
/// its control's square, the control being empty.
fn probe_column(app: &Signex, index: usize) -> usize {
    (span(app, index).0 + ITEM_W / 2.0) as usize
}

/// The rows of the top and the bottom hairline at column `x`: the first and
/// the last pixel down the column in `edge`.
fn frame_rows(pixels: &[u8], x: usize, edge: [u8; 3]) -> (usize, usize) {
    let rows: Vec<usize> = (0..HEIGHT as usize)
        .filter(|&y| near(at(pixels, x, y), edge))
        .collect();
    let (Some(&top), Some(&bottom)) = (rows.first(), rows.last()) else {
        panic!("no hairline {edge:?} down column {x}");
    };
    (top, bottom)
}

/// Item `index` is one frame: its top hairline in `edge` runs unbroken
/// between the rounded corners, its height is [`SHAPED_H`], and two rows in
/// it is `fill` from side to side, but for the columns in `skip`.
fn assert_one_frame(
    app: &Signex,
    pixels: &[u8],
    index: usize,
    (edge, fill): ([u8; 3], [u8; 3]),
    skip: std::ops::Range<usize>,
    what: &str,
) {
    let (left, right) = span(app, index);
    let (top, bottom) = frame_rows(pixels, probe_column(app, index), edge);
    assert_eq!(
        (bottom - top + 1) as f32,
        SHAPED_H,
        "{what}: the frame is {top}..={bottom}"
    );
    let corner = super::item_faces::SHAPED_RADIUS;
    for x in (left + corner + 1.0).ceil() as usize..(right - corner - 1.0) as usize {
        let got = at(pixels, x, top);
        assert!(
            near(got, edge),
            "{what}: top edge at {x} is {got:?}, not {edge:?}"
        );
    }
    for x in (left + 3.0).ceil() as usize..(right - 3.0) as usize {
        if skip.contains(&x) {
            continue;
        }
        let got = at(pixels, x, top + 2);
        assert!(
            near(got, fill),
            "{what}: fill at {x} is {got:?}, not {fill:?}"
        );
    }
}

/// The columns the divider between a split item's body and arrow may touch.
fn divider_columns(app: &Signex) -> std::ops::Range<usize> {
    let (_, right) = span(app, 2);
    let x = (right - ARROW_W) as usize;
    x - 1..x + 3
}

/// The edge and fill colours of a shaped item over `strip`, off or `on`.
fn frame_colours(app: &Signex, strip: [u8; 3], on: bool) -> ([u8; 3], [u8; 3]) {
    let tokens = &app.document_view.panel_ctx.tokens;
    let resolved = resolve(tokens);
    let fill = composite_over(
        if on {
            resolved.selected
        } else {
            resolved.field
        },
        color_of(strip),
    );
    (rgb(composite_over(input_border(tokens), fill)), rgb(fill))
}

#[test]
fn a_content_sized_item_has_the_field_border_and_fill_in_both_themes() {
    for id in THEMES {
        let (app, _) = app(id);
        let pixels = strip_pixels(&app);
        let colours = frame_colours(&app, strip_colour(&app, &pixels), false);
        assert_one_frame(&app, &pixels, 1, colours, 0..0, &format!("{id:?} content"));
    }
}

#[test]
fn a_split_item_is_one_outline_with_a_divider_off_and_on() {
    for id in THEMES {
        let (app, on) = app(id);
        for lit in [false, true] {
            on.store(lit, Ordering::SeqCst);
            let pixels = strip_pixels(&app);
            let colours = frame_colours(&app, strip_colour(&app, &pixels), lit);
            let divider = divider_columns(&app);
            let what = format!("{id:?} split, on {lit}");
            assert_one_frame(&app, &pixels, 2, colours, divider.clone(), &what);
            let (top, _) = frame_rows(&pixels, probe_column(&app, 2), colours.0);
            let line = divider.clone().map(|x| at(&pixels, x, top + 2));
            assert!(
                line.clone().any(|got| !near(got, colours.1)),
                "{what}: no divider between body and arrow: {:?}",
                line.collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn hover_and_press_show_on_the_part_under_the_pointer_only() {
    for id in THEMES {
        let (app, _) = app(id);
        let pixels = strip_pixels(&app);
        let strip = strip_colour(&app, &pixels);
        let (edge, fill) = frame_colours(&app, strip, false);
        let hover = rgb(composite_over(
            ti(app.document_view.panel_ctx.tokens.hover),
            color_of(fill),
        ));
        let (_, right) = span(&app, 2);
        let (top, _) = frame_rows(&pixels, probe_column(&app, 2), edge);
        let y = top + 3;
        let body = (right - ARROW_W - 4.0) as usize;
        let arrow = (right - ARROW_W + 3.0) as usize;
        for (pointer, lit, rest) in [(arrow, arrow, body), (body, body, arrow)] {
            let mut capture = Capture::new(chrome(&app), Size::new(WIDTH, HEIGHT));
            let _ = capture.move_to(iced::Point::new(pointer as f32 + 0.5, y as f32 + 0.5));
            let hovered = capture.pixels();
            let pressed_event =
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(iced::mouse::Button::Left));
            let _ = capture.send(&[pressed_event]);
            let pressed = capture.pixels();
            for (state, shown) in [("hovered", &hovered), ("pressed", &pressed)] {
                let (got, other) = (at(shown, lit, y), at(shown, rest, y));
                assert!(
                    near(got, hover),
                    "{id:?} {state} at {pointer}: {got:?}, not the hover {hover:?}"
                );
                assert!(
                    near(other, fill),
                    "{id:?} {state} at {pointer}: the other part is {other:?}, not {fill:?}"
                );
            }
        }
    }
}

/// The square item keeps its look: at rest no frame and no fill, every
/// pixel of its square the strip's; hovered, the hover fill.
#[test]
fn a_square_item_draws_as_before() {
    for id in THEMES {
        let (app, _) = app(id);
        let pixels = strip_pixels(&app);
        let strip = strip_colour(&app, &pixels);
        let (left, right) = span(&app, 0);
        for y in 0..HEIGHT as usize {
            for x in left.ceil() as usize..right as usize {
                let got = at(&pixels, x, y);
                assert!(
                    near(got, strip),
                    "{id:?}: the square at ({x}, {y}) is {got:?}, the strip {strip:?}"
                );
            }
        }
        let centre = iced::Point::new((left + right) / 2.0, HEIGHT / 2.0);
        let mut capture = Capture::new(chrome(&app), Size::new(WIDTH, HEIGHT));
        let _ = capture.move_to(centre);
        let got = at(&capture.pixels(), centre.x as usize, centre.y as usize);
        let hover = rgb(composite_over(
            ti(app.document_view.panel_ctx.tokens.hover),
            color_of(strip),
        ));
        assert!(near(got, hover), "{id:?}: hovered {got:?}, not {hover:?}");
    }
}
