//! The core-bound half of a `.snxfpt` editor (ADR-0006, "Before 4a"): the
//! content, its history and its save bookkeeping. The GUI half is
//! `FootprintEditorView`; both live in `FootprintDocument`, which keeps Undo
//! and Redo because a step also gives back the view's selection. Nothing here
//! may name an iced or canvas type (`scripts/check_uifree_state.sh`).
//!
//! The authoritative pad list is `content.pads` (#3314), so `file` can be
//! stale until `sync_pads_to_primitive` runs (before every save and
//! autosave). The content's operations live here too: building it from a
//! footprint, the pad edits, the auto-fit courtyard, the write back into the
//! file and the pad↔sketch attribute mirror it runs.

use signex_library::primitive::footprint::{PadKind as LibPadKind, PadShape as LibPadShape};
use signex_library::{Footprint, FootprintFile, FpGrid};
use signex_sketch::attr::{
    ChamferedCorners as SkChamferedCorners, CustomPadShape, DrillSpec, PadShape as SkPadShape,
    PadStackOverrides,
};
use signex_sketch::sketch::SketchData;

use super::footprint_history::{FieldEditKey, FootprintHistorySnapshot};
use super::footprint_pad::{
    COURTYARD_SLACK_MM, CourtyardRect, EditorPad, FootprintContent, relink_pads_to_sketch,
};

#[derive(Debug)]
pub struct FootprintDraft {
    /// Multi-footprint container backing this `.snxfpt` tab. The editor
    /// works against `file.footprints[active_idx]`; access via
    /// [`primitive`](Self::primitive) / [`primitive_mut`](Self::primitive_mut).
    pub file: FootprintFile,
    /// The container as this editor last loaded or saved it; see
    /// [`SymbolDraft::baseline`](super::SymbolDraft::baseline) (#902). Taken
    /// before the load repairs are cleared, so a repaired footprint counts as
    /// changed.
    pub baseline: FootprintFile,
    /// The snap grids the file held when this editor last loaded or saved it.
    /// Beside `baseline`, whose grids are this editor's own: a save keeps
    /// another window's where this editor left them alone (#4566).
    pub(crate) disk_grids: Vec<FpGrid>,
    /// Which footprint within the file is currently being edited. The
    /// Footprint Library left-dock panel and the canvas tab strip drive this;
    /// defaults to the first footprint.
    pub active_idx: usize,
    /// The active footprint's pads and sketch solve state (#3314).
    pub content: FootprintContent,
    /// Unsaved edits in this draft. Private: edits call [`Self::mark_dirty`];
    /// the workspace reads and clears it through `DocumentState`.
    dirty: bool,
    /// The stamp of the last container save started from this editor
    /// (`DocumentSaves::mint_generation`); `0` until one starts.
    pub save_generation: u64,
    /// Primitives of this container whose component rows a failed cascade
    /// left behind and a retry can still move; the next Save cascades them
    /// even with no new edit.
    pub cascade_owed: Vec<uuid::Uuid>,
    /// Undo / redo snapshots, capped at `FootprintDocument::HISTORY_DEPTH`,
    /// and the depth at which this draft last equalled its file, so Undo back
    /// to it reads clean (#1854). Pre-mutation snapshots are recorded ahead
    /// of each dispatcher mutation; a new one clears redo.
    pub history: signex_history::History<FootprintHistorySnapshot>,
    /// The field the last `FootprintDocument::record_edit` changed, tagged
    /// with the footprint it belonged to: a field key names a pad index or a
    /// sketch id, which only identify something within one footprint of a
    /// multi-footprint file. A text input fires one message per keystroke;
    /// while the same field keeps being edited, those edits share the one
    /// snapshot taken before the first of them, so typing a description is
    /// one undo step and does not push earlier edits out of the depth-capped
    /// history. Cleared by every other history push, undo and redo, and by a
    /// sibling switch, add or delete (anything that rewrites `active_idx`).
    pub(in crate::app) last_edit_key: Option<(FieldEditKey, usize)>,
    /// The id the last history step was given; see
    /// [`FootprintHistorySnapshot::step_id`].
    last_step_id: u64,
    /// A value from the engines' revision source when the draft is made,
    /// so a new draft is never taken for an old one, then a new one on
    /// every change of the content (an edit, an undo or redo, a rejection
    /// put back, a solve applied). The workspace turns a change into the
    /// document's revision (`state/revisions.rs`, ADR-0008 D7).
    revision: u64,
}

