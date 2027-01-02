//! The facts the track, via and pad panels show, read from the board. Net
//! lengths, net membership and via spans come from `pcb_geom`; nothing
//! here re-derives board geometry.

use std::path::Path;

use pcb_geom::ItemRef;
use signex_engine::pcb::primitive_edit::track_location;
use signex_i18n::{I18n, ids, t};
use signex_types::format::parse_pcb_layer;
use signex_types::net_class::first_matching_class;
use signex_types::pcb::{Pad, PadShape, PadType, PcbBoard, Segment, Via};
use signex_types::pcb_copper_order::CopperOrder;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};

use crate::app::Signex;
use crate::panels::pcb_primitive_properties::{
    Editability, LayerChoice, MaskSideFacts, NetChoice, NetInfo, PadFacts, PadMaskFacts,
    PcbPrimitiveFacts, PrimitiveCommon, PrimitiveTarget, ShapeChoice, TrackFacts, ViaFacts, shared,
};
use crate::panels::search_needle::SearchNeedle;
use crate::pcb_canvas::layer_style;
use signex_types::pcb_pad_mask::MaskKind;

use super::stack_facts;

impl Signex {
    /// The Properties panel's facts of the tracks, vias or pads selected on
    /// the board at `path`; `None` unless the selection is all one of those.
    pub(crate) fn pcb_primitive_facts(
        &self,
        path: &Path,
        board: &PcbBoard,
    ) -> Option<PcbPrimitiveFacts> {
        pcb_primitive_facts(self, path, board)
    }

    /// The design rules the check of the board at `path` applies, for the
    /// Via panel's minimum drill (#2735); `None` when they do not compile,
    /// and the panel falls back on the board setup's minimum.
    pub(super) fn via_panel_rules(
        &self,
        path: &Path,
        board: &PcbBoard,
    ) -> Option<signex_drc::DrcRules> {
        via_panel_rules(self, path, board)
    }

    /// The facts every kind shares. `None` when a selected item is gone.
    pub(super) fn primitive_common(
        &self,
        board: &PcbBoard,
        target: PrimitiveTarget,
        editability: Editability,
    ) -> Option<PrimitiveCommon> {
        primitive_common(self, board, target, editability)
    }

    /// The facts every kind shares, for items on `shared_net` (`None`: they
    /// differ).
    pub(super) fn primitive_common_on(
        &self,
        board: &PcbBoard,
        target: PrimitiveTarget,
        editability: Editability,
        shared_net: Option<u32>,
    ) -> PrimitiveCommon {
        primitive_common_on(self, board, target, editability, shared_net)
    }

    /// The active project's net classes, the table the schematic uses.
    pub(super) fn active_net_classes(&self) -> Option<&[signex_types::net_class::NetClass]> {
        active_net_classes(self)
    }
}

