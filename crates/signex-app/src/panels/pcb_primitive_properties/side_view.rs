//! The side view of a placed via or through-hole pad (#3618, mockup row
//! 96b): the board's copper rows L1 to Ln (#2569), the drilled span, and a
//! bare row with a "ring removed" caption where Remove Unused Pad Shapes
//! took the ring off (#3499). It is drawn by the kit's `via_section`, the
//! one side view the routing page draws too (#3480), and is read-only:
//! Tools ▸ Restore Pad Shapes puts a ring back. Under it, a caption counts
//! the removed rings, or names the rows a blind via does not drill. The
//! faces carry the via's protection as the panel's cross-section did (mask,
//! tent, fill, plug, caps; `kit::SectionProtection`), and its parts are
//! linked to the fields they show, so hovering a field lights them.

use iced::{Element, Widget as _};
use signex_i18n::{I18n, ListKind, Localized, MessageId, ids, t};
use signex_types::pcb::Point;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_pad_mask::MaskValue;
use signex_types::pcb_stack::StackMode;
use signex_types::pcb_via_protection::ViaProtection;
use signex_widgets::Label;

use super::drawing::{pad as pad_fields, via as via_fields};
use super::rows::Look;
use super::stack_rows::caption;
use super::{
    LayerSizeRow, MaskSideFacts, PadFacts, PcbPrimitiveMsg, PrimitiveCommon, SideViewFacts,
    ViaFacts,
};
use crate::kit::{RULE_OPENING_MM, SectionCopper, SectionLinks, SectionProtection, ViaSectionSpec};
use crate::panels::PanelMsg;
use crate::pcb_canvas::layer_style::{layer_colour, solder_mask_colours};

/// What the side view sizes and names, from the panel's fields.
pub(super) struct SideSizes {
    pub diameter_mm: f64,
    /// Each copper row's ring, top first, for a via sized per layer (the
    /// kit's `row_diameters_mm`); `None` draws every ring at `diameter_mm`.
    pub row_diameters_mm: Option<Vec<f64>>,
    pub hole_mm: f64,
    /// A pad's copper is labelled Pad and its hole Hole; a via's Diameter
    /// and Drill.
    pub is_pad: bool,
    /// The via type's or the pad's name, for the caption under the drawing.
    pub name: Option<String>,
    /// What the faces carry: mask, tent, fill, plug and caps (mockup row
    /// 96); `None` while the selection's protection differs.
    pub protection: Option<SideProtection>,
}

/// A via's or pad's protection as its fields give it; the mask colour is
/// the theme's, added when drawn.
pub(super) struct SideProtection {
    pub protection: ViaProtection,
    /// The mask opening's reach on the top and bottom face, mm.
    pub expansion_mm: (f64, f64),
    pub from_hole_edge: bool,
}

impl ViaFacts {
    /// The diameter and drill the vias' side view draws: their own when
    /// they share it, else the type's when every via follows the type in
    /// it. `None` when the selection shares no size, and then it shows no
    /// side view (#3618: a size is never made up).
    pub(crate) fn side_sizes(&self) -> Option<(f64, f64)> {
        // `overridden_sizes` is set with `type_size`, when the vias share a
        // type: a size none of them overrides is the type's.
        let follows = self.overridden_sizes.map(|o| (!o.diameter, !o.drill));
        let (diameter_typed, drill_typed) = follows.unwrap_or((false, false));
        let typed = |follows: bool| self.type_size.filter(|_| follows);
        let diameter = self.diameter.or(typed(diameter_typed).map(|s| s.0))?;
        let hole = self.hole.or(typed(drill_typed).map(|s| s.1))?;
        Some((diameter, hole))
    }
}

impl PadFacts {
    /// The copper across (the X-Size) and the hole the pads' side view
    /// draws, when every pad shares them; `None` otherwise, and then it
    /// shows no side view (#3618).
    pub(crate) fn side_sizes(&self) -> Option<(f64, f64)> {
        Some((self.size_x?, self.hole?))
    }
}

impl SideSizes {
    /// A via's sizes ([`ViaFacts::side_sizes`]); `None` when the vias share
    /// none.
    pub(super) fn of_via(f: &ViaFacts) -> Option<Self> {
        let (diameter_mm, hole_mm) = f.side_sizes()?;
        // A face whose expansion the rule decides, or the vias differ on,
        // draws an opening, not a value.
        let reach = |side: MaskSideFacts| {
            side.expansion
                .and_then(|e| e.manual_mm())
                .unwrap_or(RULE_OPENING_MM)
        };
        Some(Self {
            diameter_mm,
            row_diameters_mm: row_diameters(f.mode, &f.layer_sizes, f.side.as_ref(), diameter_mm),
            hole_mm,
            is_pad: false,
            name: f.via_type.as_ref().map(|t| t.name.clone()),
            protection: f.protection.map(|protection| SideProtection {
                protection,
                expansion_mm: (reach(f.top), reach(f.bottom)),
                from_hole_edge: f.from_hole_edge == Some(true),
            }),
        })
    }

