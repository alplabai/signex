//! An open sheet replaced by its file read again: a Reload from disk and a
//! History restore (ADR-0006, slice 5c).

use std::path::Path;

use signex_engine::{Engine, EngineError};
use signex_i18n_ids::{Translatable, ids};
use signex_types::format::SheetLoadRepair;
use signex_types::schematic::SchematicSheet;

use super::SheetInstall;
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::restore_job::EditStamp;
use crate::app::state::DocumentState;
use crate::app::state::sheet_refs::file_label;
use crate::persist::ContentHash;

/// What is known about a sheet read again, besides its content.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ReloadInput {
    /// Whether the sheet's tab is the active one.
    pub(crate) in_view: bool,
    /// The open sheet as the read may replace it.
    pub(crate) read_from: EditStamp,
    /// What the file holds, for a read that answers a changed file. A History
    /// restore wrote the file itself and has recorded it already.
    pub(crate) disk: Option<ContentHash>,
}

/// How a sheet read again landed.
#[derive(Debug)]
#[must_use = "log the repairs and the notices"]
pub(crate) struct SheetReload {
    pub(crate) install: SheetInstall,
    /// What loading repaired, each for one line in Messages.
    pub(crate) repairs: Vec<SheetLoadRepair>,
    /// The sheet went in and holds a repair its file does not.
    pub(crate) is_repaired: bool,
    /// The open sheet was edited since the read began: nothing was touched.
    pub(crate) is_refused: bool,
}

impl DocumentState {
    /// Replace the sheet open at `path` by `sheet`, its file read again. It
    /// then matches the file, so it reads clean, unless loading repaired it.
    ///
    /// Nothing is touched when the open sheet is no longer the one
    /// `read_from` names: an edit made while the read ran is never dropped.
    /// A sheet the engine rejects leaves the save state as it was: in view
    /// the open engine stays, behind a tab the stale one goes.
    pub(crate) fn replace_reloaded_sheet(
        &mut self,
        path: &Path,
        mut sheet: SchematicSheet,
        read: ReloadInput,
    ) -> SheetReload {
        if self.sheet_stamp(path) != read.read_from {
            let text = Translatable::new(ids::NOTICE_LOAD_EDITED_DURING_READ)
                .arg("file", file_label(path));
            return SheetReload {
                install: SheetInstall::failed(Some(Notice::new(NoticeLevel::Warning, text))),
                repairs: Vec::new(),
                is_repaired: false,
                is_refused: true,
            };
        }
        let repairs = sheet.take_load_repairs();
        // A read-only sheet cannot be saved, so a repair to it stays a report.
        let is_repaired = !repairs.is_empty() && !sheet.is_read_only();
        if read.in_view
            && let Some(active) = self.active_path.clone()
        {
            self.hydrate_sheet_of(&mut sheet, &active);
        }
        let engine = Engine::new_with_path(sheet, Some(path.to_path_buf()))
            .map(crate::app::engine_ids::with_app_ids);
        let install = self.settle_reloaded_engine(path, engine, read, is_repaired);
        SheetReload {
            is_repaired: is_repaired && install.installed,
            is_refused: false,
            install,
            repairs,
        }
    }

