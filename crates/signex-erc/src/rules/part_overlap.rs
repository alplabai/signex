//! Rule: PartOverlap (#3665). Two symbol bodies overlap as drawn. The bodies
//! are the layout's (`ErcContext::layout`, measured by the caller); bodies
//! that only touch do not overlap. Each pair is one finding, the pair in
//! uuid order, at the middle of the area the two share.

use signex_types::schematic::SelectedKind;

use super::layout_objects::{Owners, centre, shared_area};
use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;
use crate::{RuleKind, sel};

pub(crate) fn part_overlap(ctx: &ErcContext, out: &mut Vec<Diagnostic>) {
    let owners = Owners::of(ctx);
    let bodies: Vec<_> = ctx.layout.symbol_bodies.iter().collect();
    for (i, &(&a, a_body)) in bodies.iter().enumerate() {
        for &(&b, b_body) in &bodies[i + 1..] {
            let Some(shared) = shared_area(a_body, b_body) else {
                continue;
            };
            let message = format!(
                "Parts '{}' and '{}' overlap",
                owners.part_name(a),
                owners.part_name(b)
            );
            out.push(
                Diagnostic::new(RuleKind::PartOverlap, message, centre(&shared))
                    .with_primary(sel(a, SelectedKind::Symbol))
                    .with_peer(sel(b, SelectedKind::Symbol)),
            );
        }
    }
}
