//! Editor-side `Pad` mirror, pad-stack overrides, side enum, and
//! courtyard rect, and the draft's `FootprintContent` that holds the pads and
//! the sketch solve state. Pure data types — no canvas state, no tool state.
//! UI-free: the footprint draft's history steps hold these pads, so this
//! module is listed as UI-free in `scripts/uifree-state.txt` (#3314). The
//! footprint editor reaches them through `library::editor::footprint::state`;
//! `EditorPad::primary_layer` lives beside `FpLayer` in
//! `library/editor/footprint/layers.rs`.

use signex_library::{LayerId, Pad, PadKind, PadShape};
use signex_sketch::attr::{ElectricalType, PadFeature, TestpointFlags};
use signex_sketch::expr::eval::{EvalContext, eval};
use signex_sketch::expr::parse::parse;
use signex_types::pad_thermal::PadThermal;

/// Default new-pad size in mm.
pub(crate) const NEW_PAD_SIZE_MM: f64 = 1.0;

/// Drill (mm) a pad gets when it moves to Multi-Layer with no hole
/// and no placement default to take one from.
pub const DEFAULT_THROUGH_HOLE_DRILL_MM: f64 = 0.8;

/// One pad in the editor canvas. A subset of [`signex_library::Pad`] —
/// we only carry the fields the canvas renders or hit-tests. Persisted
/// fields the canvas does not draw ride along in [`PadPassthrough`], so
/// `FootprintContent::sync_pads_to_primitive` writes back
/// exactly what the file carried.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorPad {
    pub number: String,
    pub position_mm: (f64, f64),
    pub size_mm: (f64, f64),
    pub kind: PadKind,
    pub shape: PadShape,
    /// Layers the pad lives on — first entry is treated as the
    /// primary layer for hit-test/visibility gating.
    pub layers: Vec<LayerId>,
    /// v0.15 — bidirectional sketch ↔ pads link.
    pub sketch_entity_id: Option<signex_sketch::id::SketchEntityId>,
    /// v0.16 — outline-corner Points minted when the pad enters Sketch
    /// mode. Order: `[ne, se, sw, nw]`. Construction-flagged.
    pub corner_entity_ids: Option<[signex_sketch::id::SketchEntityId; 4]>,
    /// v0.16.6 — pad rotation in degrees.
    pub rotation_deg: f64,
    /// v0.18.12 — drill diameter (mm) for through-hole / NPT pads.
    pub drill_diameter_mm: Option<f64>,
    /// v0.20 — per-pad paste, mask and thermal overrides of the pad stack.
    pub stack: PadStackUi,
    /// v0.20 — top-side surface treatment.
    pub feature_top: PadFeature,
    /// v0.20 — bottom-side surface treatment.
    pub feature_bottom: PadFeature,
    /// v0.20 — test-point participation flags.
    pub testpoint: TestpointFlags,
    /// v0.20 — pad-template name. Empty = no template.
    pub template: String,
    /// v0.20 — pad-template library reference. Empty = local.
    pub template_library: String,
    /// v0.20 — the pad's electrical type (load, source or terminator).
    pub electrical_type: ElectricalType,
    /// v0.20 — net assignment. Empty = unassigned.
    pub net: String,
    /// v0.20 — locked flag.
    pub locked: bool,
    /// v0.20 — Pad Hole tolerance ± (mm).
    pub hole_tolerance_plus_mm: Option<f64>,
    pub hole_tolerance_minus_mm: Option<f64>,
    /// v0.20 — Pad Hole rotation (Slot/Rectangular orientation).
    pub hole_rotation_deg: Option<f64>,
    /// v0.20 — Copper offset relative to hole centre.
    pub copper_offset_x_mm: Option<f64>,
    pub copper_offset_y_mm: Option<f64>,
    /// v0.24 Phase 1 (Track A stub) — Per-pad parametric handles.
    pub shape_params: ShapeParamMap,
    /// Persisted `Pad` fields with no editor UI (see [`PadPassthrough`]).
    pub passthrough: PadPassthrough,
}