    /// Install `engine` at `path` and, when it went in, make it the saved
    /// state: clean but for a repair, and `disk` what a save compares with.
    fn settle_reloaded_engine(
        &mut self,
        path: &Path,
        engine: Result<Engine, EngineError>,
        read: ReloadInput,
        is_repaired: bool,
    ) -> SheetInstall {
        let install = if read.in_view {
            self.install_active(path.to_path_buf(), engine)
        } else {
            self.replace_engine_at(path, engine)
        };
        if !install.installed {
            return install;
        }
        self.mark_document_clean(path);
        if is_repaired {
            self.mark_document_dirty(path);
        }
        if let Some(hash) = read.disk {
            self.document_saves.clear_failure(path);
            self.document_saves
                .set_baseline_from_read(path.to_path_buf(), hash);
        }
        install
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use signex_engine::Command;
    use signex_types::schematic::Junction;

    use super::*;
    use crate::app::Signex;

    const OLD: &[u8] = b"as opened";
    const DISK: &[u8] = b"changed outside";

    /// A sheet at `path` with one unsaved edit, whose save failed on a
    /// changed file.
    fn edited_sheet(path: &Path) -> Signex {
        let mut app = Signex::new().0;
        let docs = &mut app.document_state;
        let mut engine =
            Engine::new_with_path(SchematicSheet::default(), Some(path.to_path_buf())).unwrap();
        let junction = Junction {
            uuid: uuid::Uuid::now_v7(),
            ..Default::default()
        };
        engine.execute(Command::PlaceJunction { junction }).unwrap();
        docs.engines.insert(path.to_path_buf(), engine);
        docs.active_path = Some(path.to_path_buf());
        docs.mark_document_dirty(path);
        docs.document_saves
            .set_baseline(path.to_path_buf(), ContentHash::of(OLD));
        docs.document_saves
            .record_failure(path.to_path_buf(), "disk changed".into());
        app
    }

    fn input(docs: &DocumentState, path: &Path, in_view: bool) -> ReloadInput {
        ReloadInput {
            in_view,
            read_from: docs.sheet_stamp(path),
            disk: Some(ContentHash::of(DISK)),
        }
    }

    fn assert_save_still_asks(docs: &DocumentState, path: &Path) {
        assert!(docs.is_document_dirty(path));
        assert_eq!(
            docs.document_saves.baseline(path),
            Some(ContentHash::of(OLD))
        );
        assert!(docs.document_saves.failure(path).is_some());
    }

    #[test]
    fn a_landed_reload_is_the_saved_state_and_what_a_save_compares_with() {
        for in_view in [true, false] {
            let path = PathBuf::from("/w/landed.snxsch");
            let mut app = edited_sheet(&path);
            let docs = &mut app.document_state;
            let read = input(docs, &path, in_view);

            let landed = docs.replace_reloaded_sheet(&path, SchematicSheet::default(), read);

            assert!(landed.install.installed && !landed.is_repaired);
            assert!(docs.engines[&path].document().junctions.is_empty());
            assert!(docs.engines[&path].is_at_save_point());
            assert!(docs.engines[&path].has_host_id_source());
            assert!(!docs.is_document_dirty(&path));
            assert_eq!(
                docs.document_saves.baseline(&path),
                Some(ContentHash::of(DISK))
            );
            assert!(docs.document_saves.failure(&path).is_none());
        }
    }

    #[test]
    fn an_edit_after_the_read_started_refuses_the_reload_whole() {
        for in_view in [true, false] {
            let path = PathBuf::from("/w/edited.snxsch");
            let mut app = edited_sheet(&path);
            let docs = &mut app.document_state;
            let read = input(docs, &path, in_view);
            let junction = Junction {
                uuid: uuid::Uuid::now_v7(),
                ..Default::default()
            };
            let engine = docs.engines.get_mut(&path).unwrap();
            engine.execute(Command::PlaceJunction { junction }).unwrap();

            let landed = docs.replace_reloaded_sheet(&path, SchematicSheet::default(), read);

            assert!(landed.is_refused && !landed.install.installed);
            assert_eq!(landed.install.notices.len(), 1, "it says so");
            assert_eq!(docs.engines[&path].document().junctions.len(), 2);
            assert_save_still_asks(docs, &path);
        }
    }

    /// #1470, #1854, #1916: a rejected sheet keeps the edited one in view,
    /// its unsaved mark, the old baseline and the save failure.
    #[test]
    fn a_rejected_sheet_in_view_keeps_the_open_one_and_the_conflict() {
        let path = PathBuf::from("/w/rejected.snxsch");
        let mut app = edited_sheet(&path);
        let docs = &mut app.document_state;
        let read = input(docs, &path, true);

        let failed = Err(EngineError::MissingPath);
        let install = docs.settle_reloaded_engine(&path, failed, read, false);

        assert!(!install.installed);
        assert_eq!(install.notices.len(), 1);
        assert_eq!(docs.engines[&path].document().junctions.len(), 1);
        assert!(!docs.engines[&path].is_at_save_point());
        assert_save_still_asks(docs, &path);
    }

    /// Behind a tab the stale engine goes, so a save cannot undo the file.
    #[test]
    fn a_rejected_sheet_behind_a_tab_drops_the_stale_one() {
        let path = PathBuf::from("/w/rejected_behind.snxsch");
        let mut app = edited_sheet(&path);
        let docs = &mut app.document_state;
        let read = input(docs, &path, false);

        let failed = Err(EngineError::MissingPath);
        let install = docs.settle_reloaded_engine(&path, failed, read, false);

        assert!(!install.installed);
        assert_eq!(install.notices.len(), 1);
        assert!(!docs.engines.contains_key(&path));
        assert_save_still_asks(docs, &path);
    }

    /// #1854: the same holds for an older sheet that is read-only.
    #[test]
    fn a_rejected_sheet_keeps_a_read_only_one_dirty() {
        let path = PathBuf::from("/w/readonly.snxsch");
        let mut app = Signex::new().0;
        let docs = &mut app.document_state;
        let mut sheet = SchematicSheet::default();
        sheet.unknown.newer_minor_source = Some("1.99".to_string());
        let engine = Engine::new_with_path(sheet, Some(path.clone())).unwrap();
        docs.engines.insert(path.clone(), engine);
        docs.mark_document_dirty(&path);
        let read = input(docs, &path, true);

        let failed = Err(EngineError::MissingPath);
        let install = docs.settle_reloaded_engine(&path, failed, read, false);

        assert!(!install.installed);
        assert!(docs.is_document_dirty(&path));
        assert!(!docs.engines[&path].is_at_save_point());
    }

    #[test]
    fn a_repaired_sheet_lands_modified_and_a_read_only_one_does_not() {
        for read_only in [false, true] {
            let path = PathBuf::from("/w/repaired.snxsch");
            let mut app = edited_sheet(&path);
            let docs = &mut app.document_state;
            let read = input(docs, &path, true);
            let sheet = crate::app::sheet_repairs::tests::repaired_sheet(read_only);

            let landed = docs.replace_reloaded_sheet(&path, sheet, read);

            assert_eq!(landed.repairs.len(), 1, "told either way");
            assert_eq!(landed.is_repaired, !read_only);
            assert_eq!(docs.is_document_dirty(&path), !read_only);
        }
    }
}
