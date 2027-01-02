//! What changed between two boards, as the pour fill reads it (#3957): the
//! copper of every footprint, free pad, track, arc, via, drawing and string
//! on copper that one board holds and the other does not hold the same, at
//! both its old and its new place. Anything else that differs is `None`: the
//! fill reads it across the whole board, so every pour fills again. What
//! the fill reads: `docs/PCB_TOOLS.md`, "Polygon Pour", "Refill after a
//! move".

use std::collections::{BTreeSet, HashMap};

use signex_types::pcb::{BoardText, Footprint, Pad, PcbBoard};
use signex_types::pcb_free::{FreePrimitives, free_pad_frame};
use signex_types::pcb_options::BoardOptions;
use uuid::Uuid;

use crate::bare_hole::{is_unplated, landless_layers};
use crate::copper::{layer_mask, pad_pieces, via_pieces};
use crate::drawn_copper::{board_graphic_copper, board_text_copper, footprint_text_copper_items};
use crate::drill_slot::pad_hole_shape;
use crate::footprint_copper::footprint_copper_drawings;
use crate::free::arc_shapes;
use crate::index::track_shape;
use crate::rect::RectNm;
use crate::shape::Shape;
use crate::text::property_text_layer;

/// Copper that changed, at one of its places.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Touch {
    /// Its copper layers, as a [`crate::layer_bit`] mask.
    pub layers: u32,
    pub bounds: RectNm,
}

/// The copper that differs between two boards.
#[derive(Debug, Default)]
pub(super) struct Changes {
    pub touches: Vec<Touch>,
    /// The nets of the changed pads, at either place: a pour of one of them
    /// relieves them (`relief`), so it fills again wherever they are.
    pub pad_nets: BTreeSet<u32>,
}

impl Changes {
    fn shape(&mut self, layers: u32, shape: &Shape) {
        if layers != 0 {
            self.touches.push(Touch {
                layers,
                bounds: shape.aabb(),
            });
        }
    }

    fn pieces(&mut self, pieces: Vec<(u32, Shape)>) {
        for (layers, shape) in &pieces {
            self.shape(*layers, shape);
        }
    }

    fn on_layer(&mut self, layer: &str, shapes: &[Shape]) {
        let layers = layer_mask(std::iter::once(layer));
        for shape in shapes {
            self.shape(layers, shape);
        }
    }

    /// A pad's copper, and for an unplated hole its drill on every layer
    /// too (#4416), and for a plated pad its drill on the layers where it
    /// has no land (#4518), which every pour clears.
    fn pad(&mut self, footprint: &Footprint, pad: &Pad) {
        self.pad_nets.insert(pad.net_number());
        self.pieces(pad_pieces(footprint, pad).unwrap_or_default());
        let hole_layers = if is_unplated(pad) {
            u32::MAX
        } else {
            landless_layers(footprint, pad)
        };
        if hole_layers != 0
            && let Ok(Some(hole)) = pad_hole_shape(footprint, pad)
        {
            self.shape(hole_layers, &hole);
        }
    }

    /// A footprint's pads and copper drawings; `None` for one with a cutout
    /// or pocket, which the board area and every pour's pockets read, or
    /// with a keepout of its own, which every pour on its layers reads
    /// (#4355).
    fn footprint(&mut self, footprint: &Footprint) -> Option<()> {
        if !footprint.cutouts.is_empty() || !footprint.keepouts.is_empty() {
            return None;
        }
        for pad in &footprint.pads {
            self.pad(footprint, pad);
        }
        for drawing in footprint_copper_drawings(footprint) {
            for shape in &drawing.shapes {
                self.shape(drawing.layers, shape);
            }
        }
        // Its designator and comment on copper (#4383).
        for (_, layers, shapes) in footprint_text_copper_items(footprint, None) {
            for shape in &shapes {
                self.shape(layers, shape);
            }
        }
        Some(())
    }
}

/// The copper that differs between `before` and `after`; `None` when
/// something else differs, or when the boards cannot be compared item by
/// item (a repeated id, or unchanged items in another order).
pub(super) fn changes(before: &PcbBoard, after: &PcbBoard) -> Option<Changes> {
    if before.zones != after.zones {
        return None;
    }
    copper_changes(before, after)
}

