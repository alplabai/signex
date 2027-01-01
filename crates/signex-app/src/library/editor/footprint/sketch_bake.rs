//! Baking a solved sketch into the footprint.
//!
//! The half of the solve-on-edit pipeline that follows the solver: it
//! turns a [`FullSolveOutput`] into `Footprint::pads` and the other baked
//! fields, and refreshes the editor-side mirrors. Both the synchronous
//! dispatcher ([`super::sketch_dispatch::solve_and_bake`]) and the
//! off-thread drag solve ([`super::updates`]'s `SketchSolved` handler) call
//! it, so a solve applied late bakes exactly what one applied inline does.

use std::collections::HashMap;

use signex_library::primitive::footprint::Footprint;
use signex_sketch::solver::FullSolveOutput;
use signex_sketch::{SketchError, SolveError};

use signex_sketch::baked_kinds::BakedKind;

use super::sketch_bake_fields::BakedFields;
use super::sketch_dispatch::take_unlogged_bake_warnings;
use super::sketch_warning::{BakeWarning, SketchWarning};
use super::state::{FootprintContent, FootprintEditorState};

/// Bake a successful solve into `footprint` and record it as the editor's
/// last solve. Clears the conflict highlight: a sketch that solves has no
/// conflict to show.
pub(super) fn bake_solution(
    state: &mut FootprintEditorState,
    content: &mut FootprintContent,
    footprint: &mut Footprint,
    resolved: &HashMap<String, f64>,
    out: FullSolveOutput,
) -> Result<(), SketchError> {
    bake_solution_with(state, content, footprint, resolved, out, BakedFields::bake)
}

/// [`bake_solution`] with the field bake passed in, so a test can make it
/// fail.
pub(super) fn bake_solution_with(
    state: &mut FootprintEditorState,
    content: &mut FootprintContent,
    footprint: &mut Footprint,
    resolved: &HashMap<String, f64>,
    out: FullSolveOutput,
    bake_fields: impl FnOnce(
        &signex_sketch::SketchData,
        &FullSolveOutput,
        &HashMap<String, f64>,
        &mut Vec<BakeWarning>,
    ) -> Result<BakedFields, SketchError>,
) -> Result<(), SketchError> {
    let Some(sketch) = footprint.sketch.as_ref() else {
        return Ok(());
    };
    state.conflict.clear();
    for warning in &out.warnings {
        let warning = SketchWarning::Solve(*warning);
        if !state.solve_warnings.contains(&warning) {
            state.solve_warnings.push(warning);
        }
    }
    // Phase 7.3 — bake pads + arrays into the footprint, but
    // skip the overwrite on an empty sketch: a fresh
    // SetMode(Sketch) toggle on a footprint with literal pads
    // would otherwise produce an empty Vec and clobber the
    // user's existing pad authoring on first entry. Once the
    // user adds sketch entities, the sketch becomes the
    // source of truth and a (possibly empty) bake result is
    // intentional.
    // A board sketch bakes to the board with `bake_board` on commit, never
    // into the editor's working footprint (#2234).
    let footprint_bake = state.sketch_host() == signex_types::sketch::SketchHost::Footprint;
    if footprint_bake && !sketch.entities.is_empty() {
        // Pads + array expansions, each array baked once.
        let mut baked: Vec<signex_library::primitive::footprint::Pad> = Vec::new();
        let mut warnings = BakeWarnings::new(&mut state.solve_warnings);
        let pads =
            signex_bake::bake_pads_and_arrays(sketch, &out, resolved, &mut baked, warnings.bake());
        warnings.settle();
        pads?;
        let pads_baked = !baked.is_empty();
        // A rename of the pad the Pin 1 marker names moves it (#4219).
        footprint
            .generated
            .follow_renamed_pad(&footprint.pads, &baked);
        footprint.pads = baked;
        // Recorded before the fallible field bake: the pads above are the
        // sketch's from here on, and a failed bake must not leave them
        // unowned (a later delete-all would keep them).
        let Some(sketch) = footprint.sketch.as_mut() else {
            return Ok(());
        };
        sketch.record_baked(BakedKind::Pads, pads_baked);
        let sketch = &*sketch;

        // Every other baked field: see `sketch_bake_fields`.
        let mut warnings = BakeWarnings::new(&mut state.solve_warnings);
        let fields = bake_fields(sketch, &out, resolved, warnings.bake());
        warnings.settle();
        let remaps = fields?.apply(footprint, &mut state.solve_warnings);
        state.remap_silk_selection(&remaps);
        let Some(sketch) = footprint.sketch.as_ref() else {
            return Ok(());
        };

        // v0.14.1 — 3D extrude profile from a BodyTop plane
        // enriches the existing body_3d.outline + offset_z_mm.
        let mut warnings = BakeWarnings::new(&mut state.solve_warnings);
        let body = signex_bake::bake_body3d(
            sketch,
            &out,
            resolved,
            &mut footprint.body_3d,
            warnings.bake(),
        );
        warnings.settle();
        BakedFields::settle_body_outline(footprint, body?, &mut state.solve_warnings);
        signex_bake::bake_generated(footprint);

        // Bake warnings (a skipped over-cap array, a dropped
        // feature) are failures the user must be able to see:
        // the inspector strip is not the Messages panel.
        for warning in
            take_unlogged_bake_warnings(&state.solve_warnings, &mut state.logged_solve_warnings)
        {
            crate::diagnostics::log_warning(warning.log_line());
        }

        // v0.22 Phase D2 — refresh editor-side pads cache so
        // the canvas + Pads-mode Properties panel see what
        // the bake just produced. Preserves sketch_entity_id
        // / corner_entity_ids by matching pad.number across
        // the old + new lists.
        state.refresh_pads_from_primitive(content, footprint);

        // v0.24 Phase 3 (Track A4) — reverse mirror. Walk
        // each pad's shape_params (preserved across the
        // refresh above) and re-derive
        // EditorPad.stack.corner_radius_pct from the live
        // resolved corner_r value. Keeps the Pads-mode
        // "Corner radius %" input in sync when the sketch
        // parameter is edited from elsewhere (Properties row,
        // parameter table, drag handle).
        super::pad_to_sketch::mirror_solve_to_pad_stack(content, resolved);

        // v0.25 polish — Oval pads: width/height parameter
        // edits propagate back to `pad.size_mm` so the bbox
        // tracks the resolved values. Without this, the
        // subsequent mirror_solve_to_oval_geometry call would
        // reposition anchors against a stale bbox.
        super::pad_to_sketch::mirror_solve_to_oval_size(content, resolved);

        // v0.24 Track A6 — chamfer anchor reposition. The
        // shared `chamfer_len_<slug>` parameter doesn't drive
        // the anchor Points via solver constraints (literal
        // mint), so this post-solve pass rewrites the
        // anchor coords from the resolved chamfer_len value.
        // Only fires for pads with a `chamfer_len` binding;
        // other pads get an early return inside the helper.
        //
        // v0.24 Phase 6 — same pattern for RoundRect arcs and
        // Oval anchors / centres. Each helper bails early on
        // pads whose `shape_params` don't carry the matching
        // canonical key, so all three run unconditionally
        // without per-shape branching here.
        if let Some(sketch) = footprint.sketch.as_mut() {
            super::pad_to_sketch::mirror_solve_to_chamfer_anchors(content, sketch, resolved);
            super::pad_to_sketch::mirror_solve_to_round_rect_geometry(content, sketch, resolved);
            super::pad_to_sketch::mirror_solve_to_oval_geometry(content, sketch, resolved);
        }
    } else if footprint_bake
        && (!sketch.baked_kinds.is_empty() || signex_bake::has_baked_silk(footprint))
    {
        // Every entity was deleted after the sketch baked: what it owned
        // goes with them. (A sketch that never baked owns nothing.)
        let remaps = BakedFields::clear_owned(footprint, &mut state.solve_warnings);
        state.remap_silk_selection(&remaps);
        signex_bake::bake_generated(footprint);
        for warning in
            take_unlogged_bake_warnings(&state.solve_warnings, &mut state.logged_solve_warnings)
        {
            crate::diagnostics::log_warning(warning.log_line());
        }
        state.refresh_pads_from_primitive(content, footprint);
    }

    content
        .sketch_solve
        .set_redundancy_owed(out.redundancy_pending);
    content.last_solve = Some(out);
    state.last_good_solve = None;
    Ok(())
}

