//! Off-thread refresh of the project tree's filesystem facts (#111).

use iced::Task;

use crate::app::state::project_fs::{ProjectFsFacts, probe};
use crate::app::{Message, ProjectMsg, Signex};

impl Signex {
    /// Start a probe when the tree's inputs changed (`force` false) or the
    /// poll ticked (`force` true), unless one is already running.
    pub(crate) fn start_project_fs_probe(&mut self, force: bool) -> Option<Task<Message>> {
        start_project_fs_probe(self, force)
    }

    /// A probe landed: swap the facts in and rebuild the tree if they differ.
    pub(crate) fn handle_project_fs_probed(
        &mut self,
        generation: u64,
        facts: Result<Box<ProjectFsFacts>, String>,
    ) -> Task<Message> {
        handle_project_fs_probed(self, generation, facts)
    }
}

fn start_project_fs_probe(app: &mut Signex, force: bool) -> Option<Task<Message>> {
    let (generation, request) = app.document_state.project_fs.begin_probe(force)?;
    Some(Task::perform(
        async move {
            // ast-grep-ignore: no-raw-blocking-spawn (project_fs::probe does file IO itself; census edit rule)
            tokio::task::spawn_blocking(move || probe(&request))
                .await
                .map_err(|error| error.to_string())
        },
        move |facts| Message::Project(ProjectMsg::FsFactsProbed(generation, facts.map(Box::new))),
    ))
}

