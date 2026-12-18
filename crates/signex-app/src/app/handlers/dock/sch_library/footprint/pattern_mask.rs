//! The pattern Numbering Mask (mockup row 126): the pads a pattern skips, by
//! drawn number or, for a pad Close up leaves without one, by place (`c8`,
//! `r2c3`; #3280). The listed pads become the pattern's suppressed
//! instances in one undo step; text naming a pad the pattern does not have
//! stays in the field and changes nothing.

use signex_bake::array::{
    ArrayPreview, MaskPlaces, NumberMask, NumberMaskRefusal, drawn_suppressed_pads,
    is_pattern_of_pattern, preview_array,
};
use signex_sketch::array::{Array, ArrayId, ArrayKind, GridSweep, NumberingScheme};
use signex_sketch::entity::EntityKind;
use signex_sketch::sketch::SketchData;

use super::super::*;
use super::shape::rebuild_sketch;
use crate::panels::{PATTERN_PREVIEW_MAX_INSTANCES, number_mask_buffer_key};

/// The instances of `array` with their numbers, as the pattern form shows
/// them.
fn pattern_preview(sketch: &SketchData, array: &Array) -> ArrayPreview {
    let point = |id| {
        sketch
            .entities
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| match e.kind {
                EntityKind::Point { x, y } => Some([x, y]),
                _ => None,
            })
    };
    let center = match &array.kind {
        ArrayKind::Polar { center, .. } => point(*center),
        _ => None,
    };
    preview_array(
        array,
        sketch,
        point(array.kind.source()),
        center,
        PATTERN_PREVIEW_MAX_INSTANCES,
    )
}

/// The instances the Numbering Mask text `mask` suppresses, read as the
/// pattern form reads it (#3280): a bare number is the drawn number, a place
/// (`c8`, `r2c3`) names its instance.
fn masked_instances(
    sketch: &SketchData,
    array: &Array,
    mask: &str,
) -> Result<Vec<(u32, u32)>, NumberMaskRefusal> {
    let preview = pattern_preview(sketch, array);
    let suppressed = array
        .kind
        .depopulation()
        .map(|d| d.suppressed_instances.clone())
        .unwrap_or_default();
    let sweep = match &array.numbering {
        NumberingScheme::LinearIncrement { sweep, .. } => *sweep,
        _ => GridSweep::default(),
    };
    // The numbering the canvas draws: a pattern of a pattern keeps the gaps
    // whatever it stores.
    NumberMask {
        preview: &preview,
        suppressed: &suppressed,
        mode: drawn_suppressed_pads(sketch, array),
        sweep,
        places: MaskPlaces::of(
            matches!(array.kind, ArrayKind::Grid { .. }),
            is_pattern_of_pattern(sketch, array.id),
        ),
    }
    .instances(mask)
}

impl Signex {
    pub(crate) fn fp_editor_set_array_number_mask(
        &mut self,
        array_id: ArrayId,
        value: String,
    ) -> bool {
        fp_editor_set_array_number_mask(self, array_id, value)
    }
}