/// Persisted `Pad` fields the canvas does not draw. They live on
/// [`EditorPad`] so `from_pad` -> `to_pad` is lossless: a field with no
/// home here is erased from the saved file on the first edit. A new
/// un-modelled `Pad` field belongs in this struct. The Properties panel
/// edits the slot length; the two margins have no editor UI.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PadPassthrough {
    /// Oval-slot length (mm) of the drill; `None` = round drill.
    pub drill_slot_length_mm: Option<f64>,
    /// Global solder-mask margin fallback (mm).
    pub solder_mask_margin_mm: Option<f64>,
    /// Global paste margin fallback (mm).
    pub paste_margin_mm: Option<f64>,
}

/// v0.24 Phase 1 — per-pad parametric handle map. Type alias keeps
/// the field flexible for Phase 2 to swap in a dedicated struct if
/// the linked/unlinked semantics get richer.
pub type ShapeParamMap = std::collections::HashMap<String, String>;

/// v0.20 — UI-side mirror of `Pad`'s pad-stack override fields. All
/// values in mm (already evaluated). `None` on a margin override
/// means "use the rule-driven / global value"; `true` on a tented
/// flag means "skip the mask opening on that side".
#[derive(Debug, Clone, PartialEq)]
pub struct PadStackUi {
    pub paste_margin_top: Option<f64>,
    pub paste_margin_bottom: Option<f64>,
    pub paste_enabled_top: bool,
    pub paste_enabled_bottom: bool,
    pub mask_margin_top: Option<f64>,
    pub mask_margin_bottom: Option<f64>,
    pub mask_tented_top: bool,
    pub mask_tented_bottom: bool,
    pub thermal_relief: bool,
    pub corner_radius_pct: Option<f64>,
    /// The pad's own thermal relief air gap, spoke width and spokes
    /// (#2593); each `None` is Rule.
    pub thermal: PadThermal,
}

impl Default for PadStackUi {
    fn default() -> Self {
        Self {
            paste_margin_top: None,
            paste_margin_bottom: None,
            paste_enabled_top: true,
            paste_enabled_bottom: true,
            mask_margin_top: None,
            mask_margin_bottom: None,
            mask_tented_top: false,
            mask_tented_bottom: false,
            thermal_relief: true,
            corner_radius_pct: None,
            thermal: PadThermal::RULE,
        }
    }
}

impl EditorPad {
    /// Keep the hole consistent with the copper side. A single-copper-
    /// layer pad has nothing for a hole to pass through, so Top /
    /// Bottom clears the drill and its slot (a hidden drill would
    /// still reach bake and output). Multi-Layer gives a hole-less
    /// pad `default_drill_mm`; an existing hole is kept. A
    /// non-plated hole pad is the hole itself and is never touched.
    pub fn apply_side_drill(&mut self, side: PadSide, default_drill_mm: f64) {
        if matches!(self.kind, PadKind::NptHole) {
            return;
        }
        match side {
            PadSide::Top | PadSide::Bottom => {
                self.drill_diameter_mm = None;
                self.passthrough.drill_slot_length_mm = None;
            }
            PadSide::All => {
                self.drill_diameter_mm.get_or_insert(default_drill_mm);
            }
        }
    }

    pub fn new_default(number: String, position_mm: (f64, f64)) -> Self {
        Self {
            number,
            position_mm,
            size_mm: (NEW_PAD_SIZE_MM, NEW_PAD_SIZE_MM),
            kind: PadKind::Smd,
            shape: PadShape::Rect,
            layers: vec![
                LayerId::new("F.Cu"),
                LayerId::new("F.Mask"),
                LayerId::new("F.Paste"),
            ],
            sketch_entity_id: None,
            corner_entity_ids: None,
            rotation_deg: 0.0,
            drill_diameter_mm: None,
            stack: PadStackUi::default(),
            feature_top: PadFeature::None,
            feature_bottom: PadFeature::None,
            testpoint: TestpointFlags::default(),
            template: String::new(),
            template_library: String::new(),
            electrical_type: ElectricalType::Load,
            net: String::new(),
            locked: false,
            hole_tolerance_plus_mm: None,
            hole_tolerance_minus_mm: None,
            hole_rotation_deg: None,
            copper_offset_x_mm: None,
            copper_offset_y_mm: None,
            shape_params: ShapeParamMap::new(),
            passthrough: PadPassthrough::default(),
        }
    }

