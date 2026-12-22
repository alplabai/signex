//! #4039: a shaped title bar item is one framed control, like a text field:
//! the field fill inside a hairline of the field border, 24 px tall, in the
//! light and the dark theme. A split item's body and arrow share that one
//! outline and fill, a hairline between them and no gap, off and on (the
//! selected fill, with no outline round it, #4171). Hover and press show on
//! the part under the pointer only, in the theme's `selected_hover` while
//! the item is on, and every pixel of the frame takes a press. A square
//! item keeps its look: no frame and no fill at rest.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use iced::{Color, Element, Size, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_types::theme::{SelectedSegmentLook, ThemeId, ThemeTokens, theme_tokens};
use signex_widgets::text;

use super::item_faces::{SHAPED_H, part_hover};
use super::item_sizes::ARROW_W;
use super::items::{ITEM_GAP, ITEM_W};
use crate::app::{Message, Signex};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, TitleBarBodyPressed,
    TitleBarItemShape, TitleBarView, ViewContext,
};
use crate::layout_probe::{Capture, draw_pixels, messages_on_click_at};
use crate::styles::ti;
use crate::styles::tokens::{composite_over, input_border, resolve};

const SQUARE: &str = "ext.framed.square";
const CONTENT: &str = "ext.framed.content";
const SPLIT: &str = "ext.framed.split";
const PRESS: &str = "ext.framed.press";
/// The selected looks a theme can be drawn in.
const LOOKS: [SelectedSegmentLook; 2] = [SelectedSegmentLook::Neutral, SelectedSegmentLook::Accent];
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
            points
                .title_bar
                .add_next_shaped(PRESS, TIP, with_text.press_only(), item()),
        ];
        assert!(added.iter().all(Result::is_ok), "{added:?}");
    }
}

fn app(id: ThemeId) -> (Signex, Arc<AtomicBool>) {
    app_in(theme_tokens(id))
}