    /// A through-hole pad's sizes ([`PadFacts::side_sizes`]); `None` when
    /// the pads share none.
    pub(super) fn of_pad(f: &PadFacts) -> Option<Self> {
        let (diameter_mm, hole_mm) = f.side_sizes()?;
        let name = match (&f.component_designator, &f.designator) {
            (Some(component), Some(pad)) => Some(format!("{component}-{pad}")),
            (None, Some(pad)) => Some(pad.clone()),
            _ => None,
        };
        // A pad is never tented or filled: its mask opens on both faces by
        // the expansion it is made with, a length or its share of the pad
        // across (#3635); the drawn opening while the pads differ.
        let size = Point::new(diameter_mm, f.size_y.unwrap_or(diameter_mm));
        let reach = f
            .solder_mask
            .value
            .map_or(RULE_OPENING_MM, |value: MaskValue| value.grow(size).x);
        Some(Self {
            diameter_mm,
            row_diameters_mm: row_diameters(f.mode, &f.layer_sizes, f.side.as_ref(), diameter_mm),
            hole_mm,
            is_pad: true,
            name,
            protection: Some(SideProtection {
                protection: ViaProtection::default(),
                expansion_mm: (reach, reach),
                from_hole_edge: false,
            }),
        })
    }
}

/// Each side view row's ring for vias or pads sized per layer
/// (Top-Middle-Bottom or Full), as the panel's cross-section drew them: the
/// size the row's layer sets, else, in Top-Middle-Bottom, the Middle size
/// for every inner layer (#3635), else `diameter`. `None` in Simple mode,
/// or with no side view.
fn row_diameters(
    mode: Option<StackMode>,
    rows: &[LayerSizeRow],
    side: Option<&SideViewFacts>,
    diameter: f64,
) -> Option<Vec<f64>> {
    let mode = mode.filter(|m| matches!(m, StackMode::TopMiddleBottom | StackMode::Full))?;
    let side = side?;
    let is_inner = |layer: CopperLayer| matches!(layer, CopperLayer::Inner(_));
    let size_of = |layer: CopperLayer| rows.iter().find(|r| r.layer == layer).and_then(|r| r.x);
    // The Middle row names the first inner layer; it sizes them all.
    let middle = (mode == StackMode::TopMiddleBottom)
        .then(|| rows.iter().find(|r| is_inner(r.layer)).and_then(|r| r.x))
        .flatten();
    Some(
        side.copper
            .iter()
            .map(|&(layer, _)| {
                let inner = middle.filter(|_| is_inner(layer));
                size_of(layer).or(inner).unwrap_or(diameter)
            })
            .collect(),
    )
}

/// The side view and the caption under it, as Via Stack and Pad Stack rows;
/// the drawing lights the parts of the field `common.hover` points at.
pub(super) fn rows<'a>(
    look: Look<'a>,
    common: &PrimitiveCommon,
    side: &SideViewFacts,
    sizes: &SideSizes,
) -> Vec<Element<'a, PanelMsg>> {
    let section = spec(look, side, sizes);
    let drawn = crate::kit::via_section_linked(look.tokens(), &section, &common.hover)
        .map(|m| PanelMsg::PcbPrimitive(PcbPrimitiveMsg::IllustrationHovered(m)))
        .boxed();
    let mut rows = vec![drawn];
    rows.extend(
        notes(&look.ctx.i18n, side)
            .into_iter()
            .map(|words| caption(look, words)),
    );
    rows
}