    /// v0.18.12 — non-plated through hole. No copper / mask / paste
    /// layers; the drill is the visible footprint feature.
    pub fn new_npt_hole(number: String, position_mm: (f64, f64), drill_mm: f64) -> Self {
        let d = drill_mm.max(0.05);
        Self {
            number,
            position_mm,
            size_mm: (d, d),
            kind: PadKind::NptHole,
            shape: PadShape::Round,
            layers: Vec::new(),
            sketch_entity_id: None,
            corner_entity_ids: None,
            rotation_deg: 0.0,
            drill_diameter_mm: Some(d),
            stack: PadStackUi::default(),
            feature_top: PadFeature::None,
            feature_bottom: PadFeature::None,
            testpoint: TestpointFlags::default(),
            template: String::new(),
            template_library: String::new(),
            electrical_type: ElectricalType::Load,
            net: String::new(),
            locked: false,
            hole_tolerance_plus_mm: None,
            hole_tolerance_minus_mm: None,
            hole_rotation_deg: None,
            copper_offset_x_mm: None,
            copper_offset_y_mm: None,
            shape_params: ShapeParamMap::new(),
            passthrough: PadPassthrough::default(),
        }
    }

    /// Un-rotated, axis-aligned half-extent box (min_x, min_y, max_x,
    /// max_y) in mm.
    ///
    /// This is the PAD-LOCAL frame — `rotation_deg` is deliberately
    /// ignored. Only callers that reason in the pad's own frame want
    /// this (the chamfer / round-rect anchor derivation in
    /// `pad_to_sketch::solve`). Anything asking "where does this pad
    /// actually sit on the board" wants [`Self::rotated_aabb_mm`] or
    /// [`Self::rotated_corners_mm`] instead — reading the un-rotated
    /// box is what left hit-test, courtyard, rubber-band and the pad
    /// renderer all disagreeing with the drawn copper.
    pub fn bbox_mm(&self) -> (f64, f64, f64, f64) {
        let (cx, cy) = self.position_mm;
        let (w, h) = self.size_mm;
        (cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0)
    }

    /// Rotate a free VECTOR (a delta — no translation applied) from the
    /// pad's own frame into world mm.
    pub fn rotate_delta_to_world_mm(&self, dx: f64, dy: f64) -> (f64, f64) {
        if self.rotation_deg == 0.0 {
            return (dx, dy);
        }
        let (sin, cos) = self.rotation_deg.to_radians().sin_cos();
        (dx * cos - dy * sin, dx * sin + dy * cos)
    }

    /// Inverse of [`Self::rotate_delta_to_world_mm`].
    pub fn rotate_delta_to_local_mm(&self, dx: f64, dy: f64) -> (f64, f64) {
        if self.rotation_deg == 0.0 {
            return (dx, dy);
        }
        let (sin, cos) = self.rotation_deg.to_radians().sin_cos();
        (dx * cos + dy * sin, -dx * sin + dy * cos)
    }

    /// Map a POINT given in the pad's own frame — the frame
    /// [`Self::bbox_mm`] is expressed in — into world mm.
    ///
    /// Every position derived off `bbox_mm` (round-rect arc anchors,
    /// chamfer anchors, oval arc centres, the resized-edge corner
    /// targets) has to come back through here, or the derived geometry
    /// stays axis-aligned while the corners it is supposed to join turn
    /// with the pad, and the outline no longer closes.
    pub fn local_to_world_mm(&self, x: f64, y: f64) -> (f64, f64) {
        let (cx, cy) = self.position_mm;
        let (dx, dy) = self.rotate_delta_to_world_mm(x - cx, y - cy);
        (cx + dx, cy + dy)
    }