fn pcb_primitive_facts(app: &Signex, path: &Path, board: &PcbBoard) -> Option<PcbPrimitiveFacts> {
    let selection = &app.interaction_state.pcb_selection;
    if selection.document() != Some(path) {
        return None;
    }
    let items: Vec<ItemRef> = selection.selection().items().collect();
    let target = PrimitiveTarget {
        board: path.to_path_buf(),
        items,
    };
    let i18n = &*app.ui_state.i18n;
    let first = *target.items.first()?;
    let same_kind = target
        .items
        .iter()
        .all(|i| std::mem::discriminant(i) == std::mem::discriminant(&first));
    if !same_kind {
        return None;
    }
    Some(match first {
        ItemRef::Track(_) => {
            let tracks: Vec<&Segment> = target
                .items
                .iter()
                .filter_map(|i| match i {
                    ItemRef::Track(id) => board.segments.iter().find(|s| s.uuid == *id),
                    _ => None,
                })
                .collect();
            let lock = item_lock(tracks.iter().any(|s| s.locked));
            let mut common = app.primitive_common(board, target, lock)?;
            common.locked_count = mixed_lock(tracks.iter().map(|s| s.locked));
            common.locked = shared(tracks.iter().map(|s| s.locked));
            let mut facts = track_facts(board, common, &tracks, i18n);
            // #2585: the pair the tracks belong to, by the board's classes.
            facts.pair = super::pair::pair_facts(board, app.board_net_classes(path), &tracks);
            PcbPrimitiveFacts::Track(facts)
        }
        ItemRef::Via(_) => {
            let vias: Vec<&Via> = target
                .items
                .iter()
                .filter_map(|i| match i {
                    ItemRef::Via(id) => board.vias.iter().find(|v| v.uuid == *id),
                    _ => None,
                })
                .collect();
            let lock = item_lock(vias.iter().any(|v| v.locked));
            let mut common = app.primitive_common(board, target, lock)?;
            common.locked_count = mixed_lock(vias.iter().map(|v| v.locked));
            common.locked = shared(vias.iter().map(|v| v.locked));
            let rules = app.via_panel_rules(path, board);
            let plating = app.board_via_plating(path, board);
            let mut facts = via_facts(board, common, &vias, rules.as_ref(), plating, i18n);
            // The shown layer is the panel's state (mockup row 96).
            let panel = &app.interaction_state.pcb_primitive;
            facts.view_layer = panel
                .via_view_layer
                .filter(|_| panel.is_showing(&facts.common.target));
            PcbPrimitiveFacts::Via(facts)
        }
        ItemRef::Pad { .. } => {
            let pads: Vec<(&signex_types::pcb::Footprint, &Pad)> = target
                .items
                .iter()
                .filter_map(|i| match i {
                    ItemRef::Pad { footprint, pad } => {
                        let fp = board.footprints.iter().find(|f| f.uuid == *footprint)?;
                        Some((fp, fp.pads.iter().find(|p| p.uuid == *pad)?))
                    }
                    _ => None,
                })
                .collect();
            // A footprint that locks its primitives (#2365) locks its pads too.
            let locked = if pads
                .iter()
                .any(|(fp, _)| fp.locked || fp.component.lock_primitives)
            {
                Editability::Locked
            } else {
                Editability::Editable
            };
            let common = app.primitive_common(board, target, locked)?;
            let copper = signex_renderer::pcb::board_copper_layers(&board.layers);
            PcbPrimitiveFacts::Pad(pad_facts(board, common, &pads, &copper, i18n))
        }
        ItemRef::Zone { .. } => {
            let zones: Vec<&signex_types::pcb::Zone> = target
                .items
                .iter()
                .filter_map(|i| match i {
                    ItemRef::Zone { zone, .. } => board.zones.iter().find(|z| z.uuid == *zone),
                    _ => None,
                })
                .collect();
            if zones.len() != target.items.len() {
                return None;
            }
            let net = shared(zones.iter().map(|z| z.net));
            let fills = app.current_pour_fills(&target.board);
            let common = app.primitive_common_on(board, target, Editability::Editable, net);
            let locks: Vec<bool> = zones.iter().map(|z| z.locked).collect();
            let common = with_locks(common, &locks);
            let mut facts = super::zone::zone_facts(board, common, &zones, fills, i18n);
            let panel = &app.interaction_state.pcb_primitive;
            facts.menu_open = panel.pour_menu_open && panel.is_showing(&facts.common.target);
            PcbPrimitiveFacts::Zone(facts)
        }
        ItemRef::Text(_)
        | ItemRef::FreeText { .. }
        | ItemRef::Arc(_)
        | ItemRef::FreePad(_)
        | ItemRef::Dimension(_) => {
            return app.free_primitive_facts(board, target);
        }
        ItemRef::Graphic { .. } => {
            let graphics: Vec<&signex_types::pcb::BoardGraphic> = target
                .items
                .iter()
                .filter_map(|i| match i {
                    ItemRef::Graphic { graphic, .. } => {
                        board.graphics.iter().find(|g| g.uuid == *graphic)
                    }
                    _ => None,
                })
                .collect();
            if graphics.len() != target.items.len() {
                return None;
            }
            // A drawing has no net: Net Information stays empty.
            let common = app.primitive_common_on(board, target, Editability::Editable, None);
            let locks: Vec<bool> = graphics.iter().map(|g| g.locked).collect();
            let common = with_locks(common, &locks);
            PcbPrimitiveFacts::Graphic(super::graphic::graphic_facts(
                board, common, &graphics, i18n,
            ))
        }
        // A room shows Room Properties (#2457); a footprint's copper
        // drawing (#2912) is edited in its footprint.
        ItemRef::Footprint(_)
        | ItemRef::FootprintText { .. }
        | ItemRef::FootprintGraphic { .. }
        | ItemRef::Room(_) => {
            return None;
        }
    })
}

