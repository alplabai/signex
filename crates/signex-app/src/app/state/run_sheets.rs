//! What a headless run's command client may take of the open sheets from
//! memory. Each sheet's path is judged against the run's folders off the
//! UI thread: by the worker that reads an opened sheet or writes a Save As,
//! whose message carries the verdict, and once for every open sheet when
//! the run's folders are set. `update` only reads the verdict. A sheet with
//! none (installed by a synchronous path) counts as outside, so its project
//! is read off the UI thread, where the walk keeps to the folders. Rules:
//! `docs/CLI.md`, "Only this run's folders are shown".

use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;

use super::DocumentState;
use crate::app::core::run_folders::RunFolders;
pub(crate) use crate::app::core::run_sheets::RunSheets;

impl DocumentState {
    /// Keep a headless run's command client to `folders`: every open sheet
    /// is judged now, as the run starts; one opened or saved as later gets
    /// its worker's verdict ([`Self::record_run_sheet`]).
    pub(crate) fn limit_sheets_to_run_folders(&mut self, folders: RunFolders) {
        let inside = (self.engines.keys())
            .filter(|path| folders.holds(path))
            .cloned()
            .collect();
        self.run_sheets = RunSheets::new(folders, inside);
    }

    /// Keep the verdict a worker reached on the sheet now open at `path`
    /// (`Some(inside)`); `None` (no run folders when it was judged) leaves
    /// the sheet unjudged. Reads no disk.
    pub(crate) fn record_run_sheet(&mut self, path: &Path, inside: Option<bool>) {
        self.run_sheets.record(path, inside);
    }

    /// The sheet at `path` was closed or moved away: its verdict goes.
    pub(crate) fn forget_run_sheet(&mut self, path: &Path) {
        self.run_sheets.forget(path);
    }

    /// Every open sheet as it is now, with whether it is dirty: a refused
    /// command must leave this as it found it, the sheets inside the run's
    /// folders too, and open no draft.
    #[cfg(test)]
    pub(crate) fn open_documents_snapshot(
        &self,
    ) -> std::collections::BTreeMap<PathBuf, (String, bool)> {
        let snapshot = |(path, engine): (&PathBuf, &signex_engine::Engine)| {
            let content = serde_json::to_string(engine.document()).expect("a sheet encodes");
            (path.clone(), (content, self.is_document_dirty(path)))
        };
        self.engines.iter().map(snapshot).collect()
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use signex_types::schematic::SchematicSheet;

    use crate::app::Signex;
    use crate::app::document_read::{LoadedDocument, ReadRequest};

    /// Run folders that hold the paths under `/w` and count each judgement.
    fn counted_folders(app: &mut Signex) -> Arc<AtomicUsize> {
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        app.limit_reads_to_run_folders(move |path| {
            counted.fetch_add(1, Ordering::SeqCst);
            path.starts_with("/w")
        });
        calls
    }

    /// A sheet read lands with the verdict its worker reached; `update`
    /// keeps that verdict and judges nothing itself, whatever the folders
    /// would say now.
    #[test]
    fn a_read_sheet_keeps_the_verdict_its_worker_sent() {
        let (mut app, _boot) = Signex::new();
        let calls = counted_folders(&mut app);
        let before = calls.load(Ordering::SeqCst);
        for (path, inside) in [("/w/a.snxsch", false), ("/x/b.snxsch", true)] {
            let path = PathBuf::from(path);
            let opens = &mut app.document_state.pending_opens;
            let generation = opens.begin(path.clone()).expect("claim");
            let request = ReadRequest {
                path: path.clone(),
                generation,
            };
            let read = LoadedDocument::Schematic {
                title: "sheet".into(),
                sheet: Box::new(SchematicSheet::default()),
                disk: crate::persist::DiskRead::of_bytes(b""),
            };

            let _ = app.handle_document_read_finished(request, Ok(Box::new(read)), Some(inside));

            assert!(app.document_state.engines.contains_key(&path), "installed");
            let reads = app.document_state.run_sheets.reads(&path);
            assert_eq!(reads, inside, "{}", path.display());
        }
        assert_eq!(
            calls.load(Ordering::SeqCst),
            before,
            "update judged nothing"
        );
    }

    /// A sheet installed with no verdict (a synchronous path) counts as
    /// outside, and a closed or failed one drops its verdict.
    #[test]
    fn an_unjudged_sheet_counts_as_outside() {
        let (mut app, _boot) = Signex::new();
        let path = PathBuf::from("/w/b.snxsch");
        assert!(
            app.document_state.run_sheets.reads(&path),
            "no run: every sheet"
        );
        let _calls = counted_folders(&mut app);
        let docs = &mut app.document_state;
        let engine = signex_engine::Engine::new(SchematicSheet::default()).expect("engine");
        docs.insert_engine(path.clone(), engine);
        assert!(!docs.run_sheets.reads(&path), "installed with no verdict");

        docs.record_run_sheet(&path, Some(true));
        assert!(docs.run_sheets.reads(&path));
        let _ = docs.replace_engine_at(&path, Err(signex_engine::EngineError::MissingPath));
        assert!(!docs.run_sheets.reads(&path), "a failed install drops it");
    }

    /// Run folders set while sheets are open judge each of them as the run
    /// starts.
    #[test]
    fn the_sheets_open_when_a_run_starts_are_judged_then() {
        let (mut app, _boot) = Signex::new();
        let (inside, outside) = (PathBuf::from("/w/a.snxsch"), PathBuf::from("/x/a.snxsch"));
        for path in [&inside, &outside] {
            let engine = signex_engine::Engine::new(SchematicSheet::default()).expect("engine");
            app.document_state.insert_engine(path.clone(), engine);
        }
        let _calls = counted_folders(&mut app);
        assert!(app.document_state.run_sheets.reads(&inside));
        assert!(!app.document_state.run_sheets.reads(&outside));
    }
}