fn handle_project_fs_probed(
    app: &mut Signex,
    generation: u64,
    facts: Result<Box<ProjectFsFacts>, String>,
) -> Task<Message> {
    let finish = app
        .document_state
        .project_fs
        .finish_probe(generation, facts.map(|f| *f));
    if let Some(reason) = finish.warning {
        crate::diagnostics::log_warning(format!(
            "Project tree: the file-status check failed ({reason}); \
                 (missing) marks may be out of date until it succeeds"
        ));
    }
    for line in finish.repaired {
        crate::diagnostics::log_warning(line);
    }
    // A closed sheet changed outside Signex (a `git pull`, a copy): the
    // id read from its head before no longer describes it (#2172).
    let probe = &app.document_state.project_fs.facts;
    app.document_state
        .document_ids
        .forget_changed_headers(|path| probe.modified(path));
    if !finish.changed {
        return Task::none();
    }
    app.refresh_panel_ctx();
    // A sheet saved, or changed on disk, may change what an open block
    // diagram should hold: each one shown is checked again (#3179).
    app.check_open_block_diagrams()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use signex_types::project::{ProjectData, SheetEntry};

    use super::*;
    use crate::app::state::LoadedProject;

    fn app_with_sheet(dir: &Path) -> Signex {
        let (mut app, _task) = Signex::new();
        let id = app.document_state.mint_project_id();
        app.document_state.projects.push(LoadedProject {
            id,
            path: dir.join("P.snxprj"),
            data: ProjectData {
                document_id: None,
                description: None,
                name: "P".to_string(),
                dir: dir.to_string_lossy().into_owned(),
                schematic_root: None,
                pcb_file: None,
                sheets: vec![SheetEntry {
                    name: "S".to_string(),
                    filename: "S.snxsch".to_string(),
                    symbols_count: 0,
                    wires_count: 0,
                    labels_count: 0,
                    unknown: Default::default(),
                }],
                variant_definitions: Vec::new(),
                active_variant: None,
                variant_settings: Default::default(),
                libraries: Vec::new(),
                enable_git: false,
                net_classes: Vec::new(),
                rules: None,
                annotation: None,
                schematic_defaults: Default::default(),
                project_defaults: Default::default(),
                agent_journal: Default::default(),
                schematic_design: Default::default(),
                fab_outputs: None,
                router_tool_diameter: None,
                bom_alternates: Vec::new(),
                layout: None,
                lib_symbols: Default::default(),
                extensions: Default::default(),
                requirements: Default::default(),
                parameters: Default::default(),
                unknown: Default::default(),
            },
            pending_libraries: Default::default(),
            case_fold: Default::default(),
            case_probed: false,
            case_decided: false,
        });
        app
    }

    fn sheet_missing(app: &Signex) -> bool {
        app.document_view.panel_ctx.projects[0].sheets[0].missing
    }

    /// Run the probe the way the task would, then deliver its message.
    fn run_probe(app: &mut Signex, force: bool) {
        let (generation, request) = app
            .document_state
            .project_fs
            .begin_probe(force)
            .expect("a probe should start");
        let facts = Ok(Box::new(probe(&request)));
        let _ = app.handle_project_fs_probed(generation, facts);
    }

    #[test]
    fn missing_mark_follows_the_disk_only_when_a_probe_lands() {
        let tmp = tempfile::Builder::new()
            .prefix("snx-111")
            .tempdir()
            .unwrap();
        let sheet = tmp.path().join("S.snxsch");
        std::fs::write(&sheet, "x").unwrap();
        let mut app = app_with_sheet(tmp.path());

        app.refresh_panel_ctx();
        assert!(!sheet_missing(&app), "unprobed paths read as present");
        run_probe(&mut app, false);
        assert!(!sheet_missing(&app));

        std::fs::remove_file(&sheet).unwrap();
        app.refresh_panel_ctx();
        assert!(!sheet_missing(&app), "refresh_panel_ctx must not stat");
        // Nothing changed in the tree's inputs: only the poll tick re-probes.
        assert!(app.document_state.project_fs.begin_probe(false).is_none());
        run_probe(&mut app, true);
        assert!(sheet_missing(&app), "the probe result is shown");

        std::fs::write(&sheet, "x").unwrap();
        app.refresh_panel_ctx();
        assert!(
            sheet_missing(&app),
            "last known state stays until the probe"
        );
        run_probe(&mut app, true);
        assert!(!sheet_missing(&app));
    }

    #[test]
    fn a_save_completion_makes_the_next_update_probe() {
        let tmp = tempfile::Builder::new()
            .prefix("snx-111")
            .tempdir()
            .unwrap();
        let mut app = app_with_sheet(tmp.path());
        app.refresh_panel_ctx();
        run_probe(&mut app, false);
        assert!(!app.document_state.project_fs.probe_running());
        let done = crate::persist::DocumentSaveDone {
            path: tmp.path().join("S.snxsch"),
            revision: 0,
            save_as_from: None,
            bytes: std::sync::Arc::new(b"".to_vec()),
            sequence: 0,
            result: Ok(crate::persist::SaveOutcome::Written),
            recovery_hold: None,
        };
        let _ = app
            .update(crate::app::handlers::document_files::save_async_tests::save_ended(&app, done));
        assert!(
            app.document_state.project_fs.probe_running(),
            "the update started a probe"
        );
    }

    /// #2172: a closed sheet rewritten outside Signex (a `git pull`) has a new
    /// modification time; the id read from its head before is forgotten.
    #[test]
    fn a_probe_that_sees_a_changed_file_forgets_its_cached_head() {
        let tmp = tempfile::Builder::new()
            .prefix("snx-2172")
            .tempdir()
            .unwrap();
        let sheet = tmp.path().join("S.snxsch");
        std::fs::write(&sheet, "format = \"snxsch/1\"\n").unwrap();
        let mut app = app_with_sheet(tmp.path());
        let id = signex_types::document_id::DocumentId::new();
        let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1000);
        app.document_state
            .document_ids
            .set_header(sheet.clone(), Some(id), Some(long_ago));
        let unchanged = std::fs::metadata(&sheet).unwrap().modified().unwrap();
        let other = tmp.path().join("O.snxsch");
        app.document_state
            .document_ids
            .set_header(other.clone(), Some(id), Some(unchanged));

        app.refresh_panel_ctx();
        run_probe(&mut app, false);

        assert_eq!(
            app.document_state.document_ids.header(&sheet),
            None,
            "the sheet's time moved since its head was read"
        );
        assert!(
            app.document_state.document_ids.header(&other).is_some(),
            "a file the probe has no time for is left alone"
        );
    }

    #[test]
    fn a_changed_project_set_makes_the_next_update_probe() {
        let tmp = tempfile::Builder::new()
            .prefix("snx-111")
            .tempdir()
            .unwrap();
        let mut app = app_with_sheet(tmp.path());
        app.refresh_panel_ctx();
        assert!(app.document_state.project_fs.begin_probe(false).is_some());
        assert!(
            app.document_state.project_fs.begin_probe(true).is_none(),
            "no second probe while one is in flight"
        );
    }

    #[test]
    fn chatty_and_probe_messages_do_not_invalidate() {
        use crate::library::LibraryMessage;
        let tmp = tempfile::Builder::new()
            .prefix("snx-111")
            .tempdir()
            .unwrap();
        let mut app = app_with_sheet(tmp.path());
        app.refresh_panel_ctx();
        run_probe(&mut app, false);
        let _ = app.update(Message::Library(LibraryMessage::BrowserSearchChanged {
            library_path: tmp.path().to_path_buf(),
            value: "r".to_string(),
        }));
        let _ = app.update(Message::Library(LibraryMessage::ExternalEditsPollTicked));
        // Generation 0 is not in flight, so the cache drops it; this line
        // proves only that `FsFactsProbed` is off the allow-list, not the
        // stale-drop path.
        let _ = app.update(Message::Project(ProjectMsg::FsFactsProbed(
            0,
            Ok(Box::default()),
        )));
        assert!(
            app.document_state.project_fs.begin_probe(false).is_none(),
            "none of these touch the disk"
        );
    }

    #[test]
    fn a_dying_probe_worker_reaches_the_messages_panel() {
        let tmp = tempfile::Builder::new()
            .prefix("snx-1091")
            .tempdir()
            .unwrap();
        let mut app = app_with_sheet(tmp.path());
        app.refresh_panel_ctx();
        let reason = "probe-1091-unique-reason";
        // The probe result is handled in `update`, on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        let (generation, _) = app
            .document_state
            .project_fs
            .begin_probe(true)
            .expect("a probe should start");

        let _ = app.update(Message::Project(ProjectMsg::FsFactsProbed(
            generation,
            Err(reason.to_string()),
        )));

        assert_eq!(caught.count(reason), 1, "one Messages entry");
    }

    #[test]
    fn a_stale_probe_failure_is_not_reported() {
        let tmp = tempfile::Builder::new()
            .prefix("snx-1091")
            .tempdir()
            .unwrap();
        let mut app = app_with_sheet(tmp.path());
        let reason = "probe-1091-stale-unique-reason";
        // The probe result is handled in `update`, on this thread.
        let caught = crate::test_scope::OwnLines::begin();

        let _ = app.update(Message::Project(ProjectMsg::FsFactsProbed(
            0,
            Err(reason.to_string()),
        )));

        assert_eq!(
            caught.count(reason),
            0,
            "a probe nobody is waiting on stays quiet"
        );
    }
}