/// The kit's side view of `side`.
pub(super) fn spec(look: Look<'_>, side: &SideViewFacts, sizes: &SideSizes) -> ViaSectionSpec {
    let i18n = &*look.ctx.i18n;
    let copper = side
        .copper
        .iter()
        .enumerate()
        .map(|(row, &(layer, below))| SectionCopper {
            name: row_name(i18n, row),
            colour: layer_colour(PcbLayer::Copper(layer), look.tokens()),
            dielectric_below_mm: below,
        })
        .collect();
    let value =
        |id: MessageId, mm: f64| -> Label<'static> { t!(i18n, id, "value" => mm3(mm)).into() };
    let (diameter_id, hole_id) = if sizes.is_pad {
        (ids::PCB_PRIM_SIDE_PAD, ids::PCB_PRIM_SIDE_HOLE)
    } else {
        (ids::PCB_PRIM_SIDE_DIAMETER, ids::PCB_PRIM_SIDE_DRILL)
    };
    let (from, to) = side.span;
    let drilled = to.saturating_sub(from) + 1;
    let caption = match &sizes.name {
        Some(name) => t!(
            i18n,
            ids::PCB_PRIM_SIDE_CAPTION,
            "name" => name.clone(),
            "rings" => drilled.saturating_sub(side.bare_rows.len()),
            "rows" => drilled
        ),
        None => t!(i18n, ids::PCB_PRIM_SIDE_VIEW),
    };
    ViaSectionSpec {
        copper,
        span: side.span,
        bare_rows: side.bare_rows.clone(),
        bare_label: Some(t!(i18n, ids::PCB_PRIM_RING_REMOVED).into()),
        protection: sizes.protection.as_ref().map(|p| SectionProtection {
            protection: p.protection,
            expansion_mm: p.expansion_mm,
            from_hole_edge: p.from_hole_edge,
            mask: solder_mask_colours(look.tokens()),
        }),
        diameter_mm: sizes.diameter_mm,
        row_diameters_mm: sizes.row_diameters_mm.clone(),
        hole_mm: sizes.hole_mm,
        is_micro: side.is_micro,
        is_pair: false,
        read_only: false,
        diameter_label: value(diameter_id, sizes.diameter_mm),
        hole_label: value(hole_id, sizes.hole_mm),
        depth_label: value(ids::PCB_PRIM_SIDE_DEPTH, side.depth_mm),
        caption: caption.into(),
        links: links(sizes.is_pad),
    }
}

/// The fields the side view's parts show, as the panels' own cross-sections
/// linked them: a via's rings its Diameter, the barrel its Drill and Span,
/// the depth its Span, the mask its tenting, the fill and caps its
/// protection; a pad's copper its X-Size and layer, the barrel its hole,
/// the mask its solder mask.
fn links(is_pad: bool) -> SectionLinks {
    if is_pad {
        SectionLinks {
            ring: vec![pad_fields::SIZE_X, pad_fields::LAYER],
            barrel: vec![pad_fields::HOLE],
            depth: Vec::new(),
            mask: vec![pad_fields::MASK],
            protection: Vec::new(),
        }
    } else {
        SectionLinks {
            ring: vec![via_fields::DIAMETER],
            barrel: vec![via_fields::DRILL, via_fields::SPAN],
            depth: vec![via_fields::SPAN],
            mask: vec![via_fields::TENT],
            protection: vec![via_fields::PROTECTION],
        }
    }
}

/// The captions under the side view: the removed rings, counted and
/// named, and the rows outside a blind or buried via's span.
pub(super) fn notes(i18n: &I18n, side: &SideViewFacts) -> Vec<Localized> {
    let names = |rows: &[usize]| -> Vec<String> {
        rows.iter()
            .map(|&row| row_name(i18n, row).as_str().to_string())
            .collect()
    };
    let mut notes = Vec::new();
    if !side.bare_rows.is_empty() {
        // The rows read as a short code list, "L2, L3" (mockup row 96b).
        let layers = names(&side.bare_rows).join(", ");
        notes.push(t!(
            i18n,
            ids::PCB_PRIM_RINGS_REMOVED,
            "count" => side.bare_rows.len(),
            "layers" => layers
        ));
    }
    let (from, to) = side.span;
    let outside: Vec<usize> = (0..side.copper.len())
        .filter(|row| !(from..=to).contains(row))
        .collect();
    if !outside.is_empty() {
        let layers = i18n.list(names(&outside).as_slice(), ListKind::And);
        notes.push(t!(
            i18n,
            ids::PCB_PRIM_OUTSIDE_SPAN,
            "count" => outside.len(),
            "layers" => layers
        ));
    }
    notes
}

/// A copper row by its place in the stack: L1 is the top (#2569).
fn row_name(i18n: &I18n, row: usize) -> Label<'static> {
    t!(i18n, ids::PCB_PRIM_LAYER_POSITION, "n" => row + 1).into()
}

/// A length as the side view labels it, three decimals.
fn mm3(value: f64) -> String {
    format!("{value:.3}")
}

#[cfg(test)]
#[path = "side_view_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "side_view_protection_tests.rs"]
mod protection_tests;

#[cfg(test)]
#[path = "side_view_links_tests.rs"]
mod links_tests;
