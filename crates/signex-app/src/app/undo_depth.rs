//! Applying the `undo_depth` setting to every undo history of the app.

use super::Signex;

impl Signex {
    /// Set how many undo steps every history keeps. `false`, and nothing
    /// changed, when `depth` is outside `1..=MAX_UNDO_DEPTH`. Lowering it
    /// drops the oldest steps at once; a save point that falls off the bottom
    /// leaves that document dirty until its next save.
    // A runtime change must not trim a footprint editor while a drag solve is
    // pending: `UnsolvedEdits.history_len_before` / `evictions` (footprint
    // `updates/sketch/solved.rs`) would go stale. Matters for a future Preferences row.
    pub fn set_undo_depth(&mut self, depth: usize) -> bool {
        if !self.document_state.settings.set_undo_depth(depth) {
            return false;
        }
        self.sync_undo_depth();
        true
    }

    /// Bring every history to the current depth, the ones a document opened
    /// since the last call included. A history already at the depth is not
    /// touched, so this runs after every update.
    pub(crate) fn sync_undo_depth(&mut self) {
        let depth = self.document_state.settings.undo_depth;
        let docs = &mut self.document_state;
        for engine in docs.engines.values_mut() {
            engine.set_undo_depth(depth);
        }
        for engine in docs.board_engines_mut() {
            engine.set_undo_depth(depth);
        }
        for editor in docs.symbol_editors.values_mut() {
            editor.draft.history.set_cap(depth);
        }
        for editor in docs.footprint_editors.values_mut() {
            editor.draft.history.set_cap(depth);
        }
        for history in docs.net_class_history.values_mut() {
            history.set_undo_depth(depth);
        }
        for history in docs.rules_history.values_mut() {
            history.set_undo_depth(depth);
        }
        for history in docs.general_history.values_mut() {
            history.set_undo_depth(depth);
        }
        for draft in self.document_state.row_drafts.values_mut() {
            draft.history.set_undo_depth(depth);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use signex_types::schematic::SchematicSheet;

    use crate::app::{FootprintDocument, Message, Signex, SymbolDocument};

    fn app_with_every_history() -> Signex {
        let (mut app, _boot) = Signex::new();
        let docs = &mut app.document_state;
        let sheet = PathBuf::from("/p/a.snxsch");
        docs.engines.insert(
            sheet,
            signex_engine::Engine::new(SchematicSheet::default()).unwrap(),
        );
        let board: signex_types::pcb::PcbBoard =
            serde_json::from_value(serde_json::json!({"uuid": uuid::Uuid::nil()})).unwrap();
        docs.parked_pcb_boards.insert(
            PathBuf::from("/p/parked.snxpcb"),
            signex_engine::pcb::BoardEngine::new(board.clone(), 1),
        );
        docs.push_pcb_tab(
            "board".into(),
            PathBuf::from("/p/open.snxpcb"),
            None,
            signex_engine::pcb::BoardEngine::new(board, 1),
        )
        .expect("the path holds no board");
        let symbol = PathBuf::from("/p/a.snxsym");
        let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("S"));
        docs.symbol_editors
            .insert(symbol.clone(), SymbolDocument::new(symbol, file));
        let footprint = PathBuf::from("/p/a.snxfpt");
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("F"));
        docs.footprint_editors
            .insert(footprint.clone(), FootprintDocument::new(footprint, file));
        let project = crate::app::state::ProjectId::test_id(1);
        docs.net_class_history.insert(project, Default::default());
        docs.rules_history.insert(project, Default::default());
        docs.general_history.insert(project, Default::default());
        let address = crate::library::state::EditorAddress::new(
            PathBuf::from("/p/t.snxlib"),
            "t".into(),
            signex_library::RowId::new(),
        );
        let row = crate::library::state::ComponentPreviewState::from_row(
            crate::library::component_preview::test_row(),
        );
        app.open_row_editor(address, row);
        app
    }

    fn depths(app: &Signex) -> Vec<usize> {
        let d = &app.document_state;
        let mut all = Vec::new();
        all.extend(d.engines.values().map(|e| e.undo_depth()));
        all.extend(d.parked_pcb_boards.values().map(|e| e.undo_depth()));
        all.extend(
            (0..d.tabs.len())
                .filter_map(|idx| d.tab_board_engine(idx))
                .map(|e| e.undo_depth()),
        );
        all.extend(d.symbol_editors.values().map(|e| e.draft.history.cap()));
        all.extend(d.footprint_editors.values().map(|e| e.draft.history.cap()));
        all.extend(d.net_class_history.values().map(|h| h.undo_depth()));
        all.extend(d.rules_history.values().map(|h| h.undo_depth()));
        all.extend(d.general_history.values().map(|h| h.undo_depth()));
        all.extend(
            app.document_state
                .row_drafts
                .values()
                .map(|p| p.history.undo_depth()),
        );
        all
    }

    #[test]
    fn the_setting_reaches_every_kind_of_history_and_refuses_a_bad_depth() {
        let mut app = app_with_every_history();
        assert!(depths(&app).iter().all(|d| *d == 100), "{:?}", depths(&app));
        assert!(app.set_undo_depth(7));
        assert_eq!(depths(&app), vec![7; 9]);
        for bad in [0, 1001] {
            assert!(!app.set_undo_depth(bad));
        }
        assert_eq!(depths(&app), vec![7; 9], "a refused depth changes nothing");
    }

