//! Rule: ObjectOutsideBorder (#3665). A symbol body, a wire or a label's
//! text lies outside the frame's inner border, even partly; an object on
//! the border line is inside. A sheet whose layout has no inner border (it
//! draws none, or the run cannot read its template) is not checked. Unlike
//! `SymbolOutsideSheet`, which tests a symbol's anchor against the paper,
//! this tests what is drawn against the border: see `docs/ERC_RULES.md`.
//!
//! One finding per object, at its anchor (a wire's end outside); bodies in
//! uuid order, then wires in sheet order, then labels in uuid order.

use signex_types::schematic::SelectedKind;

use super::layout_objects::{
    holds_box, holds_point, part_anchor, part_name, text_anchor, text_item, text_subject,
};
use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;
use crate::{LayoutText, RuleKind, sel};

const OUTSIDE: &str = "extends outside the sheet border";

pub(crate) fn object_outside_border(ctx: &ErcContext, out: &mut Vec<Diagnostic>) {
    let Some(border) = ctx.layout.inner_border else {
        return;
    };
    for (&id, body) in &ctx.layout.symbol_bodies {
        if holds_box(&border, body) {
            continue;
        }
        let message = format!("Part '{}' {OUTSIDE}", part_name(ctx, id));
        let at = part_anchor(ctx, id, body);
        out.push(
            Diagnostic::new(RuleKind::ObjectOutsideBorder, message, at)
                .with_primary(sel(id, SelectedKind::Symbol)),
        );
    }
    for wire in &ctx.wires {
        let ends = [wire.start, wire.end];
        let Some(end) = ends.into_iter().find(|p| !holds_point(&border, p)) else {
            continue;
        };
        let message = format!(
            "Wire from ({:.3}, {:.3}) to ({:.3}, {:.3}) mm {OUTSIDE}",
            wire.start.x, wire.start.y, wire.end.x, wire.end.y
        );
        out.push(
            Diagnostic::new(RuleKind::ObjectOutsideBorder, message, end)
                .with_primary(sel(wire.uuid, SelectedKind::Wire)),
        );
    }
    for (&key, text_box) in &ctx.layout.text_boxes {
        if key.1 != LayoutText::Label || holds_box(&border, text_box) {
            continue;
        }
        let message = format!("{} {OUTSIDE}", text_subject(ctx, key));
        let at = text_anchor(ctx, key, text_box);
        out.push(
            Diagnostic::new(RuleKind::ObjectOutsideBorder, message, at)
                .with_primary(text_item(key)),
        );
    }
}
