//! Board sketch mode (#2234): the working copy of one board's sketch while
//! the user edits it. Nothing here touches the board or the disk; Bake
//! bakes the copy and commits it as one board command, Discard changes
//! drops it (#2518). See `docs/PCB_SKETCH.md`, "Sketch mode".

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_bake::BoardBakeError;
use signex_bake::board::BoardPreviewBake;
use signex_i18n::I18n;
use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::{MechanicalLayer, PcbLayer};
use signex_types::pcb_origin::BoardOrigin;
use signex_types::sketch::SketchHost;

use crate::app::FootprintDocument;
use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit_with_warnings;
use crate::library::editor::footprint::sketch_mode::SketchEdit;
use crate::library::editor::footprint::{BoardBackdrop, EditorMode};
use crate::panels::{
    BakedHole, BakedOutline, BoardBakePreview, BoardBakeRefusal, BoardBakeRows, BoardTargetProps,
    ComponentChoice, LayerChoice,
};

/// One board in sketch mode. The sketch is edited by the footprint
/// editor's sketch tool, hosted on a footprint that exists only here: its
/// one footprint holds the working sketch, and its history is the mode's
/// undo. The footprint is never saved or baked.
pub struct BoardSketchSession {
    /// The board being sketched; also the key the editor's messages carry.
    pub board_path: PathBuf,
    /// The sketch editor over the working copy.
    pub editor: Box<FootprintDocument>,
    /// Why the last commit was refused, kept until the next commit for a
    /// held save's notice card; rendered in the language of the moment it
    /// is shown.
    pub refusal: Option<signex_i18n::Translatable>,
    /// The error toast of the last refusal (mockup row 110), until it is
    /// dismissed or the next commit.
    pub toast: Option<BoardSketchRefusalToast>,
    /// What a bake of the copy writes, while the bake preview is open: the
    /// Properties Bake panel shows it (mockup row 179).
    pub preview: Option<BoardBakePreview>,
    /// Why the open preview's bake refuses, with the entity it names: the
    /// Bake panel selects it on a click (mockup row 190).
    pub preview_error: Option<BoardBakeError>,
    /// The open Import DXF dialog (mockup row 179c); the sketch is unchanged
    /// until its Import.
    pub dxf_dialog: Option<Box<super::SketchDxfDialog>>,
    /// The sketch as the board last took it (or had it at entry).
    start: SketchData,
}

impl BoardSketchSession {
    /// Start sketch mode on `board`: a working copy of its sketch (an empty
    /// one when it has none), solved once so the DOF row has a state.
    pub fn open(board_path: &Path, board: &PcbBoard) -> Self {
        let sketch = board
            .sketch
            .as_ref()
            .map(|stored| stored.sketch.clone())
            .unwrap_or_default();
        let name = board_path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut host = Footprint::empty(name);
        host.sketch = Some(sketch);
        let mut editor = FootprintDocument::reloaded(
            board_path.to_path_buf(),
            FootprintFile::from_footprint(host),
        );
        editor.gui.state.mode = EditorMode::Sketch;
        editor.gui.state.board_backdrop = Some(Arc::new(BoardBackdrop::from_board(board)));
        debug_assert_eq!(editor.gui.state.sketch_host(), SketchHost::Board);
        editor.with_parts(|state, primitive| {
            apply_sketch_edit_with_warnings(state, primitive, SketchEdit::ForceRebuild);
        });
        // The first solve is not an edit: the copy starts equal to the board.
        editor.mark_saved();
        let start = editor.primitive().sketch.clone().unwrap_or_default();
        Self {
            board_path: board_path.to_path_buf(),
            editor: Box::new(editor),
            refusal: None,
            toast: None,
            preview: None,
            preview_error: None,
            dxf_dialog: None,
            start,
        }
    }

    /// Follow the board's origin and whether its view hides the marker.
    pub fn follow_board_origin(&mut self, origin: BoardOrigin, hidden: bool) {
        let Some(backdrop) = self.editor.gui.state.board_backdrop.as_mut() else {
            return;
        };
        if backdrop.origin == origin && backdrop.hides_origin_marker == hidden {
            return;
        }
        let backdrop = Arc::make_mut(backdrop);
        backdrop.origin = origin;
        backdrop.hides_origin_marker = hidden;
        self.editor.gui.canvas_cache.clear();
    }

    /// The sketch as the user has it now.
    pub fn working_sketch(&self) -> SketchData {
        self.editor.primitive().sketch.clone().unwrap_or_default()
    }

    /// Whether the copy differs from what the board last took. Compared by
    /// content, so picking a tool or undoing back to the start is no change.
    pub fn has_changes(&self) -> bool {
        self.editor.primitive().sketch.as_ref() != Some(&self.start)
    }