/// Drop the previous solve after a failed one, and hand back the error in
/// the shape the dispatcher reports.
pub(super) fn discard_failed_solve(
    state: &mut FootprintEditorState,
    content: &mut FootprintContent,
    error: SolveError,
) -> SketchError {
    // #613 — drop the previous solve rather than leaving it to
    // be painted. Everything downstream reads `last_solve`
    // through `as_ref()` / `is_none()` and already has an
    // unsolved rendering (`updates/sketch/pad_bridge.rs`
    // documents `None` as "no solve has run yet"), so clearing
    // shows the sketch as unsolved instead of showing the last
    // good answer as though it were current.
    //
    // A conflict makes the solver return `OverConstrained`
    // (no output), so `entity_colours` never runs; without
    // this the stale DoF colours stayed on screen.
    // The parameters preview still draws it, dimmed, as the last good
    // bake (#2856); a run of failures keeps the first one's predecessor.
    if let Some(previous) = content.last_solve.take() {
        state.last_good_solve = Some(previous);
    }
    content.sketch_solve.clear_redundancy_owed();
    // `debug!`, not `warn!`: a drag fails on every pointer tick and a
    // warning here would flush the 200-entry Messages ring. The user hears
    // the failure once, from `report_solve_failure`.
    tracing::debug!(
        target: "signex::sketch",
        error = %error,
        "the sketch solve failed; the previous solve's constraint colours and \
         dimensions were cleared rather than left on screen"
    );
    SketchError::SolveFailed(error)
}

/// The bake's warnings on their way into the sketch's list. Each bake step
/// fills [`Self::bake`]; [`Self::settle`] appends what it said, in order,
/// before the step's error is returned, so a failed step's warnings are
/// kept as when the bake wrote into the list itself.
struct BakeWarnings<'a> {
    list: &'a mut Vec<SketchWarning>,
    fresh: Vec<BakeWarning>,
}

impl<'a> BakeWarnings<'a> {
    fn new(list: &'a mut Vec<SketchWarning>) -> Self {
        Self {
            list,
            fresh: Vec::new(),
        }
    }

    /// Where the next bake step writes.
    fn bake(&mut self) -> &mut Vec<BakeWarning> {
        &mut self.fresh
    }

    /// Move the step's warnings into the list. An open profile the list
    /// already names is said once.
    fn settle(&mut self) {
        for warning in self.fresh.drain(..).map(SketchWarning::Bake) {
            let open = matches!(
                warning,
                SketchWarning::Bake(BakeWarning::ProfileOpen { .. })
            );
            if !(open && self.list.contains(&warning)) {
                self.list.push(warning);
            }
        }
    }
}