/// The fixture drawn in `tokens` (a theme in a selected look).
fn app_in(tokens: ThemeTokens) -> (Signex, Arc<AtomicBool>) {
    let on = Arc::new(AtomicBool::new(false));
    let host = ExtensionHost::install(vec![Box::new(Framed(Arc::clone(&on)))]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.document_view.panel_ctx.tokens = tokens;
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (WIDTH, 900.0);
    (app, on)
}

/// A part of the split item.
#[derive(Debug, PartialEq)]
enum Part {
    Body,
    Arrow,
}

/// The part of the split item the messages `sent` pressed: the body's
/// press reaches its `update`; the arrow's, given to `app`, opens the
/// popover. `None` when neither.
fn part_pressed(app: &mut Signex, sent: Vec<Message>) -> Option<Part> {
    let mut part = None;
    for message in sent {
        let (ours, body) = match &message {
            Message::Extension(ext) => (
                ext.view() == Some(SPLIT),
                ext.payload::<TitleBarBodyPressed>().is_some(),
            ),
            _ => (false, false),
        };
        if !ours {
            continue;
        }
        if body {
            part = Some(Part::Body);
            continue;
        }
        let _ = app.update(message);
        if app.extensions.open_title_bar_item() == Some(SPLIT) {
            part = Some(Part::Arrow);
        }
    }
    part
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

/// The rows of item `index`'s top and bottom hairline, read with the item
/// off: an item that is on draws no outline (#4171), in the same frame.
fn frame_rows_off(app: &Signex, on: &AtomicBool, index: usize) -> (usize, usize) {
    let was = on.swap(false, Ordering::SeqCst);
    let pixels = strip_pixels(app);
    let (edge, _) = frame_colours(app, strip_colour(app, &pixels), false);
    let rows = frame_rows(&pixels, probe_column(app, index), edge);
    on.store(was, Ordering::SeqCst);
    rows
}

/// Item `index`, whose frame is `rows` (top and bottom), is one frame: its
/// top row in `edge` runs unbroken between the rounded corners, its height
/// is [`SHAPED_H`], and two rows in it is `fill` from side to side, but for
/// the columns in `skip`.
fn assert_one_frame(
    app: &Signex,
    pixels: &[u8],
    (index, (top, bottom)): (usize, (usize, usize)),
    (edge, fill): ([u8; 3], [u8; 3]),
    skip: std::ops::Range<usize>,
    what: &str,
) {
    let (left, right) = span(app, index);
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
        let (app, on) = app(id);
        let pixels = strip_pixels(&app);
        let colours = frame_colours(&app, strip_colour(&app, &pixels), false);
        for (index, what) in [(1, "content"), (3, "press-only")] {
            let what = format!("{id:?} {what}");
            let frame = (index, frame_rows_off(&app, &on, index));
            assert_one_frame(&app, &pixels, frame, colours, 0..0, &what);
        }
    }
}

/// Off, the split item is one outline with a divider; on (#4171), the
/// selected fill alone with no outline round it, the divider kept.
#[test]
fn a_split_item_is_one_outline_with_a_divider_off_and_on() {
    for id in THEMES {
        let (app, on) = app(id);
        let rows = frame_rows_off(&app, &on, 2);
        for lit in [false, true] {
            on.store(lit, Ordering::SeqCst);
            let pixels = strip_pixels(&app);
            let (edge, fill) = frame_colours(&app, strip_colour(&app, &pixels), lit);
            // On, the frame's top row is the fill: no outline.
            let rim = if lit { fill } else { edge };
            let divider = divider_columns(&app);
            let what = format!("{id:?} split, on {lit}");
            let frame = (2, rows);
            assert_one_frame(&app, &pixels, frame, (rim, fill), divider.clone(), &what);
            let line = divider.clone().map(|x| at(&pixels, x, rows.0 + 2));
            assert!(
                line.clone().any(|got| !near(got, fill)),
                "{what}: no divider between body and arrow: {:?}",
                line.collect::<Vec<_>>()
            );
        }
    }
}

/// Off and on, in both themes and both selected looks: the part under the
/// pointer takes the part hover (on, `selected_hover` over the selected
/// fill, never the plain hover), hovered and while pressed, the other part
/// keeps the frame's fill, and the press and release send that part's
/// message.
#[test]
fn hover_and_press_show_on_the_part_under_the_pointer_only() {
    for id in THEMES {
        for look in LOOKS {
            for lit in [false, true] {
                // Each on a fresh app: the arrow's press opens the popover.
                for part in [Part::Body, Part::Arrow] {
                    hover_and_press(id, look, lit, part);
                }
            }
        }
    }
}

/// One case of [`hover_and_press_show_on_the_part_under_the_pointer_only`]:
/// the split item in theme `id` and `look`, on while `lit`, pointed at and
/// pressed on `part`.
fn hover_and_press(id: ThemeId, look: SelectedSegmentLook, lit: bool, part: Part) {
    let tokens = look.apply(id, theme_tokens(id));
    let (mut app, on) = app_in(tokens);
    on.store(lit, Ordering::SeqCst);
    let pixels = strip_pixels(&app);
    let (_, fill) = frame_colours(&app, strip_colour(&app, &pixels), lit);
    let hover = rgb(composite_over(part_hover(&tokens, lit), color_of(fill)));
    let plain = rgb(composite_over(ti(tokens.hover), color_of(fill)));
    let (_, right) = span(&app, 2);
    let (top, _) = frame_rows_off(&app, &on, 2);
    let y = top + 3;
    let body = (right - ARROW_W - 4.0) as usize;
    let arrow = (right - ARROW_W + 3.0) as usize;
    let (pointer, rest) = match part {
        Part::Body => (body, arrow),
        Part::Arrow => (arrow, body),
    };
    let what = format!("{id:?} {look:?} on {lit} at {part:?}");
    // By design an on item whose selected hover is its own fill (the accent
    // look) shows no hover, as a square item that is on: the pixel checks
    // below then only show the plain hover is gone, and the press check
    // carries the case.
    let shows_hover = !near(hover, fill);
    assert!(
        shows_hover || lit,
        "{what}: an off item must show its hover"
    );
    let left = iced::mouse::Button::Left;
    let mut capture = Capture::new(chrome(&app), Size::new(WIDTH, HEIGHT));
    let _ = capture.move_to(iced::Point::new(pointer as f32 + 0.5, y as f32 + 0.5));
    let hovered = capture.pixels();
    let mut sent = capture.send(&[iced::Event::Mouse(iced::mouse::Event::ButtonPressed(left))]);
    let pressed = capture.pixels();
    sent.extend(capture.send(&[iced::Event::Mouse(iced::mouse::Event::ButtonReleased(left))]));
    drop(capture);
    for (state, shown) in [("hovered", &hovered), ("pressed", &pressed)] {
        let (got, other) = (at(shown, pointer, y), at(shown, rest, y));
        assert!(
            near(got, hover),
            "{what} {state}: {got:?}, not the part hover {hover:?}"
        );
        if lit && !near(hover, plain) {
            assert!(!near(got, plain), "{what} {state}: the plain hover");
        }
        assert!(
            near(other, fill),
            "{what} {state}: the other part is {other:?}, not {fill:?}"
        );
    }
    assert_eq!(part_pressed(&mut app, sent), Some(part), "{what}");
}

/// While its popover is open, an on item's arrow shows the part hover over
/// the selected fill, not the plain hover, in both themes and looks.
#[test]
fn an_on_items_open_arrow_takes_the_selected_hover() {
    for id in THEMES {
        for look in LOOKS {
            let (mut app, on) = app_in(look.apply(id, theme_tokens(id)));
            on.store(true, Ordering::SeqCst);
            let tokens = app.document_view.panel_ctx.tokens;
            let before = strip_pixels(&app);
            let strip = strip_colour(&app, &before);
            let (_, fill) = frame_colours(&app, strip, true);
            let (_, right) = span(&app, 2);
            let (top, _) = frame_rows_off(&app, &on, 2);
            let (x, y) = ((right - ARROW_W + 3.0) as usize, top + 3);
            let press = iced::Point::new(x as f32 + 0.5, y as f32 + 0.5);
            let window = Size::new(WIDTH, HEIGHT);
            let sent = messages_on_click_at(chrome(&app), window, None, press);
            assert_eq!(part_pressed(&mut app, sent), Some(Part::Arrow));
            // The look under test, whatever the update synced.
            app.document_view.panel_ctx.tokens = tokens;
            let open = rgb(composite_over(part_hover(&tokens, true), color_of(fill)));
            // In the accent look the selected hover is the fill itself: an
            // open arrow on an on item shows no change, by design.
            if near(open, fill) {
                let got = at(&strip_pixels(&app), x, y);
                assert!(
                    near(got, fill),
                    "{id:?} {look:?}: the open arrow is {got:?}"
                );
                continue;
            }
            let got = at(&strip_pixels(&app), x, y);
            assert!(
                near(got, open),
                "{id:?} {look:?}: the open arrow is {got:?}, not {open:?}"
            );
        }
    }
}

/// The parts fill the whole frame: a press on the arrow's outer column, on
/// the divider's column and on the frame's top row reaches the part there.
#[test]
fn every_pixel_of_the_frame_takes_a_press() {
    for id in THEMES {
        let (app, _) = app(id);
        let pixels = strip_pixels(&app);
        let (edge, _) = frame_colours(&app, strip_colour(&app, &pixels), false);
        let (left, right) = span(&app, 2);
        let (top, bottom) = frame_rows(&pixels, probe_column(&app, 2), edge);
        let middle = (top + bottom) as f32 / 2.0 + 0.5;
        let top = top as f32 + 0.5;
        let bottom = bottom as f32 + 0.5;
        let divider = right - ARROW_W + 0.5;
        let spots = [
            (Part::Arrow, right - 0.5, middle, "the arrow's outer column"),
            (Part::Arrow, divider, middle, "the divider's column"),
            (
                Part::Arrow,
                right - ARROW_W / 2.0,
                top,
                "the arrow's top row",
            ),
            (
                Part::Arrow,
                right - ARROW_W / 2.0,
                bottom,
                "the arrow's bottom row",
            ),
            (Part::Body, left + 0.5, middle, "the body's outer column"),
            (Part::Body, right - ARROW_W - 4.0, top, "the body's top row"),
        ];
        for (part, x, y, what) in spots {
            let (mut app, _) = self::app(id);
            let point = iced::Point::new(x, y);
            let sent = messages_on_click_at(chrome(&app), Size::new(WIDTH, HEIGHT), None, point);
            assert_eq!(
                part_pressed(&mut app, sent),
                Some(part),
                "{id:?}: {what} at {point:?}"
            );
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
