//! The per-layer size rows, via span ends and via types the via and pad
//! panels show (#2401, #2407, mockup row 96), read from the board. The via types and
//! their protection class come from `signex_engine::pcb::via_types`; this
//! module only names them.

use signex_drc::DrcRules;
use signex_engine::pcb::via_types::{
    SizeOverride, ViaTypeDef, overridden_fields, type_of, via_min_drill, via_types,
};
use signex_i18n::{I18n, ids, t};
use signex_types::pcb::{Pad, PcbBoard, Point, Via, ViaType};
use signex_types::pcb_copper_order::CopperOrder;
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use signex_types::pcb_stack::StackMode;
use signex_types::pcb_via_protection::ViaProtection;

use crate::panels::pcb_primitive_properties::{
    LayerChoice, LayerSizeRow, ViaFacts, ViaTypeChoice, class_short, format_number, shared,
};
use crate::pcb_canvas::layer_style;

/// A via's span name, "Thru 1:4": the one label the Name row and the via
/// type list share.
pub(super) fn span_label(i18n: &I18n, kind: ViaType, (from, to): (usize, usize)) -> String {
    let id = match kind {
        ViaType::Through => ids::PCB_PRIM_VIA_SPAN_THROUGH,
        ViaType::Blind => ids::PCB_PRIM_VIA_SPAN_BLIND,
        ViaType::Micro => ids::PCB_PRIM_VIA_SPAN_MICRO,
    };
    t!(i18n, id, "from" => from, "to" => to).into_string()
}

fn kind_word(i18n: &I18n, kind: ViaType) -> String {
    let id = match kind {
        ViaType::Through => ids::PCB_PRIM_VIA_KIND_THROUGH,
        ViaType::Blind => ids::PCB_PRIM_VIA_KIND_BLIND,
        ViaType::Micro => ids::PCB_PRIM_VIA_KIND_MICRO,
    };
    t!(i18n, id).into_string()
}

/// A drill pair, "Through 1–4".
fn drill_pair(i18n: &I18n, kind: ViaType, (from, to): (usize, usize)) -> String {
    let kind = kind_word(i18n, kind);
    t!(i18n, ids::PCB_PRIM_VIA_DRILL_PAIR, "kind" => kind, "from" => from, "to" => to).into_string()
}

/// The via type `def` as a dropdown names it: the Via panel's list and the
/// routing page's Via Style (#3497).
pub(crate) fn type_choice(i18n: &I18n, def: &ViaTypeDef) -> ViaTypeChoice {
    let name = span_label(i18n, def.kind, def.span);
    let spec = t!(
        i18n,
        ids::PCB_PRIM_VIA_TYPE_SPEC,
        "kind" => kind_word(i18n, def.kind),
        "from" => def.span.0,
        "to" => def.span.1,
        "diameter" => format_number(def.diameter),
        "drill" => format_number(def.drill),
        "class" => class_short(i18n, def.protection.class()).into_string()
    )
    .into_string();
    let label = t!(
        i18n,
        ids::PCB_PRIM_VIA_TYPE_ENTRY,
        "name" => name.clone(),
        "spec" => spec.clone()
    )
    .into_string();
    ViaTypeChoice {
        key: def.key(),
        name,
        spec,
        kind: def.kind,
        label,
    }
}

/// Fill in what `facts` shows of the vias' type (mockup row 96): the
/// board's types, the one the vias share, which sizes override its own,
/// the drill pair, protection, finished hole, the minimum drill and the
/// sides the vias reach. `rules` are the board's design rules, when they
/// compile: the minimum drill is the one the check holds the vias to. The
/// finished hole is after `plating` mm (#2587).
pub(super) fn fill_via_type_facts(
    facts: &mut ViaFacts,
    board: &PcbBoard,
    stack: &[CopperLayer],
    vias: &[&Via],
    rules: Option<&DrcRules>,
    plating: f64,
    i18n: &I18n,
) {
    let defs = via_types(board);
    facts.types = defs.iter().map(|d| type_choice(i18n, d)).collect();
    let shared_type = shared(vias.iter().map(|v| type_of(&defs, v))).flatten();
    facts.via_type = shared_type.map(|i| facts.types[i].clone());
    facts.type_size = shared_type.map(|i| (defs[i].diameter, defs[i].drill));
    facts.overridden_sizes = shared_type.map(|i| {
        vias.iter()
            .map(|v| overridden_fields(&defs[i], v))
            .fold(SizeOverride::default(), SizeOverride::either)
    });
    facts.overridden = facts.overridden_sizes.map(SizeOverride::any);
    facts.protection = shared(vias.iter().map(|v| ViaProtection::of_via(v)));
    let spans: Vec<Option<(usize, usize)>> =
        vias.iter().map(|v| pcb_geom::via_span(stack, v)).collect();
    facts.drill_pair = shared(vias.iter().map(|v| v.via_type).zip(spans.iter().copied()))
        .and_then(|(kind, span)| Some(drill_pair(i18n, kind, span?)));
    facts.finished_hole = facts
        .hole
        .map(|drill| ViaTypeDef::finished_hole(drill, plating));
    facts.min_drill = min_drill(board, vias, rules);
    let last = stack.len();
    facts.reaches = (
        spans.iter().all(|s| s.is_some_and(|(from, _)| from == 1)),
        spans.iter().all(|s| s.is_some_and(|(_, to)| to == last)),
    );
}

