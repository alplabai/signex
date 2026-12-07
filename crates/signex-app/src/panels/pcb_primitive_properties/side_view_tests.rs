//! #3618 (mockup row 96b): the side view of a placed via or through-hole
//! pad. A removed ring is a bare row of the kit's side view, the caption
//! under it counts and names the removed rings, and a blind via names the
//! rows outside its span.

use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use signex_widgets::property_illustration::Primitive;

use super::{SideSizes, notes, spec};
use crate::app::Signex;
use crate::kit::route_drawing::via_section_illustration;
use crate::kit::section_geometry;
use crate::panels::PanelContext;
use crate::panels::pcb_primitive_properties::SideViewFacts;
use crate::panels::pcb_primitive_properties::rows::Look;

fn context() -> PanelContext {
    let (app, _boot) = Signex::new();
    app.document_view.panel_ctx.clone()
}

fn inner(n: u8) -> CopperLayer {
    CopperLayer::Inner(InnerCopper::new(n).expect("an inner layer"))
}

/// Four copper rows, `span` drilled and `bare` rows without their ring.
fn four(span: (usize, usize), bare: &[usize]) -> SideViewFacts {
    let layers = [CopperLayer::Top, inner(1), inner(2), CopperLayer::Bottom];
    SideViewFacts {
        copper: layers.into_iter().zip([0.079, 1.4, 0.079, 0.0]).collect(),
        span,
        bare_rows: bare.to_vec(),
        depth_mm: 1.677,
        is_micro: false,
    }
}

fn sizes() -> SideSizes {
    SideSizes {
        diameter_mm: 0.6,
        row_diameters_mm: None,
        hole_mm: 0.3,
        is_pad: false,
        name: Some("Thru 1:4".into()),
        protection: None,
    }
}

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

fn said(ctx: &PanelContext, side: &SideViewFacts) -> Vec<String> {
    notes(&ctx.i18n, side)
        .into_iter()
        .map(|n| plain(&n.into_string()))
        .collect()
}

#[test]
fn one_removed_ring_is_counted_named_and_pointed_to_restore() {
    let ctx = context();
    assert_eq!(
        said(&ctx, &four((0, 3), &[1])),
        ["1 ring removed (L2). Restore it with Tools ▸ Restore Pad Shapes."]
    );
}

#[test]
fn two_removed_rings_are_counted_and_named() {
    let ctx = context();
    assert_eq!(
        said(&ctx, &four((0, 3), &[1, 2])),
        ["2 rings removed (L2, L3). Restore them with Tools ▸ Restore Pad Shapes."]
    );
}

#[test]
fn a_blind_via_names_the_rows_outside_its_span() {
    let ctx = context();
    assert_eq!(
        said(&ctx, &four((0, 1), &[])),
        ["L3 and L4 are outside the span."]
    );
}

#[test]
fn a_full_span_with_every_ring_has_no_caption() {
    let ctx = context();
    assert!(said(&ctx, &four((0, 3), &[])).is_empty());
}

/// The kit draws L2 bare and the others with their pads; the rows keep
/// their L1–L4 names (#2569) and the bare row its "ring removed" caption.
#[test]
fn the_kit_draws_l2_bare_and_the_others_with_pads() {
    let ctx = context();
    let look = Look::of(&ctx);
    let s = spec(look, &four((0, 3), &[1]), &sizes());
    assert_eq!(s.bare_rows, [1]);
    assert_eq!(s.span, (0, 3));
    assert_eq!(section_geometry(&s).pads, [0, 2, 3]);
    let names: Vec<String> = s.copper.iter().map(|c| plain(c.name.as_str())).collect();
    assert_eq!(names, ["L1", "L2", "L3", "L4"]);
    let texts: Vec<String> = via_section_illustration(&s)
        .visible_parts()
        .filter_map(|p| match &p.primitive {
            Primitive::Label(l) => Some(plain(l.text.as_str())),
            _ => None,
        })
        .collect();
    let bare = texts.iter().filter(|t| *t == "ring removed").count();
    assert_eq!(bare, 1, "{texts:?}");
}

/// A blind via's spec drills L1 and L2 only, both with their pads.
#[test]
fn a_blind_spec_drills_only_its_span() {
    let ctx = context();
    let s = spec(Look::of(&ctx), &four((0, 1), &[]), &sizes());
    assert_eq!(section_geometry(&s).pads, [0, 1]);
    assert!(s.bare_rows.is_empty());
}