    /// Inverse of [`Self::local_to_world_mm`] — takes a world point into
    /// the pad's own frame, where the axis-aligned reasoning that
    /// `bbox_mm` supports is valid again.
    pub fn world_to_local_mm(&self, x: f64, y: f64) -> (f64, f64) {
        let (cx, cy) = self.position_mm;
        let (dx, dy) = self.rotate_delta_to_local_mm(x - cx, y - cy);
        (cx + dx, cy + dy)
    }

    /// The four half-extent corners rotated about `position_mm` by
    /// `rotation_deg`, in `[ne, se, sw, nw]` order — the order the
    /// sketch-mirror corner code already assumes.
    pub fn rotated_corners_mm(&self) -> [(f64, f64); 4] {
        let (xmin, ymin, xmax, ymax) = self.bbox_mm();
        // [ne, se, sw, nw].
        [(xmax, ymin), (xmax, ymax), (xmin, ymax), (xmin, ymin)]
            .map(|(x, y)| self.local_to_world_mm(x, y))
    }

    /// Axis-aligned bounding box of the ROTATED pad, in mm. Equals
    /// [`Self::bbox_mm`] at zero rotation and grows to enclose the
    /// turned copper otherwise.
    pub fn rotated_aabb_mm(&self) -> (f64, f64, f64, f64) {
        if self.rotation_deg == 0.0 {
            return self.bbox_mm();
        }
        let corners = self.rotated_corners_mm();
        corners.iter().skip(1).fold(
            (corners[0].0, corners[0].1, corners[0].0, corners[0].1),
            |(x0, y0, x1, y1), &(x, y)| (x0.min(x), y0.min(y), x1.max(x), y1.max(y)),
        )
    }

    /// Mirror every mirror-sensitive field about the pad's OWN
    /// vertical axis (local `x → -x`). This is what moving a pad to
    /// the other side of the board does to its copper.
    ///
    /// `signex_bake::pad` consumes each of these verbatim with no
    /// side-based mirroring of its own, so the stored data IS the
    /// baked geometry. Mirroring only a subset bakes a shape that is
    /// neither the front nor the back one — a Chamfered pad flipped
    /// with its angle negated but its corner flags left alone keeps
    /// the chamfer on the wrong corner and the part will not seat.
    /// Every field that changes under `x → -x` therefore moves here
    /// together, or none of them do.
    ///
    /// Pad POSITION is deliberately untouched: this mirrors each pad
    /// in place. Mirroring the layout about the footprint origin is a
    /// different operation and does not exist yet.
    ///
    /// Negating a zero gives `-0.0` (and `rem_euclid` keeps that sign),
    /// which the panel shows as `-0`; every negation adds `0.0`, which
    /// turns only a negative zero positive (#2858).
    pub fn mirror_about_own_vertical_axis(&mut self) {
        let mirrored_angle = |deg: f64| (-deg).rem_euclid(360.0) + 0.0;
        let negated = |v: f64| -v + 0.0;
        self.rotation_deg = mirrored_angle(self.rotation_deg);
        self.hole_rotation_deg = self.hole_rotation_deg.map(mirrored_angle);
        self.copper_offset_x_mm = self.copper_offset_x_mm.map(negated);
        match &mut self.shape {
            PadShape::Chamfered { corners, .. } => {
                std::mem::swap(&mut corners.top_left, &mut corners.top_right);
                std::mem::swap(&mut corners.bottom_left, &mut corners.bottom_right);
            }
            PadShape::Custom(poly) => {
                for p in poly.points.iter_mut() {
                    p[0] = negated(p[0]);
                }
            }
            // The +x and −x edges swap; the +y and −y edges stay.
            PadShape::Trapezoid { delta } => delta[1] = negated(delta[1]),
            // Round / Rect / RoundRect / Oval are symmetric about
            // their own vertical axis — nothing to mirror.
            PadShape::Round | PadShape::Rect | PadShape::RoundRect { .. } | PadShape::Oval => {}
        }
    }