fn via_panel_rules(app: &Signex, path: &Path, board: &PcbBoard) -> Option<signex_drc::DrcRules> {
    app.board_design_rules(path, board)
        .ok()
        .map(|(rules, _)| rules)
}

fn primitive_common(
    app: &Signex,
    board: &PcbBoard,
    target: PrimitiveTarget,
    editability: Editability,
) -> Option<PrimitiveCommon> {
    let nets: Option<Vec<u32>> = target
        .items
        .iter()
        .map(|i| item_on_board(board, *i).then(|| pcb_geom::item_net(board, *i).unwrap_or(0)))
        .collect();
    let shared_net = shared(nets?.into_iter());
    Some(app.primitive_common_on(board, target, editability, shared_net))
}

fn primitive_common_on(
    app: &Signex,
    board: &PcbBoard,
    target: PrimitiveTarget,
    editability: Editability,
    shared_net: Option<u32>,
) -> PrimitiveCommon {
    let i18n = &*app.ui_state.i18n;
    let name_of = |n: u32| {
        board
            .nets
            .iter()
            .find(|d| d.number == n)
            .map(|d| d.name.clone())
    };
    let name = shared_net.filter(|n| *n != 0).and_then(name_of);
    let class = name.as_deref().and_then(|name| {
        let classes = app.active_net_classes()?;
        first_matching_class(classes, name).map(|c| c.name.clone())
    });
    let on_net = shared_net
        .map(|n| pcb_geom::net_items(board, n))
        .unwrap_or_default();
    let selected_length_mm = match target.items.first() {
        Some(ItemRef::Track(_)) => pcb_geom::tracks_length_mm(
            board
                .segments
                .iter()
                .filter(|s| target.items.contains(&ItemRef::Track(s.uuid))),
        ),
        _ => None,
    };
    let net_info = NetInfo {
        net: shared_net,
        name,
        class,
        selected_length_mm,
        total_length_mm: shared_net.and_then(|n| pcb_geom::net_routed_length_mm(board, n)),
        tracks: on_net
            .iter()
            .filter(|i| matches!(i, ItemRef::Track(_)))
            .count(),
        vias: on_net
            .iter()
            .filter(|i| matches!(i, ItemRef::Via(_)))
            .count(),
        pads: on_net
            .iter()
            .filter(|i| matches!(i, ItemRef::Pad { .. }))
            .count(),
    };
    let no_net = NetChoice {
        number: 0,
        label: t!(i18n, ids::PCB_PRIM_NO_NET).into_string(),
    };
    let mut nets: Vec<NetChoice> = board
        .nets
        .iter()
        .filter(|n| n.number != 0)
        .map(|n| NetChoice {
            number: n.number,
            label: n.name.clone(),
        })
        .collect();
    nets.sort_by_key(|n| n.number);
    nets.insert(0, no_net);
    let net = shared_net.and_then(|n| nets.iter().find(|c| c.number == n).cloned());
    let panel = &app.interaction_state.pcb_primitive;
    let editability = if board.unknown.newer_minor_source.is_some() {
        Editability::ReadOnly
    } else {
        editability
    };
    PrimitiveCommon {
        drafts: if panel.draft_target.as_ref() == Some(&target) {
            panel.drafts.clone()
        } else {
            Default::default()
        },
        picking_net: panel.net_pick.as_ref() == Some(&target),
        placement_paused: false,
        hover: if panel.is_showing(&target) {
            panel.hover.clone()
        } else {
            Default::default()
        },
        unstored_open: panel.unstored_open,
        locked_count: None,
        locked: Some(false),
        show_more: panel.show_more,
        search: panel.search.clone(),
        needle: SearchNeedle::new(i18n, &panel.search),
        target,
        editability,
        net_info,
        nets,
        net,
    }
}

fn active_net_classes(app: &Signex) -> Option<&[signex_types::net_class::NetClass]> {
    let docs = &app.document_state;
    let id = docs.active_project?;
    let project = docs.projects.iter().find(|p| p.id == id)?;
    Some(&project.data.net_classes)
}

