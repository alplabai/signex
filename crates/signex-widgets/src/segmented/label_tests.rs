//! Every segment's label is drawn in full in every selection state (#3907),
//! checked on the pixels of the software renderer with the app's own fonts:
//! an ellipsis shows only in what is drawn.

use super::*;
use iced::advanced::renderer::{self, Headless as _};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Widget as _, layout};
use iced::{Pixels, Rectangle, Size, mouse};

const W: u32 = 400;
const H: u32 = 60;

/// The text sizes the app draws a segmented control at, and those around.
const TEXT_SIZES: [f32; 6] = [10.0, 11.0, 12.0, 13.0, 14.0, 15.0];

const SWITCHES: [[&str; 2]; 4] = [
    ["Assistant", "Agent"],
    ["Nets", "Net Classes"],
    ["Schematic", "Board"],
    ["Polygons", "Vias"],
];

fn sample(text: &str) -> Label<'static> {
    crate::raw(text.to_owned())
}

fn load_app_fonts() {
    let mut fonts = iced::advanced::graphics::text::font_system()
        .write()
        .expect("the font system");
    for face in [
        include_bytes!("../../../signex-app/assets/fonts/Inter-Regular.ttf").as_slice(),
        include_bytes!("../../../signex-app/assets/fonts/Inter-Medium.ttf").as_slice(),
    ] {
        fonts.load_font(std::borrow::Cow::Borrowed(face));
    }
}

/// How much black ink `element` leaves on white, in fully black pixels.
fn ink(mut element: Element<'_, usize>) -> f32 {
    let mut renderer = iced::futures::executor::block_on(iced::Renderer::new(
        renderer::Settings {
            font: crate::ui_font::regular(),
            text_size: Pixels(12.0),
            ..renderer::Settings::default()
        },
        Some("vello-cpu"),
    ))
    .expect("the software renderer needs no device");
    let window = Size::new(W as f32, H as f32);
    let viewport = Rectangle::with_size(window);
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, window),
    );
    iced::advanced::Renderer::reset(&mut renderer, viewport);
    element.draw(
        &tree,
        &mut renderer,
        &Theme::Light,
        &renderer::Style {
            text_color: Color::BLACK,
            ..renderer::Style::default()
        },
        Layout::new(tree.size),
        mouse::Cursor::Unavailable,
        &viewport,
    );
    let pixels = renderer.screenshot(Size::new(W, H), 1.0, Color::WHITE);
    let dark = |pixel: &[u8]| f32::from(255 - pixel[0]) / 255.0;
    pixels.chunks_exact(4).map(dark).sum()
}

/// A control that leaves ink only where its selected label is drawn.
fn only_the_selected_label_shows(text_size: f32) -> SegmentedStyle {
    SegmentedStyle::new(
        Color::WHITE,
        Color::WHITE,
        Color::TRANSPARENT,
        Color::WHITE,
        Color::BLACK,
        text_size,
    )
}

#[test]
fn the_selected_label_is_drawn_in_full_at_every_size() {
    load_app_fonts();
    let mut cut = Vec::new();
    for text_size in TEXT_SIZES {
        for labels in SWITCHES {
            for (selected, label) in labels.into_iter().enumerate() {
                let whole = text(sample(label))
                    .size(text_size)
                    .color(Color::BLACK)
                    .font(segment_font(true))
                    .wrapping(iced::widget::text::Wrapping::None);
                let whole = ink(whole.boxed());
                let options = labels.into_iter().map(sample).enumerate();
                let style = only_the_selected_label_shows(text_size);
                let drawn = ink(segmented(options, selected, style, |index| index));
                assert!(whole > 1.0, "{label} leaves ink");
                // The same glyphs may land on other subpixels.
                if (drawn - whole).abs() > 0.05 * whole {
                    cut.push(format!("{label} at {text_size}: {drawn:.1} of {whole:.1}"));
                }
            }
        }
    }
    assert!(cut.is_empty(), "cut labels: {cut:#?}");
}
