//! #3618: the side view a via or through-hole pad panel draws is linked to
//! its fields, as the panel's own cross-section was: hovering a field lights
//! the parts that show it (a via's Diameter its rings, Drill and Span the
//! barrel, Span the depth, Tented the mask, Protection the fill and caps; a
//! pad's X-Size and Layer its copper, Mask the mask, Hole the barrel). In
//! Full stack mode each ring is drawn at its own row's size, a pad's too
//! (#3635), and a pad's percentage mask opens by its share of the pad. The
//! drawing is read back from the kit's primitives.

use iced::Rectangle;
use pcb_geom::ItemRef;
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use signex_types::pcb_pad_mask::MaskValue;
use signex_types::pcb_stack::StackMode;
use signex_types::pcb_via_protection::{ViaFill, ViaProtection};
use signex_widgets::property_illustration::{
    FieldId, IllustrationHover, IllustrationMsg, Part, Primitive,
};
use uuid::Uuid;

use super::{SideSizes, spec};
use crate::app::Signex;
use crate::kit::route_drawing::{SectionGeometry, via_section_illustration};
use crate::kit::section_geometry;
use crate::panels::PanelContext;
use crate::panels::pcb_primitive_properties::drawing::{
    fixture, pad as pad_fields, via as via_fields,
};
use crate::panels::pcb_primitive_properties::rows::Look;
use crate::panels::pcb_primitive_properties::{
    LayerSizeRow, MaskSideFacts, PadFacts, PadMaskFacts, SideViewFacts, ViaFacts,
};

/// Slack for comparing drawn coordinates.
const EPS: f32 = 0.05;

fn context() -> PanelContext {
    let (app, _boot) = Signex::new();
    app.document_view.panel_ctx.clone()
}

fn inner(n: u8) -> CopperLayer {
    CopperLayer::Inner(InnerCopper::new(n).expect("an inner layer"))
}

fn layers() -> [CopperLayer; 4] {
    [CopperLayer::Top, inner(1), inner(2), CopperLayer::Bottom]
}

fn side() -> SideViewFacts {
    SideViewFacts {
        copper: layers().into_iter().zip([0.079, 1.4, 0.079, 0.0]).collect(),
        span: (0, 3),
        bare_rows: Vec::new(),
        depth_mm: 1.6,
        is_micro: false,
    }
}

/// One through via, 0.6 / 0.3, on four rows, with `protection`.
fn via(protection: ViaProtection) -> ViaFacts {
    ViaFacts {
        common: fixture::common(vec![ItemRef::Via(Uuid::from_u128(1))]),
        x: None,
        y: None,
        diameter: Some(0.6),
        hole: Some(0.3),
        span: None,
        span_ends: (None, None),
        layers: Vec::new(),
        locked: Some(false),
        mode: None,
        layer_sizes: Vec::new(),
        top: MaskSideFacts::default(),
        bottom: MaskSideFacts::default(),
        from_hole_edge: Some(false),
        types: Vec::new(),
        via_type: None,
        type_size: None,
        overridden: Some(false),
        overridden_sizes: None,
        protection: Some(protection),
        drill_pair: None,
        finished_hole: None,
        min_drill: None,
        reaches: (true, true),
        view_layer: None,
        side: Some(side()),
    }
}

/// A plated through-hole pad 1.7 across with a 1.0 hole.
fn th_pad() -> PadFacts {
    let rule = PadMaskFacts {
        manual: Some(false),
        value: Some(MaskValue::ZERO),
        editable: true,
    };
    PadFacts {
        common: fixture::common(vec![ItemRef::Pad {
            footprint: Uuid::from_u128(1),
            pad: Uuid::from_u128(2),
        }]),
        designator: Some("1".into()),
        layer: None,
        x: None,
        y: None,
        rotation: None,
        size_x: Some(1.7),
        size_y: Some(1.7),
        hole: Some(1.0),
        has_hole: true,
        shape: None,
        shapes: Vec::new(),
        mode: None,
        layer_sizes: Vec::new(),
        component_designator: Some("J2".into()),
        plated: Some(true),
        paste_mask: rule,
        solder_mask: rule,
        side: Some(side()),
    }
}

/// The side view a panel draws, read back.
struct Drawn {
    g: SectionGeometry,
    parts: Vec<Part>,
}

impl Drawn {
    fn of(side: &SideViewFacts, sizes: &SideSizes) -> Self {
        let ctx = context();
        let s = spec(Look::of(&ctx), side, sizes);
        Self {
            g: section_geometry(&s),
            parts: via_section_illustration(&s)
                .visible_parts()
                .cloned()
                .collect(),
        }
    }