/// [`changes`] whatever the zones do: the copper that differs, `None` when
/// something else but the zones differs (#4540, `source`).
pub(super) fn copper_changes(before: &PcbBoard, after: &PcbBoard) -> Option<Changes> {
    if !same_frame(before, after) {
        return None;
    }
    let mut out = Changes::default();
    // A designator's or comment's drawn glyphs are not part of its
    // equality, but on copper they are of its copper (#4383), as for a
    // string; glyphs landing on a silkscreen text change no copper.
    let same_part = |a: &Footprint, b: &Footprint| {
        a == b
            && (a.properties.iter()).zip(&b.properties).all(|(p, q)| {
                property_text_layer(a, p).copper().is_none() || p.glyphs() == q.glyphs()
            })
    };
    for fp in changed_by(&before.footprints, &after.footprints, |f| f.uuid, same_part)? {
        out.footprint(fp)?;
    }
    let frame = free_pad_frame();
    for pad in changed(&before.free.pads, &after.free.pads, |p| p.uuid)? {
        out.pad(&frame, pad);
    }
    for segment in changed(&before.segments, &after.segments, |s| s.uuid)? {
        let shapes: Vec<Shape> = track_shape(segment).into_iter().collect();
        out.on_layer(&segment.layer, &shapes);
    }
    for arc in changed(&before.free.arcs, &after.free.arcs, |a| a.uuid)? {
        out.on_layer(&arc.layer, &arc_shapes(arc).unwrap_or_default());
    }
    for via in changed(&before.vias, &after.vias, |v| v.uuid)? {
        out.pieces(via_pieces(via).unwrap_or_default());
    }
    for graphic in changed(&before.graphics, &after.graphics, |g| g.uuid)? {
        out.on_layer(
            &graphic.layer,
            &board_graphic_copper(graphic).unwrap_or_default(),
        );
    }
    // A string's drawn glyphs are not part of its equality, but they are of
    // its copper (#4383): glyphs landing after an open change the copper.
    let same_ink = |a: &BoardText, b: &BoardText| a == b && a.glyphs() == b.glyphs();
    for text in changed_by(&before.texts, &after.texts, |t| t.uuid, same_ink)? {
        out.on_layer(&text.layer, &board_text_copper(text).unwrap_or_default());
    }
    Some(out)
}

/// Whether everything the fill reads of the two boards but their copper
/// items and zones is the same. The dimensions, the rooms and the board
/// options (waivers, guides, grids, layer colours and the rest) are not
/// read by the fill, so a change to them reaches no pour (#4575). Every
/// field is named, so a new one is a compile error until it is sorted into
/// the frame, the items or what the fill does not read.
fn same_frame(a: &PcbBoard, b: &PcbBoard) -> bool {
    let PcbBoard {
        uuid,
        version,
        generator,
        thickness,
        outline,
        layers,
        setup,
        nets,
        footprints: _,
        segments: _,
        vias: _,
        zones: _,
        graphics: _,
        texts: _,
        free,
        sketch,
        options,
        stackup,
        rooms: _,
        unknown,
    } = a;
    let FreePrimitives {
        arcs: _,
        pads: _,
        dimensions: _,
    } = free;
    options_not_read(options);
    *uuid == b.uuid
        && *version == b.version
        && *generator == b.generator
        && *thickness == b.thickness
        && *outline == b.outline
        && *layers == b.layers
        && *setup == b.setup
        && *nets == b.nets
        && *sketch == b.sketch
        && *stackup == b.stackup
        && *unknown == b.unknown
}

/// The board options, none of which the fill reads: each is named, so a
/// new option is a compile error until it is sorted here or into
/// [`same_frame`].
fn options_not_read(options: &BoardOptions) {
    let BoardOptions {
        guides: _,
        grids: _,
        sheet: _,
        polygon_naming: _,
        designator_display: _,
        origin: _,
        drc_waivers: _,
        panel: _,
        layer_colors: _,
        length_groups: _,
        teardrops: _,
        layout_plan: _,
        mask_expansion: _,
        angle_step: _,
        mechanical_pairs: _,
        legend_clip: _,
    } = options;
}

/// The items of `before` and `after` that the other does not hold the same
/// (by `id`): the old ones, then the new ones. `None` when an id repeats in
/// either, or the items both hold the same are in another order: the fill
/// reads them in board order.
fn changed<'a, T: PartialEq>(
    before: &'a [T],
    after: &'a [T],
    id: impl Fn(&T) -> Uuid,
) -> Option<Vec<&'a T>> {
    changed_by(before, after, id, |a, b| a == b)
}

/// [`changed`], with `same` telling a kept item from a changed one.
pub(super) fn changed_by<'a, T>(
    before: &'a [T],
    after: &'a [T],
    id: impl Fn(&T) -> Uuid,
    same: impl Fn(&T, &T) -> bool,
) -> Option<Vec<&'a T>> {
    let by_id = |items: &'a [T]| -> Option<HashMap<Uuid, &'a T>> {
        let mut map = HashMap::with_capacity(items.len());
        for item in items {
            if map.insert(id(item), item).is_some() {
                return None;
            }
        }
        Some(map)
    };
    let (old, new) = (by_id(before)?, by_id(after)?);
    let kept = |item: &T, other: &HashMap<Uuid, &'a T>| {
        other.get(&id(item)).is_some_and(|other| same(other, item))
    };
    let kept_before = before.iter().filter(|&item| kept(item, &new)).map(&id);
    let kept_after = after.iter().filter(|&item| kept(item, &old)).map(&id);
    if !kept_before.eq(kept_after) {
        return None;
    }
    let gone = before.iter().filter(|&item| !kept(item, &new));
    let came = after.iter().filter(|&item| !kept(item, &old));
    Some(gone.chain(came).collect())
}
