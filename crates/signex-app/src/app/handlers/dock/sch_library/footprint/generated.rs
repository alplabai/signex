//! Edits of a footprint's generated features (mockup row 124): each is one
//! undo step that re-bakes the strokes. Text that is refused stays in its
//! field and changes nothing.

use signex_library::primitive::footprint::GeneratedFeatures;

use super::super::*;
use crate::app::FootprintDocument;
use crate::library::editor::footprint::{
    COURTYARD_LINE_WIDTH_BUFFER, PAD_CLEARANCE_BUFFER, SILK_LINE_WIDTH_BUFFER,
};
use crate::panels::FootprintFeatureEdit;

/// The history key of a typed field, as `FootprintDocument::record_edit` takes it.
type FieldKey = (&'static str, u128);

impl Signex {
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_generated_feature(
        &mut self,
        edit: &FootprintFeatureEdit,
    ) -> bool {
        handle_fp_editor_generated_feature(self, edit)
    }
}

fn handle_fp_editor_generated_feature(app: &mut Signex, edit: &FootprintFeatureEdit) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        apply(editor, edit);
    }
    app.refresh_panel_ctx();
    true
}

fn apply(editor: &mut FootprintDocument, edit: &FootprintFeatureEdit) {
    match edit {
        FootprintFeatureEdit::CourtyardLineWidthTyped(text) => {
            let key = ("generated_courtyard_line_width", 0);
            typed(
                editor,
                COURTYARD_LINE_WIDTH_BUFFER,
                key,
                text,
                |v| v > 0.0,
                |g, v| {
                    g.courtyard_line_width_mm = v;
                },
            );
        }
        FootprintFeatureEdit::SilkOutlineToggled => {
            change(editor, None, |g| g.silk_outline = !g.silk_outline);
        }
        FootprintFeatureEdit::PinOneMarkerToggled => {
            change(editor, None, |g| g.pin_one_marker = !g.pin_one_marker);
        }
        FootprintFeatureEdit::PinOnePadPicked(number) => {
            change(editor, None, |g| g.set_pin_one_number(number));
        }
        FootprintFeatureEdit::AssemblyOutlineToggled => {
            change(editor, None, |g| g.assembly_outline = !g.assembly_outline);
        }
        FootprintFeatureEdit::SilkLineWidthTyped(text) => {
            let key = ("generated_silk_line_width", 0);
            typed(
                editor,
                SILK_LINE_WIDTH_BUFFER,
                key,
                text,
                |v| v > 0.0,
                |g, v| {
                    g.silk_line_width_mm = v;
                },
            );
        }
        FootprintFeatureEdit::PadClearanceTyped(text) => {
            let key = ("generated_pad_clearance", 0);
            typed(
                editor,
                PAD_CLEARANCE_BUFFER,
                key,
                text,
                |v| v >= 0.0,
                |g, v| {
                    g.pad_clearance_mm = v;
                },
            );
        }
    }
}

/// Keep `text` in its field, and store its value when `fits` takes it.
fn typed(
    editor: &mut FootprintDocument,
    buffer: &str,
    key: FieldKey,
    text: &str,
    fits: fn(f64) -> bool,
    set: fn(&mut GeneratedFeatures, f64),
) {
    editor
        .gui
        .state
        .numeric_buffers
        .insert(buffer.to_owned(), text.to_owned());
    if let Some(value) = crate::numeric_field::parse_field_f64(text).filter(|v| fits(*v)) {
        change(editor, Some(key), |g| set(g, value));
    }
}