    fn of_via(f: &ViaFacts) -> Self {
        let sizes = SideSizes::of_via(f).expect("shared sizes");
        Self::of(f.side.as_ref().expect("a side view"), &sizes)
    }

    fn of_pad(f: &PadFacts) -> Self {
        let sizes = SideSizes::of_pad(f).expect("shared sizes");
        Self::of(f.side.as_ref().expect("a side view"), &sizes)
    }

    fn vx(&self) -> f32 {
        self.g.via_x[0]
    }

    /// The parts hovering `field` lights.
    fn lit(&self, field: &FieldId) -> Vec<&Part> {
        let mut hover = IllustrationHover::default();
        hover.update(IllustrationMsg::FieldHovered(field.clone()));
        self.parts
            .iter()
            .filter(|p| hover.is_part_highlighted(p))
            .collect()
    }

    /// The ring on `row`: a thin rect centred on the via and the row.
    fn ring_on(&self, row: usize, part: &Part) -> Option<Rectangle> {
        let Primitive::Rect { rect } = part.primitive else {
            return None;
        };
        let y = self.g.rows_y[row];
        let centred = (rect.x + rect.width / 2.0 - self.vx()).abs() < EPS;
        let on_row = (rect.y + rect.height / 2.0 - y).abs() < EPS && rect.height < 6.0;
        (centred && on_row).then_some(rect)
    }

    /// The ring rects of `row`.
    fn rings(&self, row: usize) -> Vec<Rectangle> {
        self.parts
            .iter()
            .filter_map(|p| self.ring_on(row, p))
            .collect()
    }

    /// Whether `part` is a ring on a row of the span.
    fn is_ring(&self, part: &Part) -> bool {
        self.g
            .pads
            .iter()
            .any(|&row| self.ring_on(row, part).is_some())
    }

    /// Whether `part` is a wall of the barrel.
    fn is_barrel_wall(&self, part: &Part) -> bool {
        let Primitive::Line { from, to } = part.primitive else {
            return false;
        };
        let (top, bottom) = self.g.barrel;
        let on_edge = [self.vx() - self.g.hole_half, self.vx() + self.g.hole_half]
            .iter()
            .any(|x| (from.x - x).abs() < EPS && (to.x - x).abs() < EPS);
        on_edge && (from.y - top).abs() < EPS && (to.y - bottom).abs() < EPS
    }

    /// Whether `part` is the depth's dimension line.
    fn is_depth(&self, part: &Part) -> bool {
        let Primitive::Callout(c) = &part.primitive else {
            return false;
        };
        let (top, bottom) = self.g.barrel;
        (c.from.x - self.g.depth_x).abs() < EPS
            && (c.from.y - top).abs() < EPS
            && (c.to.y - bottom).abs() < EPS
    }

    /// Whether `part` is a line of the top face's mask.
    fn is_top_mask(&self, part: &Part) -> bool {
        let Primitive::Line { from, to } = part.primitive else {
            return false;
        };
        let y = self.g.mask_y.0;
        (from.y - y).abs() < EPS && (to.y - y).abs() < EPS
    }

    /// Whether `part` is the fill through the whole hole.
    fn is_fill(&self, part: &Part) -> bool {
        let Primitive::Rect { rect } = part.primitive else {
            return false;
        };
        let (top, bottom) = self.g.barrel;
        (rect.width - 2.0 * self.g.hole_half).abs() < EPS
            && (rect.y - top).abs() < EPS
            && (rect.y + rect.height - bottom).abs() < EPS
    }
}

/// Filled with resin, capped and tented on top: every part the via's
/// fields show is drawn.
fn protected() -> ViaProtection {
    ViaProtection {
        fill: ViaFill::Resin,
        capped: true,
        tented_top: true,
        ..ViaProtection::default()
    }
}

#[test]
fn hovering_a_vias_diameter_lights_its_rings() {
    let d = Drawn::of_via(&via(protected()));
    let lit = d.lit(&via_fields::DIAMETER);
    assert!(lit.iter().any(|p| d.is_ring(p)), "{lit:?}");
}

#[test]
fn hovering_a_vias_drill_lights_the_barrel() {
    let d = Drawn::of_via(&via(protected()));
    let lit = d.lit(&via_fields::DRILL);
    assert!(lit.iter().any(|p| d.is_barrel_wall(p)), "{lit:?}");
}

