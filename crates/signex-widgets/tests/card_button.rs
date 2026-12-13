//! #3888: `signex_widgets::cards::card_button` is public, so a panel draws
//! a card-style action with the cards' own helper. These tests use it from
//! outside the crate and pin its size and press.

use std::rc::Rc;

use iced::Widget as _;
use iced::advanced::Widget as _;
use iced::advanced::layout::Limits;
use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Shell, renderer};
use iced::widget::Space;
use iced::{Element, Event, Font, Pixels, Point, Rectangle, Size, mouse};
use signex_widgets::button;
use signex_widgets::cards::{ButtonFace, CardMetrics, card_button};

const PRESSED: u8 = 7;
const CONTENT_WIDTH: f32 = 40.0;

fn faces() -> [ButtonFace; 3] {
    [
        Rc::new(button::primary),
        Rc::new(button::secondary),
        Rc::new(button::danger),
    ]
}

fn renderer() -> iced::Renderer {
    iced::Renderer::Secondary(iced_vello_cpu::Renderer::new(renderer::Settings {
        font: Font::DEFAULT,
        text_size: Pixels(12.0),
        ..renderer::Settings::default()
    }))
}

/// A card button of `face` around a `CONTENT_WIDTH` box at a `body` px
/// body, laid out in a 300 x 100 window: its size and the messages a left
/// click at its centre sends.
fn laid_out_and_clicked(face: &ButtonFace, body: f32) -> (Size, Vec<u8>) {
    let metrics = CardMetrics::from_text_size(body);
    let content = Space::new().width(CONTENT_WIDTH).height(8.0).boxed();
    let mut element: Element<'static, u8> = card_button(content, face, PRESSED, metrics);
    let renderer = renderer();
    let window = Size::new(300.0, 100.0);
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(&mut tree, &renderer, &Limits::new(Size::ZERO, window));
    let size = tree.size;
    let layout = Layout::new(tree.size);
    let at = Point::new(size.width / 2.0, size.height / 2.0);
    let cursor = mouse::Cursor::Available(at);
    let mut bus = Bus::new();
    for event in [
        mouse::Event::CursorMoved { position: at },
        mouse::Event::ButtonPressed(mouse::Button::Left),
        mouse::Event::ButtonReleased(mouse::Button::Left),
    ] {
        let mut shell = Shell::new(&iced::window::Headless, Waker::noop(), &mut bus);
        element.update(
            &mut tree,
            &Event::Mouse(event),
            layout,
            cursor,
            &renderer,
            &mut shell,
            &Rectangle::with_size(window),
        );
    }
    (size, bus.drain().map(|(message, _)| message).collect())
}

/// Every face: as tall as `.btn.sm`, the content plus the card's side
/// padding wide, at a 12 px and an 18 px body.
#[test]
fn a_card_button_is_btn_sm_tall_with_the_card_side_padding() {
    for body in [12.0, 18.0] {
        let m = CardMetrics::from_text_size(body);
        for face in faces() {
            let (size, _) = laid_out_and_clicked(&face, body);
            assert!((size.height - m.button_height).abs() < 1e-3, "{size:?}");
            let width = CONTENT_WIDTH + 2.0 * m.button_pad_h;
            assert!((size.width - width).abs() < 1e-3, "{size:?}");
        }
    }
}

/// A click sends the caller's message, once.
#[test]
fn a_click_on_a_card_button_sends_its_message() {
    for face in faces() {
        let (_, sent) = laid_out_and_clicked(&face, 12.0);
        assert_eq!(sent, [PRESSED]);
    }
}
