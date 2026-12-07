//! Rule: TitleBlockCollision (#3665). A symbol body, a wire, a label's text
//! or a part field's text overlaps the title block. An object that only
//! touches it does not, and a wire along or ending on its edge does not
//! (`segment_crosses_interior`, the wire-against-body test). A sheet whose
//! layout has no title block (it shows none, or the run cannot read its
//! template) is not checked.
//!
//! One finding per object: bodies in uuid order at the part's anchor, then
//! wires in sheet order at the wire's middle pulled into the block, then
//! texts in (owner uuid, text) order at the text's anchor.

use signex_types::schematic::{Aabb, Point, SelectedKind, segment_crosses_interior};

use super::layout_objects::{
    TOUCH_MM, part_anchor, part_name, shared_area, text_anchor, text_item, text_subject, text_tag,
};
use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;
use crate::{RuleKind, sel};

const OVER: &str = "overlaps the title block";

pub(crate) fn title_block_collision(ctx: &ErcContext, out: &mut Vec<Diagnostic>) {
    let Some(block) = ctx.layout.title_block else {
        return;
    };
    for (&id, body) in &ctx.layout.symbol_bodies {
        if shared_area(&block, body).is_none() {
            continue;
        }
        let message = format!("Part '{}' {OVER}", part_name(ctx, id));
        let at = part_anchor(ctx, id, body);
        out.push(
            Diagnostic::new(RuleKind::TitleBlockCollision, message, at)
                .with_primary(sel(id, SelectedKind::Symbol))
                .tagged("body"),
        );
    }
    let inside = block.expand(-TOUCH_MM);
    for wire in &ctx.wires {
        if !segment_crosses_interior(&inside, wire.start, wire.end) {
            continue;
        }
        let message = format!(
            "Wire from ({:.3}, {:.3}) to ({:.3}, {:.3}) mm {OVER}",
            wire.start.x, wire.start.y, wire.end.x, wire.end.y
        );
        let middle = Point::new(
            (wire.start.x + wire.end.x) / 2.0,
            (wire.start.y + wire.end.y) / 2.0,
        );
        let at = clamped(&block, middle);
        out.push(
            Diagnostic::new(RuleKind::TitleBlockCollision, message, at)
                .with_primary(sel(wire.uuid, SelectedKind::Wire)),
        );
    }
    for (&key, text_box) in &ctx.layout.text_boxes {
        if shared_area(&block, text_box).is_none() {
            continue;
        }
        let message = format!("{} {OVER}", text_subject(ctx, key));
        let at = text_anchor(ctx, key, text_box);
        out.push(
            Diagnostic::new(RuleKind::TitleBlockCollision, message, at)
                .with_primary(text_item(key))
                .tagged(text_tag(key.1)),
        );
    }
}

/// `p` pulled into `area`.
fn clamped(area: &Aabb, p: Point) -> Point {
    Point::new(
        p.x.clamp(area.min_x, area.max_x),
        p.y.clamp(area.min_y, area.max_y),
    )
}