#[test]
fn hovering_a_vias_span_lights_the_barrel_and_the_depth() {
    let d = Drawn::of_via(&via(protected()));
    let lit = d.lit(&via_fields::SPAN);
    assert!(lit.iter().any(|p| d.is_barrel_wall(p)), "{lit:?}");
    assert!(lit.iter().any(|p| d.is_depth(p)), "{lit:?}");
}

#[test]
fn hovering_a_vias_tented_lights_the_mask() {
    let d = Drawn::of_via(&via(protected()));
    let lit = d.lit(&via_fields::TENT);
    assert!(lit.iter().any(|p| d.is_top_mask(p)), "{lit:?}");
}

#[test]
fn hovering_a_vias_protection_lights_the_fill() {
    let d = Drawn::of_via(&via(protected()));
    let lit = d.lit(&via_fields::PROTECTION);
    assert!(lit.iter().any(|p| d.is_fill(p)), "{lit:?}");
}

#[test]
fn hovering_a_pads_size_and_layer_lights_its_copper() {
    let d = Drawn::of_pad(&th_pad());
    for field in [pad_fields::SIZE_X, pad_fields::LAYER] {
        let lit = d.lit(&field);
        assert!(lit.iter().any(|p| d.is_ring(p)), "{field:?}: {lit:?}");
    }
}

#[test]
fn hovering_a_pads_mask_lights_the_mask() {
    let d = Drawn::of_pad(&th_pad());
    let lit = d.lit(&pad_fields::MASK);
    assert!(lit.iter().any(|p| d.is_top_mask(p)), "{lit:?}");
}

#[test]
fn hovering_a_pads_hole_lights_the_barrel() {
    let d = Drawn::of_pad(&th_pad());
    let lit = d.lit(&pad_fields::HOLE);
    assert!(lit.iter().any(|p| d.is_barrel_wall(p)), "{lit:?}");
}

/// A via in Full stack mode whose L2 ring is 0.9 and the others 0.6.
fn full_stack_via() -> ViaFacts {
    let mut f = via(ViaProtection::default());
    f.mode = Some(StackMode::Full);
    f.layer_sizes = (layers().into_iter().zip([0.6, 0.9, 0.6, 0.6]))
        .map(|(layer, x)| LayerSizeRow {
            layer,
            label: String::new(),
            x: Some(x),
            y: None,
        })
        .collect();
    f
}

/// In Full stack mode each copper row's ring is drawn at that row's own
/// size, as the panel's cross-section drew it: a larger L2 ring is wider.
#[test]
fn a_full_stack_draws_each_ring_at_its_rows_size() {
    let d = Drawn::of_via(&full_stack_via());
    let width = |row: usize| {
        let rings = d.rings(row);
        assert_eq!(rings.len(), 1, "row {row}: {rings:?}");
        rings[0].width
    };
    let (l1, l2, l3) = (width(0), width(1), width(2));
    assert!(l2 > l1 + 1.0, "L2 {l2} wider than L1 {l1}");
    assert!(l2 > l3 + 1.0, "L2 {l2} wider than L3 {l3}");
    assert!((l1 - l3).abs() < EPS, "L1 {l1} and L3 {l3} alike");
}

/// A removed ring stays bare at any size its row has.
#[test]
fn a_bare_row_stays_bare_in_a_full_stack() {
    let mut f = full_stack_via();
    if let Some(side) = f.side.as_mut() {
        side.bare_rows = vec![1];
    }
    let d = Drawn::of_via(&f);
    assert!(d.rings(1).is_empty(), "{:?}", d.rings(1));
    assert_eq!(d.rings(0).len(), 1);
}

impl Drawn {
    /// The gap the top face's mask leaves round the via; `None` when the
    /// mask is closed or missing.
    fn top_opening(&self) -> Option<f32> {
        let vx = self.vx();
        let ends: Vec<(f32, f32)> = (self.parts.iter())
            .filter(|p| self.is_top_mask(p))
            .filter_map(|p| match p.primitive {
                Primitive::Line { from, to } => Some((from.x.min(to.x), from.x.max(to.x))),
                _ => None,
            })
            .collect();
        let left = ends
            .iter()
            .map(|e| e.1)
            .filter(|&x| x <= vx)
            .reduce(f32::max)?;
        let right = ends
            .iter()
            .map(|e| e.0)
            .filter(|&x| x >= vx)
            .reduce(f32::min)?;
        Some(right - left)
    }
}

