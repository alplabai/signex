//! Rule: TextOverlap (#3665). A label's or a part field's (reference,
//! value) text box overlaps a symbol body, or another label's or part
//! field's text box, as drawn. Boxes that only touch do not overlap.
//!
//! Scope: a part's own reference and value are never checked against its own
//! body or against each other; they sit on or beside it by design. Every
//! other pair is: a label over any body, a field over another part's body, a
//! text over a text of another owner. Each pair is one finding, at the first
//! text's anchor (a label's, a field's part's), the first being the one
//! earlier in the layout's (owner uuid, text) order.

use signex_types::schematic::{Aabb, SelectedItem, SelectedKind};

use super::layout_objects::{
    TextKey, part_name, shared_area, text_anchor, text_item, text_object, text_subject, text_tag,
};
use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;
use crate::{RuleKind, sel};

pub(crate) fn text_overlap(ctx: &ErcContext, out: &mut Vec<Diagnostic>) {
    let texts: Vec<(TextKey, &Aabb)> = ctx
        .layout
        .text_boxes
        .iter()
        .map(|(key, text_box)| (*key, text_box))
        .collect();
    for (i, &(key, text_box)) in texts.iter().enumerate() {
        for (&body_id, body) in &ctx.layout.symbol_bodies {
            if body_id == key.0 || shared_area(text_box, body).is_none() {
                continue;
            }
            let other = format!("the body of '{}'", part_name(ctx, body_id));
            let peer = sel(body_id, SelectedKind::Symbol);
            out.push(finding(ctx, key, text_box, other, peer, "body"));
        }
        for &(other_key, other_box) in &texts[i + 1..] {
            if other_key.0 == key.0 || shared_area(text_box, other_box).is_none() {
                continue;
            }
            let other = text_object(ctx, other_key);
            let peer = text_item(other_key);
            out.push(finding(ctx, key, text_box, other, peer, text_tag(other_key.1)));
        }
    }
}

fn finding(
    ctx: &ErcContext,
    key: TextKey,
    text_box: &Aabb,
    other: String,
    peer: SelectedItem,
    other_tag: &str,
) -> Diagnostic {
    let message = format!("{} overlaps {other}", text_subject(ctx, key));
    let at = text_anchor(ctx, key, text_box);
    Diagnostic::new(RuleKind::TextOverlap, message, at)
        .with_primary(text_item(key))
        .with_peer(peer)
        .tagged(format!("{}:{other_tag}", text_tag(key.1)))
}