    /// Bake the copy for the preview against `board` (its nets and placed
    /// components), when the preview is open; close it otherwise. Pure: the
    /// board is not touched. It bakes at the editor's current solve and
    /// never solves again; an unsolved sketch does not bake. The bake also
    /// goes to the canvas, which draws it (mockup row 190).
    pub fn refresh_preview(&mut self, board: Option<&PcbBoard>) {
        let open = self.editor.gui.state.sketch_exit.preview;
        let drawn = self.editor.gui.state.sketch_exit.board_result.is_some();
        let editor = &self.editor;
        let sketch = editor.primitive().sketch.as_ref();
        // Outer `None`: closed; inner `None`: open but not solved.
        let bake = open.then(|| {
            let solve = editor.gui.state.last_solve.as_ref()?;
            Some(signex_bake::board::bake_board_preview(
                sketch?, solve, board,
            ))
        });
        self.preview = bake.as_ref().map(|bake| match bake {
            Some(Ok(bake)) => BoardBakePreview::Writes(bake_rows(bake)),
            Some(Err(error)) => BoardBakePreview::Refused(BoardBakeRefusal {
                reason: Some(
                    crate::library::editor::footprint::sketch_warning::board_refusal_text(error),
                ),
                place: error.place(),
                gap: matches!(error, BoardBakeError::OpenProfile { .. })
                    .then(|| editor.gui.state.gap_offer(sketch))
                    .flatten(),
            }),
            None => BoardBakePreview::Refused(BoardBakeRefusal {
                reason: None,
                place: None,
                gap: None,
            }),
        });
        self.preview_error = bake
            .as_ref()
            .and_then(|bake| bake.as_ref()?.as_ref().err().cloned());
        let (baked, items) = match bake.flatten() {
            Some(Ok(bake)) => (Some(Arc::new(bake.baked)), Some(Arc::new(bake.items))),
            _ => (None, None),
        };
        self.editor.gui.state.sketch_exit.board_result = baked;
        self.editor.gui.state.sketch_exit.board_items = items;
        if open || drawn {
            self.editor.gui.canvas_cache.clear();
        }
    }

    /// The board target rows of the selected entity (decision 2), with the
    /// choices `board` offers: its copper and mechanical layers and its
    /// placed components.
    pub fn target_props(&self, board: &PcbBoard, i18n: &I18n) -> BoardTargetProps {
        let editor = &self.editor;
        let sketch = editor.primitive().sketch.as_ref();
        let entity = editor
            .gui
            .state
            .selected_sketch
            .and_then(|id| sketch?.entities.iter().find(|e| e.id == id));
        let (Some(sketch), Some(entity)) = (sketch, entity) else {
            return BoardTargetProps::None;
        };
        if entity.board_slot.is_some() {
            let size = editor.gui.state.last_solve.as_ref().and_then(|solve| {
                signex_bake::board::slot_size(sketch, solve, entity.id)
                    .map(|slot| (slot.length, slot.width))
            });
            return BoardTargetProps::Slot { size };
        }
        if let Some(pour) = entity.pour.as_ref() {
            return BoardTargetProps::Pour {
                layer: pour.layer,
                layers: copper_choices(board, i18n),
            };
        }
        if let Some(drawing) = entity.mechanical {
            return BoardTargetProps::Mechanical {
                layer: drawing.layer,
                layers: mechanical_choices(board),
            };
        }
        if let Some(anchor) = entity.component_anchor {
            let mut components: Vec<ComponentChoice> = board
                .footprints
                .iter()
                .map(|fp| ComponentChoice {
                    footprint: fp.uuid,
                    reference: fp.reference.clone(),
                })
                .collect();
            components.sort_by(|a, b| a.reference.cmp(&b.reference));
            return BoardTargetProps::Anchor {
                picked: anchor.footprint,
                components,
            };
        }
        BoardTargetProps::None
    }

    /// The board took the copy and stored it as `stored`, which also records
    /// what the bake owns (`baked_kinds`): it is the new starting point.
    /// `board` is the board after the commit: the backdrop and the outline
    /// facts in Properties follow its new outline.
    pub fn mark_committed(&mut self, stored: SketchData, board: &PcbBoard) {
        let hidden = self
            .editor
            .gui
            .state
            .board_backdrop
            .as_ref()
            .is_some_and(|backdrop| backdrop.hides_origin_marker);
        self.editor.gui.state.board_backdrop = Some(Arc::new(BoardBackdrop {
            hides_origin_marker: hidden,
            ..BoardBackdrop::from_board(board)
        }));
        self.editor.primitive_mut().sketch = Some(stored.clone());
        self.editor.mark_saved();
        self.editor.gui.canvas_cache.clear();
        self.start = stored;
        self.refusal = None;
        self.set_toast(None);
    }

    /// Show `toast`, or none, and with it the canvas ring on the gap it
    /// places (mockup row 110).
    pub fn set_toast(&mut self, toast: Option<BoardSketchRefusalToast>) {
        let gap = toast.as_ref().and_then(|toast| toast.gap);
        self.editor.gui.state.sketch_overlay.refusal_gap = gap.map(|gap| gap.marker());
        self.editor.gui.canvas_cache.clear();
        self.toast = toast;
    }
}

/// The error toast at the canvas's bottom left after a refused commit
/// (mockup row 110): its sentence and, for a profile that is not closed,
/// the place the link zooms to.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardSketchRefusalToast {
    pub sentence: signex_i18n::Translatable,
    pub gap: Option<RefusedGap>,
}