fn item_on_board(board: &PcbBoard, item: ItemRef) -> bool {
    match item {
        ItemRef::Track(id) => board.segments.iter().any(|s| s.uuid == id),
        ItemRef::Via(id) => board.vias.iter().any(|v| v.uuid == id),
        ItemRef::Pad { footprint, pad } => board
            .footprints
            .iter()
            .any(|f| f.uuid == footprint && f.pads.iter().any(|p| p.uuid == pad)),
        ItemRef::Text(id) => board.texts.iter().any(|t| t.uuid == id),
        ItemRef::Arc(id) => board.free.arcs.iter().any(|a| a.uuid == id),
        ItemRef::FreePad(id) => board.free.pads.iter().any(|p| p.uuid == id),
        ItemRef::Dimension(id) => board.free.dimensions.iter().any(|d| d.uuid == id),
        ItemRef::FreeText { footprint, index } => {
            pcb_geom::placed_free_text(board, footprint, index).is_some()
        }
        ItemRef::Footprint(_)
        | ItemRef::Zone { .. }
        | ItemRef::Graphic { .. }
        | ItemRef::FootprintText { .. }
        | ItemRef::FootprintGraphic { .. }
        | ItemRef::Room(_) => false,
    }
}

pub(super) fn track_facts(
    board: &PcbBoard,
    common: PrimitiveCommon,
    tracks: &[&Segment],
    i18n: &I18n,
) -> TrackFacts {
    // Coordinates are shown from the board origin, Y up (#2384).
    let origin = board.options.origin;
    let order = board.copper_order();
    let layers: Vec<LayerChoice> = order
        .layers()
        .iter()
        .map(|&layer| stack_facts::layer_choice(i18n, &order, layer))
        .collect();
    let layer = shared(tracks.iter().map(|s| s.layer.as_str()))
        .and_then(parse_pcb_layer)
        .and_then(PcbLayer::copper)
        .map(|layer| stack_facts::layer_choice(i18n, &order, layer));
    TrackFacts {
        location: track_location(tracks.iter().copied()).map(|p| {
            let shown = origin.to_user(p);
            (shown.x, shown.y)
        }),
        layer,
        layers,
        width: shared(tracks.iter().map(|s| s.width)),
        end_cap: shared(tracks.iter().map(|s| s.attributes.end_cap)),
        start: (
            shared(tracks.iter().map(|s| origin.user_x(s.start.x))),
            shared(tracks.iter().map(|s| origin.user_y(s.start.y))),
        ),
        end: (
            shared(tracks.iter().map(|s| origin.user_x(s.end.x))),
            shared(tracks.iter().map(|s| origin.user_y(s.end.y))),
        ),
        length_mm: pcb_geom::tracks_length_mm(tracks.iter().copied()),
        locked: shared(tracks.iter().map(|s| s.locked)),
        paste_mask: shared(tracks.iter().map(|s| s.attributes.paste_mask)),
        solder_mask: shared(tracks.iter().map(|s| s.attributes.solder_mask)),
        tented: (
            shared(tracks.iter().map(|s| s.attributes.tented_top)),
            shared(tracks.iter().map(|s| s.attributes.tented_bottom)),
        ),
        mask_open: !tracks.iter().all(|s| s.is_tented_on_its_side()),
        pair: None,
        common,
    }
}