impl FootprintDraft {
    /// A draft of `file` on its first footprint, whose pads and solve state
    /// are `content`. `repaired` says the load repaired it, so it differs
    /// from the disk: dirty, with no clean depth.
    pub fn new(
        file: FootprintFile,
        baseline: FootprintFile,
        content: FootprintContent,
        repaired: bool,
        history_depth: usize,
    ) -> Self {
        Self {
            file,
            disk_grids: baseline.grids.clone(),
            baseline,
            active_idx: 0,
            content,
            // An arc repaired on load differs from what is on disk, so the
            // document opens dirty and a save persists the repair.
            dirty: repaired,
            save_generation: 0,
            cascade_owed: Vec::new(),
            history: if repaired {
                signex_history::History::unknown(history_depth)
            } else {
                signex_history::History::at_start(history_depth)
            },
            last_edit_key: None,
            last_step_id: 0,
            revision: signex_engine::next_revision(),
        }
    }

    /// Does this draft hold edits that are not on disk?
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// See the `revision` field.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The content changed in a way no edit marks (a solve baked): only the
    /// revision moves.
    pub(crate) fn note_change(&mut self) {
        self.revision = signex_engine::next_revision();
    }

    /// An edit changed the draft. A change at the saved depth that no
    /// undo step records leaves no step that reproduces the file, so the
    /// save point is forgotten; a recorded edit has already moved the depth
    /// (or restores the point from its snapshot, see [`Self::commit_history`]).
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
        self.history.forget_if_current();
        self.note_change();
    }

    /// Set the flag outright: a save or discard clears it.
    pub fn set_dirty(&mut self, dirty: bool) {
        self.dirty = dirty;
    }

    /// A save is writing the current content: it is the state Undo and Redo
    /// return to as clean, and the flag clears until the next edit.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
        self.dirty = false;
    }

    /// An edit was rejected and the document is as `snap` captured it: give
    /// back the save point and the flag the edit's `mark_dirty` disturbed.
    pub(crate) fn give_back_rejected_edit(&mut self, point: super::SavePoint, dirty_before: bool) {
        self.history.set_point(point);
        self.dirty = dirty_before || !self.cascade_owed.is_empty();
        self.note_change();
    }

    /// Dirty exactly when the history is away from the saved depth (or rows
    /// are still owed): the flag after an Undo or Redo.
    pub(in crate::app) fn sync_dirty_to_history(&mut self) {
        self.dirty = self.history.is_dirty() || !self.cascade_owed.is_empty();
        self.note_change();
    }

    /// Record `snap` as an undo step: clears redo and evicts the oldest step
    /// at the history depth. Not called for a rejected edit, so a rejection
    /// leaves history and redo exactly as they were.
    pub(crate) fn commit_history(
        &mut self,
        snap: FootprintHistorySnapshot,
    ) -> Option<FootprintHistorySnapshot> {
        self.history.set_point(snap.point);
        let evicted = self.history.record(snap);
        self.last_edit_key = None;
        evicted
    }

    /// The id for the next history step.
    pub(in crate::app) fn next_step_id(&mut self) -> u64 {
        self.last_step_id += 1;
        self.last_step_id
    }

    /// Borrow the footprint currently being edited. Falls back to
    /// the first footprint when `active_idx` is out of range
    /// (defensive — should never happen in practice). Panics only
    /// when the file has zero footprints, which the loader rejects.
    pub fn primitive(&self) -> &Footprint {
        let idx = self
            .active_idx
            .min(self.file.footprints.len().saturating_sub(1));
        &self.file.footprints[idx]
    }

    /// Mutable borrow of the active footprint — used by canvas
    /// mutations (add/move/delete pad etc.). Same out-of-range
    /// fallback as [`primitive`](Self::primitive).
    pub fn primitive_mut(&mut self) -> &mut Footprint {
        let idx = self
            .active_idx
            .min(self.file.footprints.len().saturating_sub(1));
        &mut self.file.footprints[idx]
    }

    /// [`Self::primitive_mut`] beside the content, borrowed disjointly.
    pub fn content_and_primitive_mut(&mut self) -> (&mut FootprintContent, &mut Footprint) {
        let idx = self
            .active_idx
            .min(self.file.footprints.len().saturating_sub(1));
        (&mut self.content, &mut self.file.footprints[idx])
    }

    /// A save bumped `versions`, by footprint uuid (#832): the file and
    /// every state an undo or redo can restore take them, so no step brings
    /// back a version the library has moved past, and the revision moves
    /// (#3935).
    pub(crate) fn take_saved_versions(
        &mut self,
        versions: &std::collections::HashMap<uuid::Uuid, String>,
    ) {
        if versions.is_empty() {
            return;
        }
        for file in self.files_mut() {
            super::footprint_history::apply_footprint_versions(file, versions);
        }
        self.note_change();
    }

    /// The STEP models a save embedded from `step/` (#3107) join the file
    /// and every state an undo or redo can restore: the saved step still
    /// holds what the file on disk holds, so a Save As from it keeps them
    /// (#3935).
    pub(crate) fn take_saved_models(&mut self, models: &signex_library::EmbeddedModels) {
        for file in self.files_mut() {
            file.models.absorb(models);
        }
    }

    /// The live file and the file of every undo and redo state, those a
    /// pending sketch solve holds aside too.
    fn files_mut(&mut self) -> impl Iterator<Item = &mut FootprintFile> {
        let held = self.content.sketch_solve.held_steps_mut();
        let steps = self.history.states_mut().chain(held);
        std::iter::once(&mut self.file).chain(steps.map(|s| &mut s.file))
    }
}