/// Where a refused profile is open, in sketch mm: the middle of the gap,
/// and its width (`None` for an end nothing pairs).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RefusedGap {
    pub at: Point,
    pub gap_mm: Option<f64>,
}

/// Least half-side of the box the gap link frames, mm.
const GAP_FRAME_MIN_HALF_MM: f64 = 10.0;

impl RefusedGap {
    /// The box the gap link zooms to, `(min_x, min_y, max_x, max_y)` mm:
    /// centred on the gap, wide enough to show both its ends with as much
    /// again around them, and never under 20 mm a side.
    pub fn frame(&self) -> (f64, f64, f64, f64) {
        let half = self.gap_mm.unwrap_or(0.0).max(GAP_FRAME_MIN_HALF_MM);
        let Point { x, y } = self.at;
        (x - half, y - half, x + half, y + half)
    }

    /// The ring the canvas draws on the gap.
    pub fn marker(
        &self,
    ) -> crate::library::editor::footprint::state::sketch_overlay::RefusalGapMarker {
        crate::library::editor::footprint::state::sketch_overlay::RefusalGapMarker {
            at: (self.at.x, self.at.y),
            gap_mm: self.gap_mm,
        }
    }

    /// The toast link's label: a gap between two ends, or one end nothing
    /// pairs, at two decimals as Outline checks gives the place.
    pub fn place_label(&self) -> signex_i18n::Translatable {
        use crate::library::editor::footprint::format_check_mm as mm;
        let id = match self.gap_mm {
            Some(_) => signex_i18n::ids::BOARD_SKETCH_REFUSED_PLACE,
            None => signex_i18n::ids::BOARD_SKETCH_REFUSED_PLACE_END,
        };
        signex_i18n::Translatable::new(id)
            .arg("x", mm(self.at.x, 2))
            .arg("y", mm(self.at.y, 2))
    }
}

/// The values a board bake writes (mockup row 179). A slot is one of the
/// cutouts; it is listed as a slot and not counted as a cutout too.
fn bake_rows(bake: &BoardPreviewBake) -> BoardBakeRows {
    let BoardPreviewBake {
        baked,
        items,
        slots,
    } = bake;
    let is_slot = |uuid| slots.iter().any(|(slot, _)| *slot == uuid);
    BoardBakeRows {
        outline: baked.outline.as_deref().map(outline_extent),
        holes: baked
            .holes
            .iter()
            .map(|hole| BakedHole {
                drill_mm: hole.drill,
                plated: hole.plated,
            })
            .collect(),
        keepouts: baked
            .keepouts
            .iter()
            .map(|k| crate::panels::BakedKeepout {
                layers: k.layers.clone(),
                forbids: k.forbids,
            })
            .collect(),
        cutouts: baked.cutouts.iter().filter(|c| !is_slot(c.uuid)).count(),
        slots: slots
            .iter()
            .map(|(_, slot)| (slot.length, slot.width))
            .collect(),
        v_scores: baked.v_scores.len(),
        pours: items.zones.len(),
        mechanical: items.graphics.len(),
        anchors: items.anchors.iter().map(|a| a.reference.clone()).collect(),
    }
}

/// The extent of a baked outline; an empty one removes the board's.
fn outline_extent(points: &[Point]) -> BakedOutline {
    let Some((first, rest)) = points.split_first() else {
        return BakedOutline::Removed;
    };
    let (lo, hi) = rest
        .iter()
        .fold(((first.x, first.y), (first.x, first.y)), |(lo, hi), p| {
            (
                (lo.0.min(p.x), lo.1.min(p.y)),
                (hi.0.max(p.x), hi.1.max(p.y)),
            )
        });
    BakedOutline::Size(hi.0 - lo.0, hi.1 - lo.1)
}

/// The copper layers a board pour may take, top to bottom: the board's own,
/// or top and bottom for a board without a layer list, each by its stack
/// name (#2569).
fn copper_choices(board: &PcbBoard, i18n: &I18n) -> Vec<LayerChoice> {
    let order = board.copper_order();
    order
        .layers()
        .iter()
        .map(|&copper| LayerChoice {
            layer: PcbLayer::Copper(copper),
            name: crate::pcb_canvas::layer_style::copper_name(i18n, &order, copper).into_string(),
        })
        .collect()
}

/// The mechanical layers a drawing may take: those the board's layer list
/// names, else every one, 1 to [`MechanicalLayer::MAX`].
fn mechanical_choices(board: &PcbBoard) -> Vec<MechanicalLayer> {
    let mut listed: Vec<MechanicalLayer> = board
        .layers
        .iter()
        .filter_map(|def| match def.pcb_layer() {
            Some(PcbLayer::Mechanical(layer)) => Some(layer),
            _ => None,
        })
        .collect();
    if listed.is_empty() {
        listed = (1..=MechanicalLayer::MAX)
            .filter_map(MechanicalLayer::new)
            .collect();
    }
    listed.sort();
    listed.dedup();
    listed
}