    const STEPS: usize = 10;

    /// Ten undo steps in the sheet engine, both board engines, the symbol
    /// editor and the footprint editor of `app_with_every_history`.
    fn app_with_steps() -> Signex {
        let mut app = app_with_every_history();
        let docs = &mut app.document_state;
        let engine = docs.engines.values_mut().next().expect("a sheet engine");
        for i in 0..STEPS {
            let wire = signex_types::schematic::Wire {
                color: None,
                uuid: uuid::Uuid::now_v7(),
                start: signex_types::schematic::Point::new(i as f64, 0.0),
                end: signex_types::schematic::Point::new(i as f64, 5.0),
                stroke_width: 0.0,
                unknown_columns: Default::default(),
                locked: false,
            };
            engine
                .execute(signex_engine::Command::PlaceWireSegment { wire })
                .expect("the wire is placed");
        }
        for engine in docs.board_engines_mut() {
            for i in 0..STEPS {
                let corner = |x: f64, y: f64| signex_types::pcb::Point { x, y };
                let outline = vec![
                    corner(0.0, 0.0),
                    corner(i as f64 + 1.0, 0.0),
                    corner(0.0, 5.0),
                ];
                engine
                    .execute(signex_engine::pcb::BoardCommand::SetBoardOutline { outline })
                    .expect("the outline is set");
            }
        }
        for editor in docs.symbol_editors.values_mut() {
            for _ in 0..STEPS {
                let snap = editor.snapshot();
                editor.commit_history(snap);
            }
        }
        for editor in docs.footprint_editors.values_mut() {
            for _ in 0..STEPS {
                let snap = editor.snapshot();
                editor.commit_history(snap);
            }
        }
        app
    }

    /// Undo steps held by the sheet engine, the open board, the parked
    /// board, the symbol and the footprint editor, in that order. Undoes the
    /// sheet engine to count it.
    fn steps_held(app: &mut Signex) -> [usize; 5] {
        let docs = &mut app.document_state;
        let engine = docs.engines.values_mut().next().expect("a sheet engine");
        let mut sheet = 0;
        while engine.undo().expect("undo").is_some() {
            sheet += 1;
        }
        let open = docs.boards.values().next().expect("an open board");
        let parked = docs
            .parked_pcb_boards
            .values()
            .next()
            .expect("a parked board");
        let symbol = docs.symbol_editors.values().next().expect("a symbol");
        let footprint = docs.footprint_editors.values().next().expect("a footprint");
        [
            sheet,
            open.undo_len(),
            parked.undo_len(),
            symbol.draft.history.undo_len(),
            footprint.draft.history.undo_len(),
        ]
    }

    #[test]
    fn a_refused_depth_leaves_every_recorded_step_in_place() {
        let mut app = app_with_steps();
        for bad in [0, 1001, usize::MAX] {
            assert!(!app.set_undo_depth(bad), "{bad}");
        }
        assert_eq!(app.document_state.settings.undo_depth, 100);
        assert_eq!(steps_held(&mut app), [STEPS; 5], "no history was trimmed");
    }

    #[test]
    fn a_reduction_at_run_time_drops_the_oldest_steps_of_every_history() {
        let mut app = app_with_steps();
        assert!(app.set_undo_depth(4));
        assert_eq!(depths(&app), vec![4; 9]);
        assert_eq!(steps_held(&mut app), [4; 5], "four steps stay in each");
    }

    #[test]
    fn a_document_opened_later_gets_the_depth_on_the_next_update() {
        let mut app = app_with_every_history();
        assert!(app.set_undo_depth(5));
        app.document_state.engines.insert(
            PathBuf::from("/p/b.snxsch"),
            signex_engine::Engine::new(SchematicSheet::default()).unwrap(),
        );
        let _task = app.update(Message::noop());
        assert!(
            app.document_state
                .engines
                .values()
                .all(|e| e.undo_depth() == 5),
            "every engine follows the setting"
        );
    }

    #[test]
    fn settings_the_shell_sets_reach_every_history() {
        let mut app = app_with_every_history();
        // Changed only to fill the new field (#4200); the depth is as it was.
        app.document_state.settings = crate::app::core::settings::CoreSettings {
            undo_depth: 3,
            ..Default::default()
        };
        app.sync_undo_depth();
        assert_eq!(depths(&app), vec![3; 9]);
    }

    #[test]
    fn two_apps_keep_their_own_depth() {
        let (mut first, _boot) = Signex::new();
        let (mut second, _boot) = Signex::new();
        let before = second.document_state.settings.undo_depth;
        second.document_state.engines.insert(
            PathBuf::from("/p/a.snxsch"),
            signex_engine::Engine::new(SchematicSheet::default()).unwrap(),
        );
        assert!(first.set_undo_depth(7));
        second.sync_undo_depth();
        assert_eq!(first.document_state.settings.undo_depth, 7);
        assert_eq!(second.document_state.settings.undo_depth, before);
        let engine = second.document_state.engines.values().next().unwrap();
        assert_eq!(engine.undo_depth(), before, "the other app is not touched");
    }
}
