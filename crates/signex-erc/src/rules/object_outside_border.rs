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

use signex_types::schematic::{Aabb, SelectedKind};

use super::layout_objects::{Owners, text_item};
use crate::context::{ErcContext, ErcWire};
use crate::diagnostic::Diagnostic;
use crate::layout::BorderObject;
use crate::{LayoutText, RuleKind, sel};

const OUTSIDE: &str = "extends outside the sheet border";

/// Which pass of the rule reports an object; the passes run in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pass {
    Bodies,
    Wires,
    Labels,
}

/// The pass that reports an object of `kind`; `None` for a kind the border
/// test does not check. Exhaustive, so a new kind must be placed here.
fn pass_of(kind: SelectedKind) -> Option<Pass> {
    match kind {
        SelectedKind::Symbol => Some(Pass::Bodies),
        SelectedKind::Wire => Some(Pass::Wires),
        SelectedKind::Label => Some(Pass::Labels),
        SelectedKind::Bus
        | SelectedKind::BusEntry
        | SelectedKind::Junction
        | SelectedKind::NoConnect
        | SelectedKind::NoErcDirective
        | SelectedKind::SheetPin
        | SelectedKind::TextNote
        | SelectedKind::ChildSheet
        | SelectedKind::Drawing
        | SelectedKind::Directive
        | SelectedKind::SymbolRefField
        | SelectedKind::SymbolValField
        | SelectedKind::SymbolParamField
        | SelectedKind::HarnessConnector
        | SelectedKind::HarnessEntry
        | SelectedKind::HarnessWire => None,
    }
}

pub(crate) fn object_outside_border(ctx: &ErcContext, out: &mut Vec<Diagnostic>) {
    let Some(border) = ctx.layout.inner_border else {
        return;
    };
    let owners = Owners::of(ctx);
    let ends = ctx.wires.iter().map(|w| (w.uuid, w.start, w.end));
    let objects = &ctx.layout.border_objects(ends);
    let in_pass =
        move |pass: Pass| (objects.iter()).filter(move |o| pass_of(o.item.kind) == Some(pass));

    for object in in_pass(Pass::Bodies).filter(|o| o.is_outside(&border)) {
        let id = object.item.uuid;
        let message = format!("Part '{}' {OUTSIDE}", owners.part_name(id));
        let at = owners.part_anchor(id, &object.bounds);
        out.push(
            Diagnostic::new(RuleKind::ObjectOutsideBorder, message, at)
                .with_primary(sel(id, SelectedKind::Symbol)),
        );
    }
    // `border_objects` gives one object per wire, in the order given: zip
    // them back to their wires.
    for (object, wire) in in_pass(Pass::Wires).zip(&ctx.wires) {
        debug_assert_eq!(object.item.uuid, wire.uuid, "wires out of order");
        out.extend(wire_finding(object, wire, &border));
    }
    for object in in_pass(Pass::Labels).filter(|o| o.is_outside(&border)) {
        let key = (object.item.uuid, LayoutText::Label);
        let message = format!("{} {OUTSIDE}", owners.text_subject(key));
        let at = owners.text_anchor(key, &object.bounds);
        out.push(
            Diagnostic::new(RuleKind::ObjectOutsideBorder, message, at)
                .with_primary(text_item(key)),
        );
    }
}

/// The finding of `wire` (its border object `object`) when it lies outside
/// `border`, sitting on its first end outside. Its box holds both ends
/// exactly when both are inside, so the end test is the box test.
fn wire_finding(object: &BorderObject, wire: &ErcWire, border: &Aabb) -> Option<Diagnostic> {
    if !object.is_outside(border) {
        return None;
    }
    let (start, end) = (wire.start, wire.end);
    let at = [start, end].into_iter().find(|p| !border.holds_point(p))?;
    let message = format!(
        "Wire from ({:.3}, {:.3}) to ({:.3}, {:.3}) mm {OUTSIDE}",
        start.x, start.y, end.x, end.y
    );
    Some(
        Diagnostic::new(RuleKind::ObjectOutsideBorder, message, at)
            .with_primary(sel(wire.uuid, SelectedKind::Wire)),
    )
}
