//! Seeded-failure contexts for the layout rules (#3665): a sheet whose
//! measured layout (`ErcContext::layout`) makes each rule fire once. Boxes
//! are world mm, Y down, as `signex_output::erc_layout` measures them.

use signex_types::schematic::{Aabb, LabelType, Point};
use uuid::Uuid;

use crate::context::ErcContext;
use crate::fixtures::{empty, label, symbol, wire};
use crate::{LayoutText, RuleKind};

/// The inner border of an A4 landscape sheet with a 10 mm margin.
pub(crate) const BORDER: Aabb = Aabb {
    min_x: 10.0,
    min_y: 10.0,
    max_x: 287.0,
    max_y: 200.0,
};

/// The standard title block in that border's bottom-right corner.
pub(crate) const TITLE_BLOCK: Aabb = Aabb {
    min_x: 177.0,
    min_y: 172.0,
    max_x: 287.0,
    max_y: 200.0,
};

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// The next object's uuid: rising in the order the objects are added, so
/// the rules' uuid order is the order a test adds them in.
fn next_id(c: &ErcContext) -> Uuid {
    Uuid::from_u128(0x3665_0000 + (c.symbols.len() + c.labels.len()) as u128 + 1)
}

/// A part `reference` at `at` whose body is `body`.
pub(crate) fn part(c: &mut ErcContext, reference: &str, at: Point, body: Aabb) -> Uuid {
    let id = next_id(c);
    c.symbols.push(crate::context::ErcSymbol {
        uuid: id,
        ..symbol(reference, at)
    });
    c.layout.symbol_bodies.insert(id, body);
    id
}

/// A net label `text` at `at` whose text box is `text_box`.
pub(crate) fn boxed_label(c: &mut ErcContext, text: &str, at: Point, text_box: Aabb) -> Uuid {
    let id = next_id(c);
    c.labels.push(crate::context::ErcLabel {
        uuid: id,
        ..label(text, at, LabelType::Net)
    });
    c.layout
        .text_boxes
        .insert((id, LayoutText::Label), text_box);
    id
}

/// An empty context on a sheet with the standard frame.
pub(crate) fn framed() -> ErcContext {
    let mut c = empty();
    c.layout.inner_border = Some(BORDER);
    c.layout.title_block = Some(TITLE_BLOCK);
    c
}

/// A context that makes the layout rule `kind` fire once.
pub(crate) fn context_for(kind: RuleKind) -> ErcContext {
    let mut c = framed();
    match kind {
        RuleKind::PartOverlap => {
            part(
                &mut c,
                "U1",
                pt(50.0, 50.0),
                Aabb::new(45.0, 45.0, 55.0, 55.0),
            );
            part(
                &mut c,
                "U2",
                pt(58.0, 50.0),
                Aabb::new(53.0, 45.0, 63.0, 55.0),
            );
        }
        RuleKind::TextOverlap => {
            part(
                &mut c,
                "U1",
                pt(50.0, 50.0),
                Aabb::new(45.0, 45.0, 55.0, 55.0),
            );
            boxed_label(
                &mut c,
                "SDA",
                pt(42.0, 50.0),
                Aabb::new(42.0, 48.0, 47.0, 50.0),
            );
        }
        RuleKind::ObjectOutsideBorder => {
            part(
                &mut c,
                "U1",
                pt(10.0, 55.0),
                Aabb::new(5.0, 50.0, 15.0, 60.0),
            );
        }
        RuleKind::TitleBlockCollision => {
            part(
                &mut c,
                "U1",
                pt(175.0, 170.0),
                Aabb::new(170.0, 165.0, 180.0, 175.0),
            );
        }
        RuleKind::UnnamedLabel => {
            c.wires.push(wire(pt(30.0, 30.0), pt(40.0, 30.0)));
            c.labels.push(label("  ", pt(30.0, 30.0), LabelType::Net));
        }
        _ => unreachable!("{kind:?} is not a layout rule"),
    }
    c
}