impl FootprintContent {
    /// The pads of `fp`, linked to its sketch, as the editor edits them.
    pub fn pads_of(fp: &Footprint) -> Vec<EditorPad> {
        let mut pads: Vec<EditorPad> = fp.pads.iter().map(EditorPad::from_pad).collect();
        // Rebuild the sketch link from the sketch — `from_pad` cannot,
        // and without it every mirror early-returns after a reopen.
        relink_pads_to_sketch(&mut pads, fp);
        if let Some(sketch) = fp.sketch.as_ref() {
            seed_pads_from_sketch_attrs(&mut pads, sketch);
        }
        pads
    }

    /// Content of footprint `fp` as a fresh open finds it.
    pub fn from_footprint(fp: &Footprint) -> Self {
        Self::with_pads(Self::pads_of(fp))
    }

    /// Content with no pads.
    pub fn empty() -> Self {
        Self::with_pads(Vec::new())
    }

    fn with_pads(pads: Vec<EditorPad>) -> Self {
        let mut content = Self::new(
            pads,
            signex_sketch::solver::Solver {
                clock: super::footprint_solve::host_clock,
                ..Default::default()
            },
        );
        content.recompute_courtyard();
        content
    }

    /// Auto-incremented pad number — picks the next integer above the
    /// current max, or "1" if none of the pads parse as integers.
    pub fn next_pad_number(&self) -> String {
        let max_int = self
            .pads
            .iter()
            .filter_map(|p| p.number.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("{}", max_int + 1)
    }

    /// Move the pad at `idx` to a new world position.
    pub fn move_pad(&mut self, idx: usize, x_mm: f64, y_mm: f64) {
        if let Some(pad) = self.pads.get_mut(idx) {
            pad.position_mm = (x_mm, y_mm);
            self.recompute_courtyard();
        }
    }

    /// v0.14 — translate every pad in `indices` by `(dx, dy)` mm.
    /// Backs the active-bar "Move Selection by X, Y…" nudge. Out-of-
    /// range indices are skipped; the courtyard is recomputed once at
    /// the end. Returns the moved pad indices (in the order given,
    /// minus any out-of-range entries) so the caller can mirror exactly
    /// those pads into the backing sketch.
    pub fn nudge_pads(&mut self, indices: &[usize], dx: f64, dy: f64) -> Vec<usize> {
        let mut moved = Vec::with_capacity(indices.len());
        for &i in indices {
            if let Some(pad) = self.pads.get_mut(i) {
                let (x, y) = pad.position_mm;
                pad.position_mm = (x + dx, y + dy);
                moved.push(i);
            }
        }
        if !moved.is_empty() {
            self.recompute_courtyard();
        }
        moved
    }

    /// Recompute the courtyard polygon when auto-fit is enabled.
    pub fn recompute_courtyard(&mut self) {
        if !self.auto_fit_courtyard {
            return;
        }
        if self.pads.is_empty() {
            self.courtyard_mm = None;
            return;
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for pad in &self.pads {
            let (x0, y0, x1, y1) = pad.rotated_aabb_mm();
            if x0 < min_x {
                min_x = x0;
            }
            if y0 < min_y {
                min_y = y0;
            }
            if x1 > max_x {
                max_x = x1;
            }
            if y1 > max_y {
                max_y = y1;
            }
        }
        self.courtyard_mm = Some(CourtyardRect {
            min_x: min_x - COURTYARD_SLACK_MM,
            min_y: min_y - COURTYARD_SLACK_MM,
            max_x: max_x + COURTYARD_SLACK_MM,
            max_y: max_y + COURTYARD_SLACK_MM,
        });
    }

    /// Toggle the auto-fit courtyard flag.
    pub fn toggle_auto_fit(&mut self) {
        self.auto_fit_courtyard = !self.auto_fit_courtyard;
        self.recompute_courtyard();
    }

    /// Write the pad list back onto the primitive. Called after every
    /// mutation so the saved row sees the current pad layout. Other
    /// Footprint fields (graphics, body_3d, etc.) are left untouched —
    /// they're edited by their own panes. A rename of the pad the Pin 1
    /// marker names moves the marker with it (#4219).
    pub fn sync_pads_to_primitive(content: &Self, fp: &mut Footprint) {
        let pads: Vec<_> = content.pads.iter().map(EditorPad::to_pad).collect();
        fp.generated.follow_renamed_pad(&fp.pads, &pads);
        fp.pads = pads;
        if let Some(c) = content.courtyard_mm {
            fp.courtyard = signex_library::Polygon::new(vec![
                [c.min_x, c.min_y],
                [c.max_x, c.min_y],
                [c.max_x, c.max_y],
                [c.min_x, c.max_y],
            ]);
        }
        // v0.22 Phase D1 — Pads-mode → Sketch attribute mirror, defined
        // below; `pad_to_sketch` re-exports it at its old path.
        if let Some(sketch) = fp.sketch.as_mut() {
            mirror_pad_attrs_into_sketch(&content.pads, sketch);
        }
        signex_bake::bake_generated(fp);
    }
}

/// v0.22 Phase D1 — Pads-mode → Sketch attribute mirror. Push every
/// editor-owned pad field onto the `PadAttr` carried by the pad's
/// centre `Point`, for each pad that has one.
///
/// Lives in this UI-free module (#3314) because the content's write back
/// runs it; `library::editor::footprint::pad_to_sketch` re-exports it for
/// the editor's update handlers.
pub fn mirror_pad_attrs_into_sketch(pads: &[EditorPad], sketch: &mut SketchData) {
    for pad in pads {
        let Some(id) = pad.sketch_entity_id else {
            continue;
        };
        let Some(entity) = sketch.entities.iter_mut().find(|e| e.id == id) else {
            continue;
        };
        let Some(attr) = entity.pad.as_mut() else {
            continue;
        };
        attr.number = pad.number.clone();
        attr.net = pad.net.clone();
        attr.locked = pad.locked;
        attr.electrical_type = pad.electrical_type;
        attr.template = pad.template.clone();
        attr.library = pad.template_library.clone();
        attr.feature_top = pad.feature_top;
        attr.feature_bottom = pad.feature_bottom;
        attr.testpoint = pad.testpoint;
        attr.hole_tolerance_plus_mm = pad.hole_tolerance_plus_mm;
        attr.hole_tolerance_minus_mm = pad.hole_tolerance_minus_mm;
        attr.hole_rotation_deg = pad.hole_rotation_deg;
        attr.copper_offset_x_mm = pad.copper_offset_x_mm;
        attr.copper_offset_y_mm = pad.copper_offset_y_mm;
        mirror_rotation_expr(&mut attr.rotation_expr, pad.rotation_deg);
        mirror_drill(&mut attr.drill, pad);
        mirror_len_expr(
            &mut attr.mask_margin_expr,
            pad.passthrough.solder_mask_margin_mm,
        );
        mirror_len_expr(&mut attr.paste_margin_expr, pad.passthrough.paste_margin_mm);
        mirror_shape(&mut attr.shape, &pad.shape);
        mirror_stack(&mut attr.stack, pad);
    }
}

/// Open-time reconcile, the inverse of [`mirror_pad_attrs_into_sketch`]:
/// seed every linked `EditorPad` field the mirror writes (and the solve
/// rebakes) from the sketch `PadAttr`.
///
/// The sketch `PadAttr` is authoritative. A Sketch-mode edit writes only
/// `PadAttr`, and a file saved before #960 carries no extended pad columns,
/// so the `Pad` list alone would hand the first Pads-mode edit default
/// values to mirror over the sketch's real ones. Where a post-#960 file
/// holds both copies they agree (the mirror keeps them equal), and if they
/// ever differ the sketch wins, because that is what the next solve bakes.
///
/// A margin bound to a parameter (not a plain `mm` literal) cannot be read
/// without a solve; the editor keeps the baked value the `Pad` carries.
///
/// `shape_params` (the corner Arc sidecars and parameter bindings) follow
/// the same rule where the `PadAttr` carries any (#3737); a pad written
/// before that keeps its session copy.
pub fn seed_pads_from_sketch_attrs(pads: &mut [EditorPad], sketch: &SketchData) {
    for pad in pads {
        let Some(id) = pad.sketch_entity_id else {
            continue;
        };
        let Some(attr) = sketch
            .entities
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| e.pad.as_ref())
        else {
            continue;
        };
        if !attr.shape_params.is_empty() {
            pad.shape_params = attr
                .shape_params
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
        }
        pad.net = attr.net.clone();
        pad.locked = attr.locked;
        pad.electrical_type = attr.electrical_type;
        pad.template = attr.template.clone();
        pad.template_library = attr.library.clone();
        pad.feature_top = attr.feature_top;
        pad.feature_bottom = attr.feature_bottom;
        pad.testpoint = attr.testpoint;
        pad.hole_tolerance_plus_mm = attr.hole_tolerance_plus_mm;
        pad.hole_tolerance_minus_mm = attr.hole_tolerance_minus_mm;
        pad.hole_rotation_deg = attr.hole_rotation_deg;
        pad.copper_offset_x_mm = attr.copper_offset_x_mm;
        pad.copper_offset_y_mm = attr.copper_offset_y_mm;
        let st = &attr.stack;
        seed_margin(&mut pad.stack.paste_margin_top, &st.paste_top_expr);
        seed_margin(&mut pad.stack.paste_margin_bottom, &st.paste_bottom_expr);
        seed_margin(&mut pad.stack.mask_margin_top, &st.mask_top_expr);
        seed_margin(&mut pad.stack.mask_margin_bottom, &st.mask_bottom_expr);
        pad.stack.paste_enabled_top = st.paste_top_enabled;
        pad.stack.paste_enabled_bottom = st.paste_bottom_enabled;
        pad.stack.mask_tented_top = st.mask_top_tented;
        pad.stack.mask_tented_bottom = st.mask_bottom_tented;
        pad.stack.thermal_relief = st.thermal_relief;
        pad.stack.corner_radius_pct = st.corner_radius_pct;
        pad.stack.thermal = st.thermal;
    }
}

/// `None` expr -> `None`; a bare numeric literal, with or without a unit
/// suffix (exactly what [`is_numeric_literal`] accepts, so exactly what
/// [`mirror_len_expr`] may have written) -> its value in mm; anything else
/// (a parameter reference) leaves the editor value as it is. A unitless
/// number reads as mm.
pub(crate) fn seed_margin(slot: &mut Option<f64>, expr: &Option<String>) {
    let Some(e) = expr.as_deref() else {
        *slot = None;
        return;
    };
    if let Some(mm) = literal_mm(e) {
        *slot = Some(mm);
    }
}

/// The millimetres of `expr` when it is a bare number with an optional
/// unit suffix; `None` for anything that reads a parameter. The shared
/// reader (`footprint_pad::literal_mm`) gives its value, and a number the
/// expression parser does not take (`1e3`) still reads as mm.
pub fn literal_mm(expr: &str) -> Option<f64> {
    if !is_numeric_literal(expr) {
        return None;
    }
    let body = expr.trim().trim_start_matches('=').trim();
    super::footprint_pad::literal_mm(expr)
        .or_else(|| body.parse::<f64>().ok().filter(|v| v.is_finite()))
}

/// Pad-stack overrides onto `PadAttr.stack`. `signex_bake::pad` rebuilds
/// `footprint.pads` from the sketch on every solve, so a stack field left
/// out of this mirror is reverted by the next sketch edit. Margins follow
/// the same rule as [`mirror_len_expr`]: a margin bound to a named
/// parameter is left alone.
fn mirror_stack(stack: &mut PadStackOverrides, pad: &EditorPad) {
    let ui = &pad.stack;
    mirror_len_expr(&mut stack.paste_top_expr, ui.paste_margin_top);
    mirror_len_expr(&mut stack.paste_bottom_expr, ui.paste_margin_bottom);
    // The `*_pct` overrides are documented as mutually exclusive with the
    // `*_expr` ones; an editor margin that set an expression supersedes them.
    if stack.paste_top_expr.is_some() {
        stack.paste_top_pct = None;
    }
    if stack.paste_bottom_expr.is_some() {
        stack.paste_bottom_pct = None;
    }
    mirror_len_expr(&mut stack.mask_top_expr, ui.mask_margin_top);
    mirror_len_expr(&mut stack.mask_bottom_expr, ui.mask_margin_bottom);
    stack.paste_top_enabled = ui.paste_enabled_top;
    stack.paste_bottom_enabled = ui.paste_enabled_bottom;
    stack.mask_top_tented = ui.mask_tented_top;
    stack.mask_bottom_tented = ui.mask_tented_bottom;
    stack.thermal_relief = ui.thermal_relief;
    stack.corner_radius_pct = ui.corner_radius_pct;
    stack.thermal = ui.thermal;
}

/// `signex_bake::pad` reads `PadAttr::shape`, so the sketch copy of
/// the shape IS what gets baked. Leaving it out of the mirror let a
/// flip swap the editor pad's chamfer corners while the sketch — and
/// therefore the bake — kept the pre-flip ones: two representations,
/// two answers, and the part does not seat.
///
/// A `SketchProfile` custom shape is never overwritten. That variant
/// is not derived from `pad.shape` at all — it names the traced loop
/// that IS the pad's copper, and `map_shape` would replace it with a
/// static point list, silently severing the profile link.
fn mirror_shape(current: &mut SkPadShape, shape: &LibPadShape) {
    if matches!(
        current,
        SkPadShape::Custom(CustomPadShape::SketchProfile { .. })
    ) {
        return;
    }
    *current = map_shape(shape);
}

/// Rotation was the one geometry field the mirror never wrote, so a
/// sketch-baked pad came back at 0° while the literal `Pad` carried
/// the true angle. It is written now, but only over an expression this
/// module could itself have written.
///
/// The discriminator is "is this a bare numeric literal", NOT "does it
/// start with `=`". The `=` prefix is OPTIONAL throughout this
/// codebase — `signex_sketch::solver::residual::resolve_dim` strips it
/// before parsing and `signex_bake::pad::rotation_deg` does the same —
/// so a bare `leg_angle` or `apex_angle * 2` is a fully valid authored
/// parameter binding. Keying on `=` would destroy exactly those, with
/// no warning and no undo entry for the sketch attribute.
pub fn mirror_rotation_expr(current: &mut Option<String>, deg: f64) {
    if current.as_deref().is_none_or(is_numeric_literal) {
        *current = Some(rotation_expr(deg));
    }
}

/// Optional millimetre length (slot length, mask / paste margin) onto
/// its sketch expression. Same rule as rotation: only an absent or
/// bare-literal expression is overwritten, so a margin bound to a named
/// parameter survives the Pads-mode edit.
fn mirror_len_expr(current: &mut Option<String>, mm: Option<f64>) {
    if current.as_deref().is_none_or(is_numeric_literal) {
        *current = mm.map(mm_expr);
    }
}

/// Drill diameter and slot length onto the sketch `DrillSpec`. Without
/// this a Pads-mode drill or slot edit is reverted by the next
/// solve-and-bake, which replaces `footprint.pads` from the sketch. A
/// diameter bound to a parameter is left alone, and so is its drill.
fn mirror_drill(current: &mut Option<DrillSpec>, pad: &EditorPad) {
    let Some(diameter) = pad.drill_diameter_mm else {
        if current
            .as_ref()
            .is_some_and(|d| is_numeric_literal(&d.diameter_expr))
        {
            *current = None;
        }
        return;
    };
    let spec = current.get_or_insert_with(|| DrillSpec {
        diameter_expr: mm_expr(diameter),
        slot_length_expr: None,
        plated: true,
    });
    if is_numeric_literal(&spec.diameter_expr) {
        spec.diameter_expr = mm_expr(diameter);
    }
    spec.plated = !matches!(pad.kind, LibPadKind::NptHole);
    mirror_len_expr(
        &mut spec.slot_length_expr,
        pad.passthrough.drill_slot_length_mm,
    );
}

/// True when `expr` is a plain number with an optional unit suffix
/// (`90`, `-45.5deg`, `1rad`, and the `=`-prefixed forms of each) —
/// i.e. carries no parameter reference or arithmetic, so overwriting
/// it loses nothing the user authored by name.
pub(crate) fn is_numeric_literal(expr: &str) -> bool {
    let body = expr.trim().trim_start_matches('=').trim();
    let number = body
        .trim_end_matches(|c: char| c.is_ascii_alphabetic())
        .trim();
    !number.is_empty() && number.parse::<f64>().is_ok()
}

pub(crate) fn map_shape(s: &LibPadShape) -> SkPadShape {
    match s {
        LibPadShape::Round => SkPadShape::Round,
        LibPadShape::Rect => SkPadShape::Rect,
        LibPadShape::Oval => SkPadShape::Oval,
        LibPadShape::RoundRect { radius_ratio } => SkPadShape::RoundRect {
            radius_ratio_expr: format_f64(*radius_ratio),
        },
        LibPadShape::Chamfered {
            chamfer_ratio,
            corners,
        } => SkPadShape::Chamfered {
            chamfer_ratio_expr: format_f64(*chamfer_ratio),
            corners: SkChamferedCorners {
                top_left: corners.top_left,
                top_right: corners.top_right,
                bottom_left: corners.bottom_left,
                bottom_right: corners.bottom_right,
            },
        },
        LibPadShape::Custom(poly) => {
            // Convert lib's free-form polygon into a sketch
            // CustomPadShape::StaticPoints — sketch-profile bake
            // (closed-loop walker) is not used here since literal
            // pads don't have a sketch profile to walk.
            SkPadShape::Custom(CustomPadShape::StaticPoints {
                points: poly.points.clone(),
            })
        }
        LibPadShape::Trapezoid { delta } => SkPadShape::Trapezoid {
            delta_x_expr: mm_expr(delta[0]),
            delta_y_expr: mm_expr(delta[1]),
        },
    }
}

/// The sketch-side expression for a pad's rotation. Shared by the
/// mint path (`pad_attr_from_editor_pad`) and the Pads→Sketch
/// attribute mirror in `sync_pads_to_primitive`, so both write the
/// identical string and the two persistence paths cannot drift.
/// Emits an explicit `deg` unit; `signex_bake::pad` reads it back
/// through the Angle unit family.
pub fn rotation_expr(deg: f64) -> String {
    format!("{}deg", format_f64(deg))
}

/// A millimetre length as a sketch expression (`"1.8mm"`).
pub(crate) fn mm_expr(v: f64) -> String {
    format!("{}mm", format_f64(v))
}

/// Format a float with up to 4 fractional digits, trimming trailing
/// zeros. Keeps the generated expression strings readable
/// (e.g. `1.5` rather than `1.5000000000000`).
pub(crate) fn format_f64(v: f64) -> String {
    let s = format!("{v:.4}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}