    /// Point-in-pad containment, rotation-aware. Inverse-rotates the
    /// probe into the pad's own frame and compares against the half
    /// extents, so a turned pad is hit on its real copper rather than
    /// on the axis-aligned box it would occupy unrotated.
    pub fn contains_mm(&self, x: f64, y: f64) -> bool {
        let (cx, cy) = self.position_mm;
        let (hw, hh) = (self.size_mm.0 / 2.0, self.size_mm.1 / 2.0);
        let (lx, ly) = self.rotate_delta_to_local_mm(x - cx, y - cy);
        lx.abs() <= hw && ly.abs() <= hh
    }

    pub(crate) fn from_pad(p: &Pad) -> Self {
        Self {
            number: p.number.clone(),
            position_mm: (p.position[0], p.position[1]),
            size_mm: (p.size[0], p.size[1]),
            kind: p.kind,
            shape: p.shape.clone(),
            layers: p.layers.clone(),
            sketch_entity_id: None,
            corner_entity_ids: None,
            rotation_deg: p.rotation,
            drill_diameter_mm: p.drill.as_ref().map(|d| d.diameter),
            stack: PadStackUi {
                paste_margin_top: p.paste_margin_top,
                paste_margin_bottom: p.paste_margin_bottom,
                paste_enabled_top: p.paste_enabled_top,
                paste_enabled_bottom: p.paste_enabled_bottom,
                mask_margin_top: p.mask_margin_top,
                mask_margin_bottom: p.mask_margin_bottom,
                mask_tented_top: p.mask_tented_top,
                mask_tented_bottom: p.mask_tented_bottom,
                thermal_relief: p.thermal_relief,
                corner_radius_pct: p.corner_radius_pct,
                thermal: p.thermal,
            },
            feature_top: p.feature_top,
            feature_bottom: p.feature_bottom,
            testpoint: p.testpoint,
            template: p.template.clone(),
            template_library: p.template_library.clone(),
            electrical_type: p.electrical_type,
            net: p.net.clone(),
            locked: p.locked,
            hole_tolerance_plus_mm: p.hole_tolerance_plus_mm,
            hole_tolerance_minus_mm: p.hole_tolerance_minus_mm,
            hole_rotation_deg: p.hole_rotation_deg,
            copper_offset_x_mm: p.copper_offset_x_mm,
            copper_offset_y_mm: p.copper_offset_y_mm,
            shape_params: ShapeParamMap::new(),
            passthrough: PadPassthrough {
                drill_slot_length_mm: p.drill.as_ref().and_then(|d| d.slot_length),
                solder_mask_margin_mm: p.solder_mask_margin,
                paste_margin_mm: p.paste_margin,
            },
        }
    }

    pub(crate) fn to_pad(&self) -> Pad {
        let drill = self.drill_diameter_mm.map(|d| signex_library::Drill {
            diameter: d,
            slot_length: self.passthrough.drill_slot_length_mm,
        });
        Pad {
            number: self.number.clone(),
            kind: self.kind,
            shape: self.shape.clone(),
            size: [self.size_mm.0, self.size_mm.1],
            position: [self.position_mm.0, self.position_mm.1],
            rotation: self.rotation_deg,
            layers: self.layers.clone(),
            drill,
            solder_mask_margin: self.passthrough.solder_mask_margin_mm,
            paste_margin: self.passthrough.paste_margin_mm,
            template: self.template.clone(),
            template_library: self.template_library.clone(),
            paste_margin_top: self.stack.paste_margin_top,
            paste_margin_bottom: self.stack.paste_margin_bottom,
            paste_enabled_top: self.stack.paste_enabled_top,
            paste_enabled_bottom: self.stack.paste_enabled_bottom,
            mask_margin_top: self.stack.mask_margin_top,
            mask_margin_bottom: self.stack.mask_margin_bottom,
            mask_tented_top: self.stack.mask_tented_top,
            mask_tented_bottom: self.stack.mask_tented_bottom,
            thermal_relief: self.stack.thermal_relief,
            corner_radius_pct: self.stack.corner_radius_pct,
            feature_top: self.feature_top,
            feature_bottom: self.feature_bottom,
            testpoint: self.testpoint,
            electrical_type: self.electrical_type,
            net: self.net.clone(),
            locked: self.locked,
            hole_tolerance_plus_mm: self.hole_tolerance_plus_mm,
            hole_tolerance_minus_mm: self.hole_tolerance_minus_mm,
            hole_rotation_deg: self.hole_rotation_deg,
            copper_offset_x_mm: self.copper_offset_x_mm,
            copper_offset_y_mm: self.copper_offset_y_mm,
            thermal: self.stack.thermal,
        }
    }
}