/// The largest of the vias' minimum drills (`via_min_drill`): a drill they
/// share below it is below some via's own limit.
fn min_drill(board: &PcbBoard, vias: &[&Via], rules: Option<&DrcRules>) -> Option<f64> {
    vias.iter()
        .filter_map(|v| via_min_drill(board, rules.and_then(|r| r.via_drill_limit_mm(v))))
        .reduce(f64::max)
}

/// `layer` as a choice, named by its place in `order` (#2569).
pub(super) fn layer_choice(i18n: &I18n, order: &CopperOrder, layer: CopperLayer) -> LayerChoice {
    LayerChoice {
        layer,
        label: layer_style::copper_name(i18n, order, layer).into_string(),
    }
}

/// The layers a size row sets in `mode`: Top, Middle (any inner layer) and
/// Bottom, or each of the board's copper layers.
fn row_layers(i18n: &I18n, mode: StackMode, copper: &[CopperLayer]) -> Vec<(CopperLayer, String)> {
    match mode {
        StackMode::Simple => Vec::new(),
        StackMode::TopMiddleBottom => {
            let middle = copper
                .iter()
                .copied()
                .find(|l| matches!(l, CopperLayer::Inner(_)))
                .or_else(|| InnerCopper::new(1).map(CopperLayer::Inner));
            let mut rows = vec![(CopperLayer::Top, t!(i18n, ids::PCB_PRIM_TOP).into_string())];
            if let Some(middle) = middle {
                rows.push((middle, t!(i18n, ids::PCB_PRIM_MIDDLE).into_string()));
            }
            rows.push((
                CopperLayer::Bottom,
                t!(i18n, ids::PCB_PRIM_BOTTOM).into_string(),
            ));
            rows
        }
        StackMode::Full => {
            let order = CopperOrder::from_layers(copper.iter().copied());
            copper
                .iter()
                .map(|&l| (l, layer_style::copper_name(i18n, &order, l).into_string()))
                .collect()
        }
    }
}

/// A via panel's size rows: the diameter on each layer the vias share.
pub(super) fn via_size_rows(
    i18n: &I18n,
    mode: Option<StackMode>,
    copper: &[CopperLayer],
    vias: &[&Via],
) -> Vec<LayerSizeRow> {
    let Some(mode) = mode else {
        return Vec::new();
    };
    row_layers(i18n, mode, copper)
        .into_iter()
        .map(|(layer, label)| LayerSizeRow {
            layer,
            label,
            x: shared(vias.iter().map(|v| v.diameter_on(layer))),
            y: None,
        })
        .collect()
}

/// A pad panel's size rows: the x and y size on each layer the pads share.
pub(super) fn pad_size_rows(
    i18n: &I18n,
    mode: Option<StackMode>,
    copper: &[CopperLayer],
    pads: &[&Pad],
) -> Vec<LayerSizeRow> {
    let Some(mode) = mode else {
        return Vec::new();
    };
    row_layers(i18n, mode, copper)
        .into_iter()
        .map(|(layer, label)| {
            let sizes: Vec<Point> = pads.iter().map(|p| p.size_on(layer)).collect();
            LayerSizeRow {
                layer,
                label,
                x: shared(sizes.iter().map(|s| s.x)),
                y: shared(sizes.iter().map(|s| s.y)),
            }
        })
        .collect()
}

/// The mode of one item's sizes.
pub(super) fn mode_of<T: Copy>(sizes: Option<&signex_types::pcb::LayerSizes<T>>) -> StackMode {
    sizes.map_or(StackMode::Simple, |s| s.mode())
}