/// `rules`: the board's design rules, when they compile, for the minimum
/// drill the check holds the vias to (#2735). `plating`: the board's via
/// plating in mm, for the finished hole (#2587).
pub(super) fn via_facts(
    board: &PcbBoard,
    common: PrimitiveCommon,
    vias: &[&Via],
    rules: Option<&signex_drc::DrcRules>,
    plating: f64,
    i18n: &I18n,
) -> ViaFacts {
    let origin = board.options.origin;
    let stack = signex_renderer::pcb::board_copper_layers(&board.layers);
    let order = board.copper_order();
    let span = shared(
        vias.iter()
            .map(|v| (v.via_type, pcb_geom::via_span(&stack, v))),
    )
    .and_then(|(kind, span)| Some(stack_facts::span_label(i18n, kind, span?)));
    let ends = shared(vias.iter().map(|v| pcb_geom::via_span(&stack, v)))
        .flatten()
        .map(|(from, to)| (stack.get(from - 1).copied(), stack.get(to - 1).copied()));
    let choice =
        |layer: Option<CopperLayer>| layer.map(|l| stack_facts::layer_choice(i18n, &order, l));
    let mode = shared(
        vias.iter()
            .map(|v| stack_facts::mode_of(v.layer_sizes.as_ref())),
    );
    let mut facts = ViaFacts {
        x: shared(vias.iter().map(|v| origin.user_x(v.position.x))),
        y: shared(vias.iter().map(|v| origin.user_y(v.position.y))),
        diameter: shared(vias.iter().map(|v| v.diameter)),
        hole: shared(vias.iter().map(|v| v.drill)),
        span,
        span_ends: ends.map_or((None, None), |(a, b)| (choice(a), choice(b))),
        layers: stack
            .iter()
            .map(|&l| stack_facts::layer_choice(i18n, &order, l))
            .collect(),
        locked: shared(vias.iter().map(|v| v.locked)),
        layer_sizes: stack_facts::via_size_rows(i18n, mode, &stack, vias),
        mode,
        top: MaskSideFacts {
            expansion: shared(vias.iter().map(|v| v.attributes.top.expansion)),
            tented: shared(vias.iter().map(|v| v.attributes.top.tented)),
        },
        bottom: MaskSideFacts {
            expansion: shared(vias.iter().map(|v| v.attributes.bottom.expansion)),
            tented: shared(vias.iter().map(|v| v.attributes.bottom.tented)),
        },
        from_hole_edge: shared(vias.iter().map(|v| v.attributes.from_hole_edge)),
        common,
        types: Vec::new(),
        via_type: None,
        type_size: None,
        overridden: None,
        overridden_sizes: None,
        protection: None,
        drill_pair: None,
        finished_hole: None,
        min_drill: None,
        reaches: (true, true),
        view_layer: None,
        side: super::side_view::via_side(board, &stack, vias),
    };
    stack_facts::fill_via_type_facts(&mut facts, board, &stack, vias, rules, plating, i18n);
    // #3618: vias that share no drawn diameter or drill show no side view.
    if facts.side_sizes().is_none() {
        facts.side = None;
    }
    facts
}