fn fp_editor_set_array_number_mask(app: &mut Signex, array_id: ArrayId, value: String) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor
            .gui
            .state
            .numeric_buffers
            .insert(number_mask_buffer_key(array_id), value.clone());
        let cells = editor.primitive().sketch.as_ref().and_then(|sketch| {
            let array = sketch.arrays.iter().find(|a| a.id == array_id)?;
            masked_instances(sketch, array, &value).ok()
        });
        if let Some(cells) = cells {
            // Keyed, so typing a mask out is one undo step.
            let key = Some(("array_number_mask", array_id.0.as_u128()));
            editor.record_edit(key, |editor| {
                let Some(array) = super::shape::sketch_array_mut(editor, array_id) else {
                    return false;
                };
                if !array.kind.set_suppressed_instances(cells) {
                    return false;
                }
                rebuild_sketch(editor);
                true
            });
        }
    }
    app.refresh_panel_ctx();
    true
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use signex_library::{Footprint, FootprintFile};
    use signex_sketch::array::{
        Array, ArrayId, ArrayKind, GridDepopulation, NumberingScheme, SuppressedPads,
    };
    use signex_sketch::attr::PadAttr;
    use signex_sketch::entity::{Entity, EntityKind};
    use signex_sketch::id::SketchEntityId;
    use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
    use signex_sketch::sketch::SketchData;

    use crate::app::{FootprintDocument, Signex, TabInfo, TabKind};
    use crate::panels::number_mask_buffer_key;

    /// An app on a footprint whose sketch has a 2 × 4 grid of pad 1,
    /// numbered 1…8 row by row.
    fn app_on_a_grid(path: &Path) -> (Signex, ArrayId) {
        app_on(path, grid_of, SuppressedPads::Skip)
    }

    fn grid_of(source: SketchEntityId) -> ArrayKind {
        ArrayKind::Grid {
            source,
            nx_expr: "2".into(),
            ny_expr: "4".into(),
            dx_expr: "1mm".into(),
            dy_expr: "1mm".into(),
            depopulation: None,
        }
    }

    /// A line of 12 pads numbered 1…12 whose 6th and 7th instances are
    /// suppressed (#3280).
    fn line_of(source: SketchEntityId) -> ArrayKind {
        ArrayKind::Linear {
            source,
            count_expr: "12".into(),
            dx_expr: "1mm".into(),
            dy_expr: "0mm".into(),
            depopulation: Some(GridDepopulation {
                mask_expr: String::new(),
                suppressed_instances: vec![(5, 0), (6, 0)],
            }),
        }
    }

    /// An app on a footprint whose sketch has one pattern of pad 1, of the
    /// kind `kind` makes from the source, under `mode`.
    fn app_on(
        path: &Path,
        kind: impl FnOnce(SketchEntityId) -> ArrayKind,
        mode: SuppressedPads,
    ) -> (Signex, ArrayId) {
        let path = path.to_path_buf();
        let plane = PlaneId::new();
        let mut sketch = SketchData {
            planes: vec![Plane {
                id: plane,
                kind: PlaneKind::BoardTop,
            }],
            ..SketchData::default()
        };
        let source = SketchEntityId::new();
        let mut point = Entity::new(source, plane, EntityKind::Point { x: 0.0, y: 0.0 });
        point.pad = Some(PadAttr {
            number: "1".into(),
            size_x_expr: "0.5mm".into(),
            size_y_expr: "0.5mm".into(),
            ..PadAttr::default()
        });
        sketch.entities.push(point);
        let array = Array {
            id: ArrayId::new(),
            kind: kind(source),
            numbering: NumberingScheme::default(),
            suppressed_pads: mode,
        };
        let array_id = array.id;
        sketch.arrays.push(array);
        let mut footprint = Footprint::empty("grid");
        footprint.sketch = Some(sketch);
        let file = FootprintFile::from_footprint(footprint);
        let (mut app, _task) = Signex::new();
        app.document_state
            .footprint_editors
            .insert(path.clone(), FootprintDocument::new(path.clone(), file));
        app.document_state.tabs.push(TabInfo {
            title: "grid".into(),
            path: path.clone(),
            project_id: None,
            kind: TabKind::FootprintEditor(path),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        (app, array_id)
    }

    fn suppressed(app: &Signex, path: &Path, array_id: ArrayId) -> Vec<(u32, u32)> {
        let editor = &app.document_state.footprint_editors[path];
        let sketch = editor.primitive().sketch.as_ref().expect("a sketch");
        let array = sketch.arrays.iter().find(|a| a.id == array_id).unwrap();
        array
            .kind
            .depopulation()
            .map(|d| d.suppressed_instances.clone())
            .unwrap_or_default()
    }

    /// Mockup row 126: "4,5" skips pads 4 and 5 (row by row on a 2-wide grid:
    /// cells (1, 1) and (0, 2)) in one undo step.
    #[test]
    fn a_number_mask_skips_the_listed_pads_in_one_undo_step() {
        let path = PathBuf::from("number-mask.snxfpt");
        let (mut app, array_id) = app_on_a_grid(&path);
        app.fp_editor_set_array_number_mask(array_id, "4,5".into());
        assert_eq!(suppressed(&app, &path, array_id), vec![(1, 1), (0, 2)]);
        let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
        assert_eq!(editor.draft.history.undo_len(), 1);
        assert!(editor.undo());
        assert!(suppressed(&app, &path, array_id).is_empty());
    }

    #[test]
    fn a_number_the_pattern_lacks_stays_in_the_field_and_changes_nothing() {
        let path = PathBuf::from("number-mask-refused.snxfpt");
        let (mut app, array_id) = app_on_a_grid(&path);
        app.fp_editor_set_array_number_mask(array_id, "4,B4".into());
        assert!(suppressed(&app, &path, array_id).is_empty());
        let editor = &app.document_state.footprint_editors[&path];
        assert_eq!(editor.draft.history.undo_len(), 0);
        assert_eq!(
            editor
                .gui
                .state
                .numeric_buffers
                .get(&number_mask_buffer_key(array_id))
                .map(String::as_str),
            Some("4,B4")
        );
    }

    /// The source pad's number ("1") is refused: slot (0, 0) is never
    /// written, so the source pad stays baked and drawn.
    #[test]
    fn the_source_pads_number_changes_nothing() {
        let path = PathBuf::from("number-mask-source.snxfpt");
        let (mut app, array_id) = app_on_a_grid(&path);
        app.fp_editor_set_array_number_mask(array_id, "1".into());
        assert!(suppressed(&app, &path, array_id).is_empty());
        app.fp_editor_set_array_number_mask(array_id, "4,1".into());
        assert!(suppressed(&app, &path, array_id).is_empty());
        let editor = &app.document_state.footprint_editors[&path];
        assert_eq!(editor.draft.history.undo_len(), 0);
    }

    /// The field's hint never suggests a number the field refuses: not "1",
    /// a linear pattern's source pad, nor "A1", a BGA's.
    #[test]
    fn the_hint_never_names_a_source_pad() {
        let (app, _) = app_on_a_grid(Path::new("number-mask-hint.snxfpt"));
        let hint = signex_i18n::t!(
            app.ui_state.i18n,
            signex_i18n::ids::EDITORS_ROLE_PATTERN_NUMBER_MASK_HINT
        )
        .into_string();
        let examples = hint.split_once("e.g.").map_or(hint.as_str(), |(_, e)| e);
        let numbers: Vec<&str> = examples
            .split([',', ' '])
            .map(str::trim)
            .filter(|n| !n.is_empty() && *n != "or")
            .collect();
        assert!(!numbers.is_empty(), "{hint}");
        for source in ["1", "A1"] {
            assert!(!numbers.contains(&source), "{source} in {hint}");
        }
    }

    #[test]
    fn clearing_the_mask_brings_the_pads_back() {
        let path = PathBuf::from("number-mask-clear.snxfpt");
        let (mut app, array_id) = app_on_a_grid(&path);
        app.fp_editor_set_array_number_mask(array_id, "8".into());
        assert_eq!(suppressed(&app, &path, array_id), vec![(1, 3)]);
        app.fp_editor_set_array_number_mask(array_id, String::new());
        assert!(suppressed(&app, &path, array_id).is_empty());
    }

    /// Mockup row 221: a suppressed-instance chip restores its instance, as
    /// one undo step.
    #[test]
    fn a_suppressed_chip_restores_its_instance() {
        use crate::panels::PanelMsg;
        let path = PathBuf::from("suppressed-chip.snxfpt");
        let (mut app, array_id) = app_on_a_grid(&path);
        app.fp_editor_set_array_number_mask(array_id, "4,5".into());
        assert_eq!(suppressed(&app, &path, array_id), vec![(1, 1), (0, 2)]);
        let undo_before = app.document_state.footprint_editors[&path]
            .draft
            .history
            .undo_len();
        let chip = PanelMsg::FpEditorToggleArrayInstance {
            array_id,
            i: 1,
            j: 1,
            value: true,
        };
        assert!(app.handle_dock_sch_library_message(&chip).is_some());
        assert_eq!(suppressed(&app, &path, array_id), vec![(0, 2)]);
        let editor = &app.document_state.footprint_editors[&path];
        assert_eq!(editor.draft.history.undo_len(), undo_before + 1);
    }

    /// Mockup row 221: Close up renumbers the kept pads one after another,
    /// Skip leaves the gap, each choice one undo step.
    #[test]
    fn the_suppressed_pads_choice_numbers_the_kept_pads() {
        use crate::panels::PanelMsg;
        use signex_sketch::array::SuppressedPads;
        let path = PathBuf::from("suppressed-pads-choice.snxfpt");
        let (mut app, array_id) = app_on_a_grid(&path);
        app.fp_editor_set_array_number_mask(array_id, "4,5".into());
        let numbers = |app: &Signex| -> Vec<String> {
            let editor = &app.document_state.footprint_editors[&path];
            let mut numbers: Vec<String> = editor
                .primitive()
                .pads
                .iter()
                .map(|p| p.number.clone())
                .collect();
            numbers.sort_by_key(|n| n.parse::<u32>().unwrap_or(u32::MAX));
            numbers
        };
        assert_eq!(numbers(&app), ["1", "2", "3", "6", "7", "8"], "the gap");
        let pick = |mode| PanelMsg::FpEditorSetArraySuppressedPads { array_id, mode };
        assert!(
            app.handle_dock_sch_library_message(&pick(SuppressedPads::CloseUp))
                .is_some()
        );
        assert_eq!(numbers(&app), ["1", "2", "3", "4", "5", "6"], "closed up");
        let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
        assert!(editor.undo(), "one undo step");
        assert_eq!(numbers(&app), ["1", "2", "3", "6", "7", "8"]);
    }

    /// #3280: under Skip a number is the slot number, as before.
    #[test]
    fn under_skip_a_number_suppresses_its_slot() {
        let path = PathBuf::from("number-mask-skip-line.snxfpt");
        let (mut app, array_id) = app_on(&path, line_of, SuppressedPads::Skip);
        app.fp_editor_set_array_number_mask(array_id, "6, 7, 8".into());
        assert_eq!(
            suppressed(&app, &path, array_id),
            vec![(5, 0), (6, 0), (7, 0)]
        );
    }

    /// #3280, the issue's case: with the 6th and 7th instances suppressed and
    /// closed up, "8" suppresses the pad drawn as 8 (the 10th instance), and
    /// the suppressed pads typed back by place change nothing.
    #[test]
    fn under_close_up_a_number_suppresses_the_pad_drawn_with_it() {
        let path = PathBuf::from("number-mask-close-up-line.snxfpt");
        let (mut app, array_id) = app_on(&path, line_of, SuppressedPads::CloseUp);
        app.fp_editor_set_array_number_mask(array_id, "c6, c7, 8".into());
        let after = vec![(5, 0), (6, 0), (9, 0)];
        assert_eq!(suppressed(&app, &path, array_id), after);
        app.fp_editor_set_array_number_mask(array_id, "C6 c7 c10".into());
        assert_eq!(suppressed(&app, &path, array_id), after);
    }

    /// #3280: a place outside the line, the source's place and a number no
    /// pad is drawn with change nothing.
    #[test]
    fn under_close_up_a_refused_entry_changes_nothing() {
        let path = PathBuf::from("number-mask-close-up-refused.snxfpt");
        let (mut app, array_id) = app_on(&path, line_of, SuppressedPads::CloseUp);
        for refused in ["c6, c7, c13", "c6, c7, c1", "c6, c7, 11", "r2c3"] {
            app.fp_editor_set_array_number_mask(array_id, refused.into());
            assert_eq!(
                suppressed(&app, &path, array_id),
                vec![(5, 0), (6, 0)],
                "{refused}"
            );
        }
        let editor = &app.document_state.footprint_editors[&path];
        assert_eq!(editor.draft.history.undo_len(), 0);
    }

    /// Review of #3316: the bake numbers a pattern of a pattern with the
    /// gaps whatever it stores, so the mask reads its numbers as slot
    /// numbers even with Close up stored: "8" is the eighth outer slot, not
    /// the tenth.
    #[test]
    fn a_pattern_of_a_pattern_reads_slot_numbers_under_a_stored_close_up() {
        let path = PathBuf::from("number-mask-pattern-of-pattern.snxfpt");
        let (mut app, array_id) = app_on(&path, line_of, SuppressedPads::CloseUp);
        {
            let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
            let sketch = editor.primitive_mut().sketch.as_mut().expect("a sketch");
            let source = sketch.arrays[0].kind.source();
            let inner = Array {
                id: ArrayId::new(),
                kind: ArrayKind::Linear {
                    source,
                    count_expr: "2".into(),
                    dx_expr: "0mm".into(),
                    dy_expr: "1mm".into(),
                    depopulation: None,
                },
                numbering: NumberingScheme::default(),
                suppressed_pads: SuppressedPads::Skip,
            };
            let inner_id = inner.id;
            sketch.arrays.push(inner);
            sketch
                .set_pattern_source(array_id, inner_id)
                .expect("no loop");
        }
        app.fp_editor_set_array_number_mask(array_id, "6, 7, 8".into());
        assert_eq!(
            suppressed(&app, &path, array_id),
            vec![(5, 0), (6, 0), (7, 0)]
        );
    }

    /// Review of #3316: a bare number is always the drawn number. Instance
    /// 4 overridden to 20 is drawn as 20, so "20" suppresses it and "4"
    /// names no pad.
    #[test]
    fn a_number_override_is_the_number_the_mask_reads() {
        use signex_sketch::sketch::PadAttrOverride;
        let path = PathBuf::from("number-mask-override.snxfpt");
        let (mut app, array_id) = app_on(&path, line_of, SuppressedPads::Skip);
        {
            let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
            let sketch = editor.primitive_mut().sketch.as_mut().expect("a sketch");
            let twenty = PadAttrOverride {
                number: Some("20".into()),
                ..PadAttrOverride::default()
            };
            sketch.set_override(array_id, 3, 0, twenty);
        }
        app.fp_editor_set_array_number_mask(array_id, "4".into());
        assert_eq!(
            suppressed(&app, &path, array_id),
            vec![(5, 0), (6, 0)],
            "no pad is drawn as 4"
        );
        app.fp_editor_set_array_number_mask(array_id, "6, 7, 20".into());
        assert_eq!(
            suppressed(&app, &path, array_id),
            vec![(5, 0), (6, 0), (3, 0)]
        );
    }

    /// #3280: a grid writes a place as row and column; under Close up a
    /// number is read in the numbering the text's places leave.
    #[test]
    fn under_close_up_a_grid_reads_rows_and_columns() {
        let path = PathBuf::from("number-mask-close-up-grid.snxfpt");
        let (mut app, array_id) = app_on(&path, grid_of, SuppressedPads::CloseUp);
        // With r2c2 out the grid draws 1 2 / 3 / 4 5 / 6 7: 5 is (1, 2).
        app.fp_editor_set_array_number_mask(array_id, "r2c2, 5".into());
        assert_eq!(suppressed(&app, &path, array_id), vec![(1, 1), (1, 2)]);
        app.fp_editor_set_array_number_mask(array_id, "c3".into());
        assert_eq!(
            suppressed(&app, &path, array_id),
            vec![(1, 1), (1, 2)],
            "a grid's place names its row"
        );
    }
}