/// Pad copper side mirror — UI-side label-bearing enum. The sketch
/// crate has the same shape at `signex_sketch::attr::PadSide`; this
/// type wraps it for the app's panel/dispatcher boundary so the panel
/// doesn't pull in the sketch crate's constraint-residual surface.
///
/// HI-24: variants MUST stay in lockstep with `signex_sketch::attr::PadSide`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PadSide {
    #[default]
    Top,
    Bottom,
    All,
}

impl PadSide {
    pub const ALL_OPTIONS: &'static [PadSide] = &[PadSide::Top, PadSide::Bottom, PadSide::All];
    pub fn label(self) -> &'static str {
        match self {
            PadSide::Top => "Top Layer",
            PadSide::Bottom => "Bottom Layer",
            PadSide::All => "Multi-Layer",
        }
    }
}

impl std::fmt::Display for PadSide {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

impl From<signex_sketch::attr::PadSide> for PadSide {
    fn from(value: signex_sketch::attr::PadSide) -> Self {
        match value {
            signex_sketch::attr::PadSide::Top => PadSide::Top,
            signex_sketch::attr::PadSide::Bottom => PadSide::Bottom,
            signex_sketch::attr::PadSide::All => PadSide::All,
        }
    }
}

impl From<PadSide> for signex_sketch::attr::PadSide {
    fn from(value: PadSide) -> Self {
        match value {
            PadSide::Top => signex_sketch::attr::PadSide::Top,
            PadSide::Bottom => signex_sketch::attr::PadSide::Bottom,
            PadSide::All => signex_sketch::attr::PadSide::All,
        }
    }
}

/// The part of a footprint draft's content that the file does not hold yet
/// (#3314): the editing copy of the active footprint's pads, written into the
/// file before every save and autosave, the courtyard fitted to them, and the
/// sketch solve's results and owed work. The draft owns it; the editor's view
/// reaches it beside its own state through `FootprintDocument::with_parts`.
#[derive(Debug, Clone)]
pub struct FootprintContent {
    /// The authoritative pad list of the active footprint.
    pub pads: Vec<EditorPad>,
    /// `true` when the courtyard polygon should track the pad bbox.
    pub auto_fit_courtyard: bool,
    pub courtyard_mm: Option<CourtyardRect>,
    /// Phase 5.3: shared LM solver config.
    pub sketch_solver: signex_sketch::solver::Solver,
    /// Output of the most recent solve.
    pub last_solve: Option<signex_sketch::solver::FullSolveOutput>,
    /// Bookkeeping for the off-thread drag solve (#1047).
    pub sketch_solve: crate::app::footprint_solve::SketchSolveSlot,
    /// Centre Points a switch to Polar minted (#2596), removed again when
    /// the pattern leaves Polar and nothing uses them. Each undo step keeps
    /// the set as it was (`FootprintHistorySnapshot`), so undo and redo give
    /// it back (#3232). Session only: after a reload such a centre counts as
    /// drawn and stays.
    pub switch_minted_centres: std::collections::HashSet<signex_sketch::id::SketchEntityId>,
}

impl FootprintContent {
    /// Content holding `pads`, with nothing solved, owed or minted and the
    /// courtyard not fitted.
    pub fn new(pads: Vec<EditorPad>, sketch_solver: signex_sketch::solver::Solver) -> Self {
        Self {
            pads,
            // v0.26-I — auto-courtyard mode removed; courtyard is
            // authored explicitly via silk graphic / sketch entity.
            auto_fit_courtyard: false,
            courtyard_mm: None,
            sketch_solver,
            last_solve: None,
            sketch_solve: Default::default(),
            switch_minted_centres: std::collections::HashSet::new(),
        }
    }