pub(super) fn pad_facts(
    board: &PcbBoard,
    common: PrimitiveCommon,
    pads: &[(&signex_types::pcb::Footprint, &Pad)],
    copper: &[CopperLayer],
    i18n: &I18n,
) -> PadFacts {
    let origin = board.options.origin;
    let only_pads: Vec<&Pad> = pads.iter().map(|(_, p)| *p).collect();
    // Only placed pads store their own expansion (#3228); a free pad or
    // one being placed follows the rule.
    let placed = matches!(common.target.items.first(), Some(ItemRef::Pad { .. }));
    let mask = |kind| PadMaskFacts {
        manual: shared(only_pads.iter().map(|p| p.mask.get(kind).is_some())),
        value: shared(only_pads.iter().map(|p| board.pad_mask_value(p, kind))),
        editable: placed,
    };
    let (paste_mask, solder_mask) = (mask(MaskKind::Paste), mask(MaskKind::Solder));
    let order = CopperOrder::from_layers(copper.iter().copied());
    let mode = shared(
        only_pads
            .iter()
            .map(|p| stack_facts::mode_of(p.layer_sizes.as_ref())),
    );
    let centres: Vec<Option<signex_types::pcb::Point>> = pads
        .iter()
        .map(|(fp, pad)| pcb_geom::pad_world_center(fp, pad).ok().map(|p| p.to_mm()))
        .collect();
    let shape_label = |shape: PadShape| {
        let id = match shape {
            PadShape::Circle => ids::PCB_PRIM_SHAPE_ROUND,
            PadShape::Rect => ids::PCB_PRIM_SHAPE_RECT,
            PadShape::RoundRect => ids::PCB_PRIM_SHAPE_ROUNDRECT,
            PadShape::Oval => ids::PCB_PRIM_SHAPE_OVAL,
            PadShape::Trapezoid => ids::PCB_PRIM_SHAPE_TRAPEZOID,
            PadShape::Custom => ids::PCB_PRIM_SHAPE_CUSTOM,
        };
        ShapeChoice {
            shape,
            label: t!(i18n, id).into_string(),
        }
    };
    let layer = shared(pads.iter().map(|(fp, pad)| pad_layer(fp, pad))).map(|layer| match layer {
        Some(layer) => (
            layer_style::layer_name(i18n, &order, layer).into_string(),
            Some(layer),
        ),
        None => (t!(i18n, ids::PCB_LAYER_MULTI_LAYER).into_string(), None),
    });
    let mut facts = PadFacts {
        designator: shared(pads.iter().map(|(_, p)| p.number.clone())),
        layer,
        x: shared(centres.iter().map(|c| c.map(|p| origin.user_x(p.x)))).flatten(),
        y: shared(centres.iter().map(|c| c.map(|p| origin.user_y(p.y)))).flatten(),
        rotation: shared(pads.iter().map(|(fp, pad)| {
            pcb_geom::pad_world_rotation_deg(fp, pad)
                .ok()
                .map(|r| r.rem_euclid(360.0))
        }))
        .flatten(),
        size_x: shared(pads.iter().map(|(_, p)| p.size.x)),
        size_y: shared(pads.iter().map(|(_, p)| p.size.y)),
        hole: shared(
            pads.iter()
                .map(|(_, p)| p.drill.as_ref().map(|d| d.diameter)),
        )
        .flatten(),
        has_hole: pads.iter().all(|(_, p)| p.drill.is_some()),
        shape: shared(pads.iter().map(|(_, p)| p.shape)).map(shape_label),
        shapes: [
            PadShape::Circle,
            PadShape::Rect,
            PadShape::RoundRect,
            PadShape::Oval,
        ]
        .into_iter()
        .map(shape_label)
        .collect(),
        layer_sizes: stack_facts::pad_size_rows(i18n, mode, copper, &only_pads),
        mode,
        common,
        // A free pad's stand-in footprint has no designator (mockup row 97,
        // header pill).
        component_designator: shared(pads.iter().map(|(fp, _)| fp.reference.clone()))
            .filter(|r| !r.is_empty()),
        plated: shared(
            pads.iter()
                .map(|(_, p)| p.drill.as_ref().map(|_| p.pad_type != PadType::NpThru)),
        )
        .flatten(),
        paste_mask,
        solder_mask,
        side: super::side_view::pad_side(board, &only_pads),
    };
    // #3618: pads that share no size across or hole show no side view.
    if facts.side_sizes().is_none() {
        facts.side = None;
    }
    facts
}

/// The copper layer a surface pad sits on; `None` for a through-hole pad,
/// which is on every copper layer.
fn pad_layer(fp: &signex_types::pcb::Footprint, pad: &Pad) -> Option<PcbLayer> {
    if pad.pad_type == PadType::Thru {
        return None;
    }
    let mask = pcb_geom::pad_layers(fp, pad);
    pcb_geom::copper_layers(mask)
        .first()
        .map(|c| PcbLayer::Copper(*c))
}

/// Locked and total items when only some of `locks` are set; `None` when
/// all or none are (#2523, the header lock's tooltip).
fn mixed_lock(locks: impl Iterator<Item = bool>) -> Option<(usize, usize)> {
    let (locked, total) = locks.fold((0, 0), |(l, t), on| (l + usize::from(on), t + 1));
    (locked > 0 && locked < total).then_some((locked, total))
}

/// A selection with a locked track or via takes no edit but its unlock
/// (#2378).
fn item_lock(any_locked: bool) -> Editability {
    if any_locked {
        Editability::ItemLocked
    } else {
        Editability::Editable
    }
}

/// `common` for items whose locks are `locks` (#2582): the shared lock, the
/// count of a selection only partly locked, and an editable selection with
/// a locked item taking no edit but its unlock. A read-only board stays so.
pub(super) fn with_locks(mut common: PrimitiveCommon, locks: &[bool]) -> PrimitiveCommon {
    common.locked = shared(locks.iter().copied());
    common.locked_count = mixed_lock(locks.iter().copied());
    if common.editability == Editability::Editable && locks.contains(&true) {
        common.editability = Editability::ItemLocked;
    }
    common
}
