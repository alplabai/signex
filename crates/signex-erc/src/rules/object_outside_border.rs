//! Rule: ObjectOutsideBorder (#3665). A symbol body, a wire or a label's
//! text lies outside the frame's inner border, even partly; an object on
//! the border line is inside. A sheet whose layout has no inner border (it
//! draws none, or the run cannot read its template) is not checked. Unlike
//! `SymbolOutsideSheet`, which tests a symbol's anchor against the paper,
//! this tests what is drawn against the border: see `docs/ERC_RULES.md`.
//! The objects and the test are `SheetLayout::border_objects` and
//! `BorderObject::is_outside`, the ones the canvas's off-sheet cue uses
//! (#3845).
//!
//! One finding per object, at its anchor (a wire's end outside); bodies in
//! uuid order, then wires in sheet order, then labels in uuid order.

use signex_types::schematic::SelectedKind;

use super::layout_objects::{Owners, text_item};
use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;
use crate::{LayoutText, RuleKind, sel};

const OUTSIDE: &str = "extends outside the sheet border";

pub(crate) fn object_outside_border(ctx: &ErcContext, out: &mut Vec<Diagnostic>) {
    let Some(border) = ctx.layout.inner_border else {
        return;
    };
    let owners = Owners::of(ctx);
    let wires = ctx.wires.iter().map(|w| (w.uuid, w.start, w.end));
    // The wires come back one object each, in the order given.
    let mut wire_ends = ctx.wires.iter();
    for object in ctx.layout.border_objects(wires) {
        let id = object.item.uuid;
        let wire = match object.item.kind {
            SelectedKind::Wire => wire_ends.next().filter(|w| w.uuid == id),
            _ => None,
        };
        // A wire is tested end by end (its box holds both exactly when both
        // are inside), so its finding can sit on the end outside.
        if object.item.kind != SelectedKind::Wire && !object.is_outside(&border) {
            continue;
        }
        let finding = match (object.item.kind, wire) {
            (SelectedKind::Wire, Some(wire)) => {
                let (start, end) = (wire.start, wire.end);
                let Some(at) = [start, end].into_iter().find(|p| !border.holds_point(p)) else {
                    continue;
                };
                let message = format!(
                    "Wire from ({:.3}, {:.3}) to ({:.3}, {:.3}) mm {OUTSIDE}",
                    start.x, start.y, end.x, end.y
                );
                Diagnostic::new(RuleKind::ObjectOutsideBorder, message, at)
                    .with_primary(sel(id, SelectedKind::Wire))
            }
            (SelectedKind::Wire, None) => continue,
            (SelectedKind::Symbol, _) => {
                let message = format!("Part '{}' {OUTSIDE}", owners.part_name(id));
                let at = owners.part_anchor(id, &object.bounds);
                Diagnostic::new(RuleKind::ObjectOutsideBorder, message, at)
                    .with_primary(sel(id, SelectedKind::Symbol))
            }
            _ => {
                let key = (id, LayoutText::Label);
                let message = format!("{} {OUTSIDE}", owners.text_subject(key));
                let at = owners.text_anchor(key, &object.bounds);
                Diagnostic::new(RuleKind::ObjectOutsideBorder, message, at)
                    .with_primary(text_item(key))
            }
        };
        out.push(finding);
    }
}