/// One undo step: the new settings and the strokes baked from them. A
/// change that leaves the settings as they were records nothing.
fn change(
    editor: &mut FootprintDocument,
    key: Option<FieldKey>,
    set: impl FnOnce(&mut GeneratedFeatures),
) {
    let mut next = editor.primitive().generated.clone();
    set(&mut next);
    if next == editor.primitive().generated {
        return;
    }
    editor.record_edit(key, |editor| {
        let footprint = editor.primitive_mut();
        footprint.generated = next;
        signex_bake::bake_generated(footprint);
        editor.mark_dirty();
        editor.gui.canvas_cache.clear();
        true
    });
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use signex_library::primitive::footprint::Polygon;
    use signex_library::{Footprint, FootprintFile, Pad};

    use crate::app::{FootprintDocument, Signex, TabInfo, TabKind};
    use crate::library::editor::footprint::SILK_LINE_WIDTH_BUFFER;
    use crate::panels::FootprintFeatureEdit as Edit;

    fn app_on_a_part(path: &Path) -> Signex {
        let mut footprint = Footprint::empty("part");
        footprint.pads = vec![Pad {
            number: "1".into(),
            size: [1.0, 0.6],
            position: [-2.0, 0.0],
            ..Pad::default()
        }];
        footprint.body_3d.outline = Some(Polygon::new(vec![[-2.0, -1.0], [2.0, 1.0]]));
        let file = FootprintFile::from_footprint(footprint);
        let (mut app, _task) = Signex::new();
        app.document_state.footprint_editors.insert(
            path.to_path_buf(),
            FootprintDocument::new(path.to_path_buf(), file),
        );
        app.document_state.tabs.push(TabInfo {
            title: "part".into(),
            path: path.to_path_buf(),
            project_id: None,
            kind: TabKind::FootprintEditor(path.to_path_buf()),
        });
        app.document_state.active_tab = app.document_state.tabs.len() - 1;
        app
    }

    #[test]
    fn a_switch_is_one_undo_step_that_brings_the_strokes_and_takes_them_back() {
        let path = PathBuf::from("generated.snxfpt");
        let mut app = app_on_a_part(&path);
        app.handle_fp_editor_generated_feature(&Edit::AssemblyOutlineToggled);
        let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
        assert_eq!(editor.primitive().generated.assembly.len(), 4);
        assert_eq!(editor.draft.history.undo_len(), 1);
        assert!(editor.undo());
        assert!(editor.primitive().generated.is_default());
        assert!(editor.redo());
        assert_eq!(editor.primitive().generated.assembly.len(), 4);
    }

    #[test]
    fn refused_text_stays_in_the_field_and_records_nothing() {
        let path = PathBuf::from("generated-refused.snxfpt");
        let mut app = app_on_a_part(&path);
        for text in ["abc", "0", "-1"] {
            app.handle_fp_editor_generated_feature(&Edit::SilkLineWidthTyped(text.into()));
            let editor = &app.document_state.footprint_editors[&path];
            assert!(editor.primitive().generated.is_default(), "{text}");
            assert_eq!(editor.draft.history.undo_len(), 0, "{text}");
            assert_eq!(
                editor
                    .gui
                    .state
                    .numeric_buffers
                    .get(SILK_LINE_WIDTH_BUFFER)
                    .map(String::as_str),
                Some(text)
            );
        }
    }

    /// Mockup row 124: a courtyard line width is one undo step on the
    /// footprint; text that is not a positive length stays in the field.
    #[test]
    fn a_courtyard_line_width_is_one_undo_step_and_bad_text_is_refused() {
        use crate::library::editor::footprint::COURTYARD_LINE_WIDTH_BUFFER;
        use signex_library::primitive::footprint::DEFAULT_COURTYARD_LINE_WIDTH_MM;
        let path = PathBuf::from("generated-courtyard.snxfpt");
        let mut app = app_on_a_part(&path);
        for text in ["abc", "0", "-0.1"] {
            app.handle_fp_editor_generated_feature(&Edit::CourtyardLineWidthTyped(text.into()));
            let editor = &app.document_state.footprint_editors[&path];
            assert_eq!(
                editor.primitive().generated.courtyard_line_width_mm,
                DEFAULT_COURTYARD_LINE_WIDTH_MM,
                "{text}"
            );
            assert_eq!(editor.draft.history.undo_len(), 0, "{text}");
            assert_eq!(
                editor
                    .gui
                    .state
                    .numeric_buffers
                    .get(COURTYARD_LINE_WIDTH_BUFFER)
                    .map(String::as_str),
                Some(text)
            );
        }
        app.handle_fp_editor_generated_feature(&Edit::CourtyardLineWidthTyped("0.1524".into()));
        let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
        assert_eq!(editor.primitive().generated.courtyard_line_width_mm, 0.1524);
        assert_eq!(editor.draft.history.undo_len(), 1);
        assert!(editor.undo());
        assert_eq!(
            editor.primitive().generated.courtyard_line_width_mm,
            DEFAULT_COURTYARD_LINE_WIDTH_MM
        );
    }

    #[test]
    fn a_zero_clearance_is_taken_and_a_negative_one_is_not() {
        let path = PathBuf::from("generated-clearance.snxfpt");
        let mut app = app_on_a_part(&path);
        app.handle_fp_editor_generated_feature(&Edit::PadClearanceTyped("0".into()));
        app.handle_fp_editor_generated_feature(&Edit::PadClearanceTyped("-0.1".into()));
        let editor = &app.document_state.footprint_editors[&path];
        assert_eq!(editor.primitive().generated.pad_clearance_mm, 0.0);
    }

    #[test]
    fn a_pad_write_back_rebakes_the_strokes() {
        use crate::app::FootprintContent;
        let path = PathBuf::from("generated-pad.snxfpt");
        let mut app = app_on_a_part(&path);
        app.handle_fp_editor_generated_feature(&Edit::SilkOutlineToggled);
        let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
        let before = editor.primitive().generated.silk.clone();
        editor.draft.content.move_pad(0, 2.0, 0.0);
        let (_, content, footprint) = editor.parts_mut();
        FootprintContent::sync_pads_to_primitive(content, footprint);
        assert_ne!(footprint.generated.silk, before);
    }

    /// A 2 x 2 grid array, `A1`, `A2`, `B1`, `B2`, with the silkscreen
    /// outline on.
    fn app_on_a_grid(path: &Path) -> Signex {
        let square = |number: &str, position| Pad {
            number: number.into(),
            size: [0.6, 0.6],
            position,
            ..Pad::default()
        };
        let mut footprint = Footprint::empty("grid");
        footprint.pads = vec![
            square("A1", [-1.0, -1.0]),
            square("A2", [1.0, -1.0]),
            square("B1", [-1.0, 1.0]),
            square("B2", [1.0, 1.0]),
        ];
        footprint.body_3d.outline = Some(Polygon::new(vec![[-2.0, -2.0], [2.0, 2.0]]));
        footprint.generated.silk_outline = true;
        footprint.generated.silk_line_width_mm = 0.1;
        let mut app = app_on_a_file(path, FootprintFile::from_footprint(footprint));
        app.refresh_panel_ctx();
        app
    }

    fn app_on_a_file(path: &Path, file: FootprintFile) -> Signex {
        let mut app = app_on_a_part(path);
        app.document_state.footprint_editors.insert(
            path.to_path_buf(),
            FootprintDocument::new(path.to_path_buf(), file),
        );
        app
    }

    /// The silkscreen dot's centre and the number of the pad nearest it.
    fn dot_beside(footprint: &Footprint) -> Option<String> {
        use signex_library::primitive::footprint::FpGraphicKind;
        let centre = footprint.generated.silk.iter().find_map(|g| match g.kind {
            FpGraphicKind::Circle { center, .. } => Some(center),
            _ => None,
        })?;
        let distance = |pad: &Pad| (pad.position[0] - centre[0]).hypot(pad.position[1] - centre[1]);
        let nearest = (footprint.pads.iter()).min_by(|a, b| distance(a).total_cmp(&distance(b)));
        nearest.map(|pad| pad.number.clone())
    }

    fn pin_one_pads(app: &Signex) -> Vec<String> {
        let ctx = app.document_view.panel_ctx.footprint_editor.as_deref();
        ctx.expect("the panel context is built")
            .pin_one_pads
            .clone()
    }

    /// #4219: the chooser lists the pads; a pick is one undo step that
    /// moves the dot, and picking pad 1 again stores nothing.
    #[test]
    fn picking_the_pin_one_pad_moves_the_dot_in_one_undo_step() {
        let path = PathBuf::from("generated-pin-one.snxfpt");
        let mut app = app_on_a_grid(&path);
        assert_eq!(pin_one_pads(&app), ["A1", "A2", "B1", "B2"]);
        let editor = &app.document_state.footprint_editors[&path];
        assert_eq!(dot_beside(editor.primitive()), None, "no pad 1");

        app.handle_fp_editor_generated_feature(&Edit::PinOnePadPicked("A1".into()));
        let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
        assert_eq!(
            editor.primitive().generated.pin_one_pad.as_deref(),
            Some("A1")
        );
        assert_eq!(dot_beside(editor.primitive()).as_deref(), Some("A1"));
        assert_eq!(editor.draft.history.undo_len(), 1);
        assert!(editor.undo());
        assert_eq!(editor.primitive().generated.pin_one_pad, None);
        assert!(editor.redo());

        app.handle_fp_editor_generated_feature(&Edit::PinOnePadPicked("1".into()));
        let editor = &app.document_state.footprint_editors[&path];
        assert_eq!(editor.primitive().generated.pin_one_pad, None);
        assert_eq!(editor.draft.history.undo_len(), 2);
    }

    /// #4219: a named pad the footprint does not have stays in the chooser,
    /// so the panel shows which pad the marker is waiting for.
    #[test]
    fn a_missing_named_pad_is_listed_after_the_pads() {
        let path = PathBuf::from("generated-pin-one-missing.snxfpt");
        let mut app = app_on_a_grid(&path);
        app.handle_fp_editor_generated_feature(&Edit::PinOnePadPicked("C9".into()));
        app.refresh_panel_ctx();
        assert_eq!(pin_one_pads(&app), ["A1", "A2", "B1", "B2", "C9"]);
        let ctx = app.document_view.panel_ctx.footprint_editor.as_deref();
        assert!(ctx.unwrap().pin_one_dot_missing, "the note says so");
    }

    /// #4219: renaming the named pad in its Designator field moves the
    /// setting with it; the dot stays beside that pad after a save, a
    /// reopen and a second bake.
    #[test]
    fn renaming_the_named_pad_keeps_the_dot_beside_it() {
        use crate::app::Message;
        use crate::dock::DockMessage;
        use crate::panels::PanelMsg;
        let path = PathBuf::from("generated-pin-one-rename.snxfpt");
        let mut app = app_on_a_grid(&path);
        app.handle_fp_editor_generated_feature(&Edit::PinOnePadPicked("A1".into()));
        let rename = PanelMsg::FpEditorSetSelectedPadDesignator {
            idx: 0,
            value: "P1".into(),
        };
        drop(app.update(Message::Dock(DockMessage::Panel(rename))));
        let editor = &app.document_state.footprint_editors[&path];
        let footprint = editor.primitive();
        assert_eq!(footprint.pads[0].number, "P1");
        assert_eq!(footprint.generated.pin_one_pad.as_deref(), Some("P1"));
        assert_eq!(dot_beside(footprint).as_deref(), Some("P1"));

        let text = FootprintFile::from_footprint(footprint.clone())
            .to_toml_string()
            .expect("save");
        let reopened = FootprintFile::from_toml_str(&text).expect("reopen");
        let mut footprint = reopened.footprints[0].clone();
        assert_eq!(footprint.generated.pin_one_number(), "P1");
        let baked = footprint.generated.silk.clone();
        signex_bake::bake_generated(&mut footprint);
        assert_eq!(footprint.generated.silk, baked, "a second bake");
        assert_eq!(dot_beside(&footprint).as_deref(), Some("P1"));
    }

    /// #4536 review point 6: with pads `P1` and `S1` and the marker on
    /// `S1`, typing `P10` over `S1` sends `P`, `P1` and `P10`; the marker
    /// follows the pad typed in, not the number `P1` it passes through, and
    /// the run is one undo step that puts it back on `S1`.
    #[test]
    fn typing_over_the_named_pad_keeps_the_marker_on_that_pad() {
        use crate::app::Message;
        use crate::dock::DockMessage;
        use crate::panels::PanelMsg;
        let square = |number: &str, position| Pad {
            number: number.into(),
            size: [0.6, 0.6],
            position,
            ..Pad::default()
        };
        let mut footprint = Footprint::empty("two");
        footprint.pads = vec![square("P1", [-2.0, 0.0]), square("S1", [2.0, 0.0])];
        footprint.body_3d.outline = Some(Polygon::new(vec![[-3.0, -1.0], [3.0, 1.0]]));
        footprint.generated.silk_outline = true;
        footprint.generated.silk_line_width_mm = 0.1;
        let path = PathBuf::from("generated-pin-one-typed.snxfpt");
        let mut app = app_on_a_file(&path, FootprintFile::from_footprint(footprint));
        app.refresh_panel_ctx();
        app.handle_fp_editor_generated_feature(&Edit::PinOnePadPicked("S1".into()));
        let editor = &app.document_state.footprint_editors[&path];
        assert_eq!(dot_beside(editor.primitive()).as_deref(), Some("S1"));

        for typed in ["P", "P1", "P10"] {
            let rename = PanelMsg::FpEditorSetSelectedPadDesignator {
                idx: 1,
                value: typed.into(),
            };
            drop(app.update(Message::Dock(DockMessage::Panel(rename))));
            let editor = &app.document_state.footprint_editors[&path];
            let footprint = editor.primitive();
            assert_eq!(footprint.pads[1].number, typed);
            assert_eq!(
                footprint.generated.pin_one_pad.as_deref(),
                Some(typed),
                "the setting names the pad typed in"
            );
        }
        let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
        let footprint = editor.primitive();
        assert_eq!(footprint.pads[0].number, "P1", "the other pad is as it was");
        assert_eq!(dot_beside(footprint).as_deref(), Some("P10"));
        assert_eq!(editor.draft.history.undo_len(), 2, "the pick and the run");
        assert!(editor.undo());
        let footprint = editor.primitive();
        assert_eq!(footprint.pads[1].number, "S1");
        assert_eq!(footprint.generated.pin_one_pad.as_deref(), Some("S1"));
        assert_eq!(dot_beside(footprint).as_deref(), Some("S1"));
    }
}