/// A through-hole pad whose solder mask expansion is `value`.
fn pad_masked(value: MaskValue) -> PadFacts {
    let mut f = th_pad();
    f.solder_mask = PadMaskFacts {
        manual: Some(true),
        value: Some(value),
        editable: true,
    };
    f
}

/// #3635: a percentage expansion opens the mask by that share of the pad,
/// not by the rule's nominal opening: +20 % of a 1.7 pad moves each edge
/// out 0.17, the same opening a 0.17 length draws, and wider than the rule.
#[test]
fn a_percentage_mask_opens_by_its_share_of_the_pad() {
    let percent = Drawn::of_pad(&pad_masked(MaskValue::Percent { pct: 20.0 }));
    let length = Drawn::of_pad(&pad_masked(MaskValue::Length { mm: 0.17 }));
    let rule = Drawn::of_pad(&th_pad());
    let at = |d: &Drawn| d.top_opening().expect("the top face opens");
    let (p, l, r) = (at(&percent), at(&length), at(&rule));
    assert!((p - l).abs() < EPS, "20 % {p} opens as 0.17 mm {l}");
    assert!(p > r + 1.0, "20 % {p} wider than the rule {r}");
}

/// #3635: a through-hole pad sized per layer (Full stack) draws each copper
/// row at that layer's X-Size, as a via does: a larger L2 is wider.
#[test]
fn a_pad_sized_per_layer_draws_each_ring_at_its_rows_size() {
    let mut f = th_pad();
    f.mode = Some(StackMode::Full);
    f.layer_sizes = (layers().into_iter().zip([1.7, 2.4, 1.7, 1.7]))
        .map(|(layer, x)| LayerSizeRow {
            layer,
            label: String::new(),
            x: Some(x),
            y: Some(x),
        })
        .collect();
    let d = Drawn::of_pad(&f);
    let width = |row: usize| {
        let rings = d.rings(row);
        assert_eq!(rings.len(), 1, "row {row}: {rings:?}");
        rings[0].width
    };
    let (l1, l2, l4) = (width(0), width(1), width(3));
    assert!(l2 > l1 + 1.0, "L2 {l2} wider than L1 {l1}");
    assert!((l1 - l4).abs() < EPS, "L1 {l1} and L4 {l4} alike");
}

/// Top-Middle-Bottom rows of `top`, `middle` and `bottom` (the Middle row
/// on the first inner layer, as the panel lists it).
fn top_middle_bottom(top: f64, middle: f64, bottom: f64) -> Vec<LayerSizeRow> {
    let [l1, l2, _, l4] = layers();
    [(l1, top), (l2, middle), (l4, bottom)]
        .into_iter()
        .map(|(layer, x)| LayerSizeRow {
            layer,
            label: String::new(),
            x: Some(x),
            y: Some(x),
        })
        .collect()
}

/// Asserts every inner row of `d` is drawn at the Middle size, wider than
/// the top and bottom rings.
fn inner_rows_take_the_middle_size(d: &Drawn) {
    let width = |row: usize| {
        let rings = d.rings(row);
        assert_eq!(rings.len(), 1, "row {row}: {rings:?}");
        rings[0].width
    };
    let (l1, l2, l3, l4) = (width(0), width(1), width(2), width(3));
    assert!(l2 > l1 + 1.0, "L2 {l2} wider than L1 {l1}");
    assert!(
        (l2 - l3).abs() < EPS,
        "L3 {l3} takes the Middle size as L2 {l2}"
    );
    assert!((l1 - l4).abs() < EPS, "L1 {l1} and L4 {l4} alike");
}

/// In Top-Middle-Bottom every inner row is drawn at the Middle size, not
/// only the first inner layer the Middle row names.
#[test]
fn a_top_middle_bottom_via_draws_every_inner_ring_at_the_middle_size() {
    let mut f = via(ViaProtection::default());
    f.mode = Some(StackMode::TopMiddleBottom);
    f.layer_sizes = top_middle_bottom(0.6, 0.9, 0.6);
    inner_rows_take_the_middle_size(&Drawn::of_via(&f));
}

/// #3635: a through-hole pad in Top-Middle-Bottom draws as a via does.
#[test]
fn a_top_middle_bottom_pad_draws_every_inner_ring_at_the_middle_size() {
    let mut f = th_pad();
    f.mode = Some(StackMode::TopMiddleBottom);
    f.layer_sizes = top_middle_bottom(1.7, 2.4, 1.7);
    inner_rows_take_the_middle_size(&Drawn::of_pad(&f));
}