    /// The editor switched to another footprint of the same file, whose
    /// pads are `pads`: everything else starts over as on a fresh open. The
    /// solve slot gets a new instance, so an answer for the footprint left
    /// behind is never applied; the solver keeps only its clock. The minted
    /// centres are kept (their ids are unique, so another footprint's never
    /// match), and a sketched footprint owes its display solve again, as on
    /// open (#3343).
    pub fn switched_to(&mut self, pads: Vec<EditorPad>, sketched: bool) {
        let sketch_solver = signex_sketch::solver::Solver {
            clock: self.sketch_solver.clock,
            ..Default::default()
        };
        let minted = std::mem::take(&mut self.switch_minted_centres);
        *self = Self::new(pads, sketch_solver);
        self.switch_minted_centres = minted;
        if sketched {
            self.sketch_solve.owe_open_solve();
        }
    }
}

/// Auto-fit courtyard rectangle in mm. Built by
/// `FootprintContent::recompute_courtyard`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CourtyardRect {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

/// Slack on each side of the pad bounding box when auto-fitting the
/// courtyard polygon.
pub(crate) const COURTYARD_SLACK_MM: f64 = 0.25;

/// Re-attach each pad's `sketch_entity_id` from the sketch itself, by
/// matching the `PadAttr.number` the centre `Point` carries.
///
/// `EditorPad::from_pad` cannot restore it — the link has no home on
/// `Pad`, so every pad rebuilt from the primitive comes back with
/// `sketch_entity_id: None`. That is silent data loss on the next
/// edit, not a cosmetic gap: `mirror_move_pad_in_sketch` and
/// `mirror_delete_pad_from_sketch` both early-return on a `None` link,
/// so after a save + reopen a Pads-mode move left the pad's whole
/// outline stranded at its old position (the bake then emits copper
/// from the stranded geometry) and a Pads-mode delete left the outline
/// AND its `PadAttr`-carrying centre behind, resurrecting the deleted
/// pad on the next bake.
///
/// The sketch is the durable side of the link, so it is the side the
/// link is rebuilt from. Shared by `FootprintContent::from_footprint`
/// (open / reopen) and `refresh_pads_from_primitive` (post-bake
/// refresh) so the two loaders cannot drift apart.
///
/// # Pad numbers are NOT unique
///
/// Nothing in signex enforces a unique pad number — the Properties
/// field takes any string and `next_pad_defaults.designator_override`
/// stamps one number onto every pad placed after it, which is how a
/// shared-designator row / thermal / shield pad set is authored. Each
/// such pad still mints its OWN `PadAttr`-bearing centre, so a plain
/// number → id map is last-wins and hands several pads the SAME
/// centre. Aliased that way, a Pads-mode delete of one pad runs the
/// delete mirror against ANOTHER pad's geometry and its `PadAttr`
/// ledger: that pad's whole outline goes, the pad itself stays in the
/// list, and since the bake resolves copper from the sketch its copper
/// silently vanishes from the export. A move aliases the same way.
///
/// So the number is only the first half of the key. Positions
/// disambiguate a collision — exactly, never by epsilon, and the pad
/// centre's `Point` is written from `pad.position_mm` verbatim. If a
/// collision survives that (two pads sharing a number AND a position),
/// the link is REFUSED: an unlinked pad makes both mirrors early-return,
/// which is the pre-fix #142 behaviour — stale geometry, but never
/// another pad's geometry destroyed.
pub(crate) fn relink_pads_to_sketch(pads: &mut [EditorPad], fp: &signex_library::Footprint) {
    use std::collections::HashMap;

    let Some(sketch) = fp.sketch.as_ref() else {
        return;
    };
    let mut by_number: HashMap<&str, Vec<(PosKey, signex_sketch::id::SketchEntityId)>> =
        HashMap::new();
    for e in &sketch.entities {
        if let (Some(attr), signex_sketch::entity::EntityKind::Point { x, y }) =
            (e.pad.as_ref(), &e.kind)
        {
            by_number
                .entry(attr.number.as_str())
                .or_default()
                .push((pos_key(*x, *y), e.id));
        }
    }
    // Two pads that share a number are ambiguous from the pad side
    // too, and two that share a number AND a position are ambiguous
    // even after the tie-break. Counted up front so the loop below can
    // refuse instead of aliasing.
    let mut number_claims: HashMap<String, usize> = HashMap::new();
    let mut exact_claims: HashMap<(String, PosKey), usize> = HashMap::new();
    for pad in pads.iter() {
        *number_claims.entry(pad.number.clone()).or_default() += 1;
        *exact_claims
            .entry((pad.number.clone(), pad_pos_key(pad)))
            .or_default() += 1;
    }
    for pad in pads.iter_mut() {
        if pad.sketch_entity_id.is_some() {
            continue;
        }
        let Some(candidates) = by_number.get(pad.number.as_str()) else {
            continue;
        };
        pad.sketch_entity_id = resolve_link(pad, candidates, &number_claims, &exact_claims);
    }
}

/// Bit-exact position key. `f64::to_bits` because "same point" in this
/// repo is exact equality — an epsilon compare here would be the same
/// aliasing bug with extra steps.
type PosKey = (u64, u64);

fn pos_key(x: f64, y: f64) -> PosKey {
    (x.to_bits(), y.to_bits())
}

fn pad_pos_key(pad: &EditorPad) -> PosKey {
    pos_key(pad.position_mm.0, pad.position_mm.1)
}

/// Pick `pad`'s centre out of the candidates sharing its number, or
/// `None` when the answer is not unambiguous. See the collision section
/// on [`relink_pads_to_sketch`] for why `None` is the safe answer.
fn resolve_link(
    pad: &EditorPad,
    candidates: &[(PosKey, signex_sketch::id::SketchEntityId)],
    number_claims: &std::collections::HashMap<String, usize>,
    exact_claims: &std::collections::HashMap<(String, PosKey), usize>,
) -> Option<signex_sketch::id::SketchEntityId> {
    let key = pad_pos_key(pad);
    // Fast path: the number identifies exactly one pad and exactly one
    // centre. No position involved, so a solver-nudged centre still
    // relinks.
    if candidates.len() == 1 && number_claims.get(&pad.number).copied().unwrap_or(0) == 1 {
        return Some(candidates[0].1);
    }
    if exact_claims
        .get(&(pad.number.clone(), key))
        .copied()
        .unwrap_or(0)
        != 1
    {
        return None;
    }
    let mut hits = candidates.iter().filter(|(k, _)| *k == key);
    match (hits.next(), hits.next()) {
        (Some((_, id)), None) => Some(*id),
        _ => None,
    }
}

/// The value in mm of a length expression that needs no parameter
/// (`0.05mm`, `0.05`, `=-0.04mm`); a plain number reads as mm. `None` for an
/// expression that names a parameter or does not parse.
pub fn literal_mm(expr: &str) -> Option<f64> {
    let body = expr.trim().trim_start_matches('=').trim();
    let quantity = parse(body)
        .ok()
        .and_then(|ast| eval(&ast, &EvalContext::default()).ok())?;
    quantity
        .as_mm()
        .ok()
        .or_else(|| quantity.as_count().ok())
        .filter(|mm| mm.is_finite())
}
