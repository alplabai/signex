//! The footprint editor's operations on the draft's [`FootprintContent`]
//! (#3314): building it from a footprint, the pad edits that touch nothing of
//! the view, the auto-fit courtyard and the write back into the file. They
//! stay beside the editor because they use its sketch mirror and bake.

use signex_library::Footprint;

use super::{COURTYARD_SLACK_MM, CourtyardRect, EditorPad, FootprintContent, pad};

impl FootprintContent {
    /// The pads of `fp`, linked to its sketch, as the editor edits them.
    pub fn pads_of(fp: &Footprint) -> Vec<EditorPad> {
        let mut pads: Vec<EditorPad> = fp.pads.iter().map(EditorPad::from_pad).collect();
        // Rebuild the sketch link from the sketch — `from_pad` cannot,
        // and without it every mirror early-returns after a reopen.
        pad::relink_pads_to_sketch(&mut pads, fp);
        if let Some(sketch) = fp.sketch.as_ref() {
            super::super::pad_to_sketch::seed_pads_from_sketch_attrs(&mut pads, sketch);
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
                clock: super::super::sketch_solve_task::host_clock,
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
    /// they're edited by their own panes.
    pub fn sync_pads_to_primitive(content: &Self, fp: &mut Footprint) {
        fp.pads = content.pads.iter().map(EditorPad::to_pad).collect();
        if let Some(c) = content.courtyard_mm {
            fp.courtyard = signex_library::Polygon::new(vec![
                [c.min_x, c.min_y],
                [c.max_x, c.min_y],
                [c.max_x, c.max_y],
                [c.min_x, c.max_y],
            ]);
        }
        // v0.22 Phase D1 — Pads-mode → Sketch attribute mirror. The
        // mapping itself is `pad_to_sketch` policy and lives there.
        if let Some(sketch) = fp.sketch.as_mut() {
            super::super::pad_to_sketch::mirror_pad_attrs_into_sketch(&content.pads, sketch);
        }
        signex_bake::bake_generated(fp);
    }
}
