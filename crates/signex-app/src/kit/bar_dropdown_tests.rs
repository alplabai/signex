//! #3328: an Active Bar dropdown card is placed by its laid-out width, not
//! by an estimate, so a card wider than the old 220 px guess stays on the
//! canvas and a narrower one stays under its trigger.

use iced::advanced::widget::Id;
use iced::widget::{Space, container};
use iced::{Element, Length, Rectangle, Size, Widget as _};

use super::bar_dropdown;
use crate::active_bar::{BarSpan, PANEL_EDGE_MARGIN};
use crate::layout_probe::lay_out_containers;

const WINDOW: Size = Size::new(1366.0, 768.0);
/// The canvas between open docks in that window.
const SPAN: BarSpan = BarSpan {
    x: 245.0,
    width: 816.0,
    window_width: 1366.0,
};
const TOP: f32 = 96.0;
const CARD_ID: &str = "kit.bar_dropdown.test_card";
/// The width the dropdowns used to assume for a content-sized card.
const OLD_ESTIMATE: f32 = 220.0;

fn card(width: f32) -> Element<'static, ()> {
    container::<_, iced::Theme>(Space::new())
        .id(Id::new(CARD_ID))
        .width(Length::Fixed(width))
        .height(Length::Fixed(40.0))
        .boxed()
}

/// Where a card `width` wide lands under the trigger at `trigger_x`.
fn laid_out(width: f32, trigger_x: f32) -> Rectangle {
    let dropdown = Element::from(bar_dropdown(card(width), SPAN, trigger_x, TOP));
    lay_out_containers(dropdown, WINDOW)
        .into_iter()
        .find(|(id, _)| *id == Id::new(CARD_ID))
        .map(|(_, bounds)| bounds)
        .expect("the card")
}

fn span_right() -> f32 {
    SPAN.x + SPAN.width
}

/// A 300 px card under a trigger 100 px from the canvas's right edge moves
/// left by its own width, not by the old estimate, and ends on the canvas.
#[test]
fn a_card_wider_than_the_estimate_stays_on_the_canvas() {
    let trigger = span_right() - 100.0;
    let at = laid_out(300.0, trigger);
    assert_eq!(at.width, 300.0, "the card keeps its own width");
    assert_eq!(at.x, SPAN.panel_x(trigger, 300.0));
    assert_ne!(
        at.x,
        SPAN.panel_x(trigger, OLD_ESTIMATE),
        "placed by the estimate"
    );
    assert!(
        at.x + at.width <= span_right() - PANEL_EDGE_MARGIN,
        "{at:?} runs past the canvas's right edge {}",
        span_right()
    );
    assert!(at.x >= SPAN.x, "{at:?} starts left of the canvas");
    assert_eq!(at.y, TOP);
}

/// A 150 px card with room beside it sits at its trigger.
#[test]
fn a_narrow_card_sits_at_its_trigger() {
    let trigger = SPAN.x + 155.0;
    let at = laid_out(150.0, trigger);
    assert_eq!(at.x, trigger);
    assert_eq!(at.y, TOP);
}

/// A narrow card near the right edge moves in only as far as its own width
/// needs, less than the estimate would move it.
#[test]
fn a_narrow_card_near_the_right_edge_moves_by_its_own_width() {
    let trigger = span_right() - 100.0;
    let at = laid_out(150.0, trigger);
    assert_eq!(at.x, span_right() - 150.0 - PANEL_EDGE_MARGIN);
    assert!(at.x > SPAN.panel_x(trigger, OLD_ESTIMATE), "{at:?}");
}

/// A card wider than the canvas starts at the canvas's left edge.
#[test]
fn a_card_wider_than_the_canvas_starts_at_its_left_edge() {
    let at = laid_out(SPAN.width + 84.0, SPAN.x + 400.0);
    assert_eq!(at.x, SPAN.x);
}
