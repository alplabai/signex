//! The Import Library dialog's handlers (mockup row 211, #3117–#3121). The
//! dialog's model is `crate::library::import_dialog`; the converter search,
//! the pickers and the folder check run as tasks, and every run (the
//! staged preview or dry run, and the import) goes through
//! [`Signex::start_library_import`]. The staged preview's reads and
//! removal are in [`staged`], the result's report actions in [`report`].

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use signex_i18n::{Translatable, ids};

use super::*;
use crate::app::converter_port::converter_access;
use crate::ignore::IgnoreResult as _;
use crate::library::import_dialog::notices::RunProblem;
use crate::library::import_dialog::progress::{ends_item, item_in_flight};
use crate::library::import_dialog::result::{ImportResult, Mounted, RequiredLibrary};
use crate::library::import_dialog::{
    self as dialog, FolderAfter, ImportDialogMsg, ImportDialogState, ImportEnd, PreviewState,
    SourceKind, Step, TargetCheck,
};
use crate::library_import::run::DESCRIBE_FOLDER;
use crate::library_import::run_state::{ImportFinished, MountTarget};
use crate::library_import::snapshot::default_libraries_root;
use crate::library_import::staging::stale_cutoff;
use crate::library_import::{MountScope, ProgressEvent, RunMode};

mod report;
mod staged;
mod target;

pub(super) use staged::discard_staged;
pub(crate) use target::check_target;

/// The temp folders of dry runs are named with this prefix; only such a
/// folder is ever removed by the dialog.
const PREVIEW_DIR_PREFIX: &str = "signex-library-preview-";

fn dialog_message(m: ImportDialogMsg) -> Message {
    Message::Library(dialog::msg(m))
}

/// Remove a dry run's temp folder on a worker; anything not named like one
/// is left alone.
pub(super) fn remove_preview_dir(dir: PathBuf) -> Task<Message> {
    Task::future(async move {
        // ast-grep-ignore: no-raw-blocking-spawn (remove_dry_run_dir_now does file IO itself; census edit rule)
        tokio::task::spawn_blocking(move || remove_dry_run_dir_now(&dir))
            .await
            .ignore("the removal logs its own failure");
    })
    .discard()
}

/// Remove a dry run's temp folder now, when it is named like one.
/// Blocking.
fn remove_dry_run_dir_now(dir: &std::path::Path) {
    let ours = dir
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with(PREVIEW_DIR_PREFIX));
    if !ours {
        return;
    }
    if let Err(e) = std::fs::remove_dir_all(dir)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!(
            "Library import: could not remove the preview {}: {e}",
            dir.display()
        );
    }
}

impl Signex {
    pub(super) fn handle_import_dialog(&mut self, msg: ImportDialogMsg) -> Task<Message> {
        handle_import_dialog(self, msg)
    }

    /// The one-second tick behind step 3's elapsed time: only while the
    /// dialog shows a running import, so it costs nothing otherwise.
    pub(crate) fn import_elapsed_subscription(&self) -> iced::Subscription<Message> {
        import_elapsed_subscription(self)
    }

    fn edit_import_dialog(&mut self, edit: impl FnOnce(&mut ImportDialogState)) -> Task<Message> {
        edit_import_dialog(self, edit)
    }

    fn with_import_dialog(&mut self, edit: impl FnOnce(&mut ImportDialogState)) {
        with_import_dialog(self, edit)
    }

    /// Open the dialog on step 1 and look for converters; opened for a
    /// project, "This project" is preselected and means it. An open dialog
    /// stays as it is.
    fn open_import_dialog(&mut self, project: Option<crate::app::ProjectId>) -> Task<Message> {
        open_import_dialog(self, project)
    }

    /// Remove, on a worker, the staging folders a crash left (#3171) in the
    /// default library folder; Next sweeps the chosen folder's parent.
    fn sweep_stale_previews(&self) -> Task<Message> {
        sweep_stale_previews(self)
    }

    /// The converter search on a worker, answered from the session's cache
    /// when nothing it depends on changed.
    fn discover_converters(&mut self) -> Task<Message> {
        discover_converters(self)
    }

    fn pick_import_sources(&mut self) -> Task<Message> {
        pick_import_sources(self)
    }

    fn pick_import_database(&mut self) -> Task<Message> {
        pick_import_database(self)
    }

    fn pick_import_location(&mut self) -> Task<Message> {
        pick_import_location(self)
    }

    /// Next (from step 1) and Import (from step 2) first check the folder
    /// on a worker; the run starts from [`Self::import_target_checked`].
    fn check_import_target(&mut self, from: Step, mode: RunMode) -> Task<Message> {
        check_import_target(self, from, mode)
    }

    /// Import on step 2: the dry run's temp folder goes, then the folder
    /// check, then the import. A staged preview is kept for the import to
    /// move into place; one whose options no longer match the dialog's is
    /// removed and the preview runs again.
    fn import_pressed(&mut self) -> Task<Message> {
        import_pressed(self)
    }

    /// Start the preview or the import, and move to its step when the
    /// engine took it. A new import's preview is staged beside the chosen
    /// folder (#3171) and its Import moves that into place; an update's
    /// preview is a dry run into a new temp folder.
    fn start_dialog_run(&mut self, mode: RunMode) -> Task<Message> {
        start_dialog_run(self, mode)
    }

    /// Back from step 2 (or from a failed import): a running dry run is
    /// cancelled and its folder removed.
    fn import_dialog_back(&mut self) -> Task<Message> {
        import_dialog_back(self)
    }

    /// Cancel, the header close, Esc and the window's close: a running
    /// import is cancelled (the dialog stays until it has stopped);
    /// otherwise the dialog closes, cancelling a dry run and removing its
    /// folder.
    fn import_dialog_closed(&mut self) -> Task<Message> {
        import_dialog_closed(self)
    }

    /// The dialog's window went away without a close request: as Closed,
    /// except that a running import keeps the dialog (the sync shows the
    /// window again).
    pub(crate) fn import_dialog_window_vanished(&mut self) -> Task<Message> {
        import_dialog_window_vanished(self)
    }

    /// Cancel the import: at once when no item is in flight, else at the
    /// next item boundary ([`Self::import_dialog_progress`]). A second
    /// Cancel (or Esc, or Close) while it waits stops the run now, so a
    /// converter stuck on one item can always be stopped.
    fn request_dialog_cancel(&mut self) {
        request_dialog_cancel(self)
    }

    /// A running dry run is told to stop; its result is no longer awaited.
    fn stop_dialog_preview(&mut self) {
        stop_dialog_preview(self)
    }

    /// The dry run's temp folder, removed on a worker.
    fn take_preview_dir(&mut self) -> Task<Message> {
        take_preview_dir(self)
    }

    /// A progress event of the running import, with the one before it.
    /// A Cancel waiting for the current item takes effect once it is done.
    pub(super) fn import_dialog_progress(
        &mut self,
        previous: Option<&ProgressEvent>,
        event: &ProgressEvent,
    ) {
        import_dialog_progress(self, previous, event)
    }

    /// Where the finished import the dialog shows was mounted, and the
    /// libraries it requires.
    pub(super) fn import_dialog_mounted(
        &mut self,
        mounted: Mounted,
        required: Vec<RequiredLibrary>,
    ) {
        import_dialog_mounted(self, mounted, required)
    }

    /// A run ended. `mode` is the run's own. Returns whether the dialog
    /// shows the result, so no notice repeats it.
    pub(super) fn import_dialog_run_finished(
        &mut self,
        finished: &ImportFinished,
        mode: Option<RunMode>,
    ) -> bool {
        import_dialog_run_finished(self, finished, mode)
    }
}

fn handle_import_dialog(app: &mut Signex, msg: ImportDialogMsg) -> Task<Message> {
    let root = default_libraries_root();
    match msg {
        ImportDialogMsg::Requested => app.open_import_dialog(None),
        ImportDialogMsg::RequestedForProject(id) => app.open_import_dialog(Some(id)),
        ImportDialogMsg::DiscoveryFinished(cache) => {
            let discovery = cache.as_ref().map(|c| c.discovery.clone());
            if let Some(d) = app.library.import_dialog.as_mut() {
                d.discovery = Some(discovery.unwrap_or_default());
            }
            if let Some(cache) = cache {
                app.library.import.discovered = Some(*cache);
            }
            Task::none()
        }
        ImportDialogMsg::RescanPressed => {
            app.with_import_dialog(|d| d.discovery = None);
            app.discover_converters()
        }
        ImportDialogMsg::SourceKindPicked(kind) => app.edit_import_dialog(|d| {
            if d.source_kind != kind {
                d.source_kind = kind;
                d.apply_sources(Vec::new(), None);
            }
        }),
        ImportDialogMsg::BrowsePressed => app.pick_import_sources(),
        ImportDialogMsg::SourcesPicked(Some(paths)) if !paths.is_empty() => {
            app.edit_import_dialog(|d| d.apply_sources(paths, root.as_deref()))
        }
        ImportDialogMsg::SourcesPicked(_)
        | ImportDialogMsg::DatabasePicked(None)
        | ImportDialogMsg::LocationPicked(None) => Task::none(),
        ImportDialogMsg::ConverterPicked(path) => {
            app.edit_import_dialog(|d| d.converter = Some(path))
        }
        ImportDialogMsg::DatabaseEdited(text) => app.edit_import_dialog(|d| d.database = text),
        ImportDialogMsg::DatabaseBrowsePressed => app.pick_import_database(),
        ImportDialogMsg::DatabasePicked(Some(path)) => {
            app.edit_import_dialog(|d| d.database = path.display().to_string())
        }
        ImportDialogMsg::NameEdited(name) => app.edit_import_dialog(|d| {
            d.name_edited = true;
            d.set_name(name, root.as_deref());
        }),
        ImportDialogMsg::LocationEdited(text) => app.edit_import_dialog(|d| d.set_location(text)),
        ImportDialogMsg::LocationBrowsePressed => app.pick_import_location(),
        ImportDialogMsg::LocationPicked(Some(path)) => {
            app.edit_import_dialog(|d| d.set_location(path.display().to_string()))
        }
        ImportDialogMsg::MountForAllToggled => {
            app.edit_import_dialog(|d| d.mount_for_all = !d.mount_for_all)
        }
        ImportDialogMsg::ModelsToggled => {
            app.edit_import_dialog(|d| d.include_models = !d.include_models)
        }
        ImportDialogMsg::NextPressed => app.check_import_target(Step::Source, RunMode::Preview),
        ImportDialogMsg::ImportPressed => app.import_pressed(),
        ImportDialogMsg::TargetChecked { location, check } => {
            app.import_target_checked(location, check)
        }
        ImportDialogMsg::UpdateAccepted => app.import_update_accepted(),
        ImportDialogMsg::BackPressed => app.import_dialog_back(),
        ImportDialogMsg::FilterEdited(text) => app.edit_import_dialog(|d| d.filter = text),
        ImportDialogMsg::SeverityToggled(severity) => {
            app.edit_import_dialog(|d| d.toggle_severity(severity))
        }
        ImportDialogMsg::ItemSelected(index) => {
            app.edit_import_dialog(|d| d.selected_item = Some(index))
        }
        ImportDialogMsg::PreviewTabPicked(tab) => app.edit_import_dialog(|d| d.preview_tab = tab),
        ImportDialogMsg::PartsRead { dir, parts } => app.preview_parts_read(dir, parts),
        ImportDialogMsg::PartFilterEdited(text) => {
            let i18n = app.ui_state.i18n.clone();
            app.edit_import_dialog(|d| d.set_part_filter(text, &i18n))
        }
        ImportDialogMsg::PartSelected(index) => app.preview_part_selected(index),
        ImportDialogMsg::PartDrawingRead { dir, index, read } => {
            app.preview_part_drawing_read(dir, index, read)
        }
        ImportDialogMsg::PartFootprintPicked(reference) => app.edit_import_dialog(|d| {
            if let Some(view) = d.part_view.as_mut() {
                view.footprint = Some(reference);
            }
        }),
        ImportDialogMsg::ElapsedTicked(now) => app.edit_import_dialog(|d| d.clock.tick(now)),
        ImportDialogMsg::CancelPressed | ImportDialogMsg::Closed => app.import_dialog_closed(),
        ImportDialogMsg::ResultTabPicked(tab) => app.edit_import_dialog(|d| d.result_tab = tab),
        ImportDialogMsg::SaveReportPressed => app.pick_import_report_target(),
        ImportDialogMsg::ReportSavePicked(target) => app.save_import_report(target),
        ImportDialogMsg::ReportSaved(saved) => app.import_report_saved(saved),
        ImportDialogMsg::OpenReportPressed => app.open_import_report(),
        ImportDialogMsg::ReportOpened(opened) => app.import_report_opened(opened),
        ImportDialogMsg::OpenInBrowserPressed => app.open_imported_library(),
        ImportDialogMsg::LibraryMenuToggled(file) => {
            let open = app.library.import_menu.as_ref() == Some(&file);
            app.library.import_menu = (!open).then_some(file);
            Task::none()
        }
        ImportDialogMsg::StoredReportRequested(file) => app.read_stored_import_report(file),
        ImportDialogMsg::StoredReportRead {
            library_file,
            report,
        } => app.stored_import_report_read(library_file, report),
    }
}

fn import_elapsed_subscription(app: &Signex) -> iced::Subscription<Message> {
    let running = app.library.import_dialog.as_deref().is_some_and(|d| {
        d.step == Step::Import
            && d.import_end.is_none()
            && d.awaiting.is_some_and(|mode| !mode.is_preview())
    });
    if !running {
        return iced::Subscription::none();
    }
    iced::time::every(std::time::Duration::from_secs(1))
        .map(|now| Message::Library(dialog::msg(ImportDialogMsg::ElapsedTicked(now))))
}

fn edit_import_dialog(
    app: &mut Signex,
    edit: impl FnOnce(&mut ImportDialogState),
) -> Task<Message> {
    app.with_import_dialog(edit);
    Task::none()
}

fn with_import_dialog(app: &mut Signex, edit: impl FnOnce(&mut ImportDialogState)) {
    if let Some(d) = app.library.import_dialog.as_deref_mut() {
        edit(d);
    }
}

fn open_import_dialog(app: &mut Signex, project: Option<crate::app::ProjectId>) -> Task<Message> {
    if app.library.import_dialog.is_some() {
        return Task::none();
    }
    let mut state = ImportDialogState::new();
    if let Some(id) = project.filter(|&id| app.document_state.project_by_id(id).is_some()) {
        state.project = Some(id);
        state.mount_for_all = false;
    }
    app.library.import_dialog = Some(Box::new(state));
    Task::batch([app.discover_converters(), app.sweep_stale_previews()])
}

fn sweep_stale_previews(app: &Signex) -> Task<Message> {
    let roots: Vec<PathBuf> = default_libraries_root().into_iter().collect();
    let started = stale_cutoff(app.library.import.session_started.0);
    Task::future(async move {
        crate::io_ports::worker::run_job(move || {
            crate::library_import::staging::sweep_stale(&roots, started)
        })
        .await
        .ignore("the sweep logs what it removes or keeps");
    })
    .discard()
}

fn discover_converters(app: &mut Signex) -> Task<Message> {
    let cache = app.library.import.discovered.clone();
    let converters = converter_access(app, DESCRIBE_FOLDER.as_ref());
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                crate::library_import::discovery::discover(&converters, cache.as_ref())
            })
            .await
        },
        |found| match found {
            Ok(cache) => dialog_message(ImportDialogMsg::DiscoveryFinished(Some(Box::new(cache)))),
            Err(e) => {
                log::warn!("Library import: the converter search failed: {e}");
                dialog_message(ImportDialogMsg::DiscoveryFinished(None))
            }
        },
    )
}

fn pick_import_sources(app: &mut Signex) -> Task<Message> {
    let Some(d) = app.library.import_dialog.as_deref() else {
        return Task::none();
    };
    let i18n = &app.ui_state.i18n;
    let mut picker = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::LIBRARY_IMPORT_DIALOG_PICK_TITLE);
    for filter in d.picker_filters() {
        picker = picker.add_filter(filter.label, &filter.extensions);
    }
    match d.source_kind {
        SourceKind::Files => Task::perform(picker.pick_files(), |paths| {
            dialog_message(ImportDialogMsg::SourcesPicked(paths))
        }),
        SourceKind::Database => Task::perform(picker.pick_file(), |path| {
            dialog_message(ImportDialogMsg::SourcesPicked(path.map(|p| vec![p])))
        }),
    }
}

fn pick_import_database(app: &mut Signex) -> Task<Message> {
    let picker = app.ui_state.io.picker.dialog().title_in(
        &app.ui_state.i18n,
        ids::LIBRARY_IMPORT_DIALOG_DATABASE_PICK_TITLE,
    );
    Task::perform(picker.pick_file(), |path| {
        dialog_message(ImportDialogMsg::DatabasePicked(path))
    })
}

fn pick_import_location(app: &mut Signex) -> Task<Message> {
    let picker = app.ui_state.io.picker.dialog().title_in(
        &app.ui_state.i18n,
        ids::LIBRARY_IMPORT_DIALOG_LOCATION_PICK_TITLE,
    );
    Task::perform(picker.pick_folder(), |pick| {
        let path = pick.map(crate::io_ports::FolderPick::into_path);
        dialog_message(ImportDialogMsg::LocationPicked(path))
    })
}

fn check_import_target(app: &mut Signex, from: Step, mode: RunMode) -> Task<Message> {
    let Some(d) = app.library.import_dialog.as_deref_mut() else {
        return Task::none();
    };
    if d.step != from || d.awaiting.is_some() || d.checking_target || d.blocker().is_some() {
        return Task::none();
    }
    // The engine takes one run at a time. A dry run this dialog left
    // (Back, Close) is still stopping; any other run is not its own.
    if app.library.import.running.is_some() {
        if !d.run_stopping {
            d.other_run_active = true;
        }
        return Task::none();
    }
    d.checking_target = true;
    d.pending_run = Some(mode);
    let location = d.location_path();
    // Next also sweeps the chosen folder's parent for staging folders a
    // crash left (#3171), before the new preview is staged there.
    let sweep: Vec<PathBuf> = match mode {
        RunMode::Preview => location.parent().map(PathBuf::from).into_iter().collect(),
        _ => Vec::new(),
    };
    let started = stale_cutoff(app.library.import.session_started.0);
    Task::perform(
        async move {
            let checked = location.clone();
            let check = crate::io_ports::worker::run_job(move || {
                crate::library_import::staging::sweep_stale(&sweep, started);
                check_target(&checked)
            })
            .await
            .unwrap_or_else(|e| {
                TargetCheck::Refused(
                    Translatable::new(ids::LIBRARY_IMPORT_DIALOG_TARGET_UNREADABLE)
                        .arg("path", location.display().to_string())
                        .arg("error", e.to_string()),
                )
            });
            (location, check)
        },
        |(location, check)| dialog_message(ImportDialogMsg::TargetChecked { location, check }),
    )
}

fn import_pressed(app: &mut Signex) -> Task<Message> {
    let Some(d) = app.library.import_dialog.as_deref_mut() else {
        return Task::none();
    };
    if d.step != Step::Preview || d.preview_outcome().is_none() {
        return Task::none();
    }
    d.move_problem = None;
    if let Some(staged) = d.staged.as_deref() {
        let current = d.request(RunMode::Stage, d.location_path());
        if current.as_ref() != Some(&staged.request) {
            let cleanup = app.take_staged_preview();
            app.with_import_dialog(|d| {
                d.step = Step::Source;
                d.preview = None;
            });
            return Task::batch([
                cleanup,
                app.check_import_target(Step::Source, RunMode::Preview),
            ]);
        }
    }
    let cleanup = app.take_preview_dir();
    Task::batch([
        cleanup,
        app.check_import_target(Step::Preview, RunMode::Import),
    ])
}

fn start_dialog_run(app: &mut Signex, mode: RunMode) -> Task<Message> {
    let Some(d) = app.library.import_dialog.as_deref() else {
        return Task::none();
    };
    let mode = match mode {
        RunMode::Preview if !d.is_update() => RunMode::Stage,
        other => other,
    };
    let for_all = mode.is_preview() || d.mount_for_all;
    // The project the dialog was opened for, while it is loaded.
    let project = d
        .project
        .and_then(|id| app.document_state.project_by_id(id))
        .map(|p| p.path.clone());
    let output = match mode {
        RunMode::Preview => {
            std::env::temp_dir().join(format!("{PREVIEW_DIR_PREFIX}{}", uuid::Uuid::now_v7()))
        }
        RunMode::Import | RunMode::Update | RunMode::Stage => d.location_path(),
    };
    let Some(mut job) = d.job(mode, output.clone()) else {
        return Task::none();
    };
    // The engine gets its own copy; the dialog keeps the preview until
    // the run says whether it was moved.
    if mode == RunMode::Import {
        job.adopt = d.staged.clone();
    }
    let task = match project {
        Some(path) if !for_all => app.start_library_import_into(job, MountTarget::Project(path)),
        _ if for_all || app.document_state.active_project.is_none() => {
            app.start_library_import(job, MountScope::AllProjects)
        }
        _ => app.start_library_import(job, MountScope::ThisProject),
    };
    let started = app
        .library
        .import
        .running
        .as_ref()
        .is_some_and(|run| run.output == output && run.mode == mode);
    if let (true, Some(d)) = (started, app.library.import_dialog.as_deref_mut()) {
        d.awaiting = Some(mode);
        d.cancel_pending = false;
        d.clock.start(std::time::Instant::now());
        d.phases.clear();
        d.import_end = None;
        if mode.is_preview() {
            d.step = Step::Preview;
            d.preview = Some(PreviewState::Running);
            if mode == RunMode::Preview {
                d.preview_dir = Some(output);
            }
            d.selected_item = None;
            d.clear_drawn_preview();
        } else {
            d.step = Step::Import;
        }
    }
    task
}

fn import_dialog_back(app: &mut Signex) -> Task<Message> {
    let Some(d) = app.library.import_dialog.as_deref() else {
        return Task::none();
    };
    let importing = d.step == Step::Import && d.import_end.is_none();
    if d.step == Step::Source || importing {
        return Task::none();
    }
    app.stop_dialog_preview();
    let cleanup = Task::batch([app.take_preview_dir(), app.take_staged_preview()]);
    app.with_import_dialog(|d| {
        d.step = Step::Source;
        d.preview = None;
        d.import_end = None;
        d.phases.clear();
    });
    cleanup
}

fn import_dialog_closed(app: &mut Signex) -> Task<Message> {
    let Some(d) = app.library.import_dialog.as_deref() else {
        return Task::none();
    };
    if d.awaiting == Some(RunMode::Import) {
        app.request_dialog_cancel();
        return Task::none();
    }
    app.stop_dialog_preview();
    let cleanup = Task::batch([app.take_preview_dir(), app.take_staged_preview()]);
    app.library.import_dialog = None;
    cleanup
}

fn import_dialog_window_vanished(app: &mut Signex) -> Task<Message> {
    let importing = app
        .library
        .import_dialog
        .as_deref()
        .is_some_and(|d| d.awaiting == Some(RunMode::Import));
    if importing {
        return Task::none();
    }
    app.stop_dialog_preview();
    let cleanup = Task::batch([app.take_preview_dir(), app.take_staged_preview()]);
    app.library.import_dialog = None;
    cleanup
}

fn request_dialog_cancel(app: &mut Signex) {
    let Some(d) = app.library.import_dialog.as_deref_mut() else {
        return;
    };
    let now = d.cancel_pending || {
        d.cancel_pending = true;
        app.library
            .import
            .running
            .as_ref()
            .is_none_or(|run| !item_in_flight(run.progress.as_ref()))
    };
    if now && let Some(run) = &app.library.import.running {
        d.stop_requested = true;
        run.cancel.store(true, Ordering::Relaxed);
        log::info!("Library import: cancelling {}", run.output.display());
    }
}

fn stop_dialog_preview(app: &mut Signex) {
    let Some(d) = app.library.import_dialog.as_deref_mut() else {
        return;
    };
    if !d.awaiting.is_some_and(RunMode::is_preview) {
        return;
    }
    d.awaiting = None;
    if let Some(run) = &app.library.import.running
        && run.mode.is_preview()
    {
        run.cancel.store(true, Ordering::Relaxed);
        d.run_stopping = true;
    }
}

fn take_preview_dir(app: &mut Signex) -> Task<Message> {
    app.library
        .import_dialog
        .as_deref_mut()
        .and_then(|d| d.preview_dir.take())
        .map_or_else(Task::none, remove_preview_dir)
}

fn import_dialog_progress(
    app: &mut Signex,
    previous: Option<&ProgressEvent>,
    event: &ProgressEvent,
) {
    let Some(d) = app.library.import_dialog.as_deref_mut() else {
        return;
    };
    if d.awaiting.is_none() {
        return;
    }
    d.record_progress(event);
    if d.cancel_pending
        && ends_item(previous, event)
        && let Some(run) = &app.library.import.running
    {
        run.cancel.store(true, Ordering::Relaxed);
        log::info!("Library import: cancelling {}", run.output.display());
    }
}

fn import_dialog_mounted(app: &mut Signex, mounted: Mounted, required: Vec<RequiredLibrary>) {
    let facts = app
        .library
        .import_dialog
        .as_deref_mut()
        .and_then(|d| d.result.as_deref_mut())
        .and_then(|r| r.run.as_mut());
    if let Some(facts) = facts {
        facts.mounted = Some(mounted);
        facts.required = required;
    }
}

fn import_dialog_run_finished(
    app: &mut Signex,
    finished: &ImportFinished,
    mode: Option<RunMode>,
) -> bool {
    let Some(d) = app.library.import_dialog.as_deref_mut() else {
        return false;
    };
    // Whatever ended, the engine is free for the next run.
    d.run_stopping = false;
    d.other_run_active = false;
    if mode.is_none() || d.awaiting != mode {
        return false;
    }
    d.awaiting = None;
    d.cancel_pending = false;
    d.stop_requested = false;
    match (mode, &finished.result) {
        (Some(mode), Ok(outcome)) if mode.is_preview() => {
            d.preview = Some(PreviewState::Ready(Box::new(outcome.run.clone())));
            d.staged = outcome.staged.clone();
            d.preview_tab = Default::default();
        }
        (Some(mode), Err(failure)) if mode.is_preview() => {
            d.preview = Some(PreviewState::Failed(Box::new(RunProblem::of(failure))));
        }
        // Import refused the staged preview before moving it (the
        // folder changed, or it was cancelled first): back to step 2
        // with the preview, for another try.
        (Some(RunMode::Import), Err(failure)) if failure.preview_kept && d.staged.is_some() => {
            d.step = Step::Preview;
            d.move_problem = Some(failure.error.to_translatable());
        }
        (Some(mode), Ok(outcome)) => {
            // A staged preview was moved into place.
            d.staged = None;
            d.clear_drawn_preview();
            let output = d.location_path();
            d.show_result(ImportResult::of_run(mode, outcome, &output));
        }
        (None, Ok(_)) => {}
        (_, Err(failure)) => {
            // A staged preview the import did not keep is gone.
            if !failure.preview_kept {
                d.staged = None;
                d.clear_drawn_preview();
            }
            let folder = FolderAfter::of(failure);
            d.import_end = Some(match *failure.error {
                // Refused before the converter started: the folder,
                // which may hold the user's files, was not touched.
                ref error if failure.refused => ImportEnd::Refused {
                    reason: error.to_translatable(),
                },
                crate::library_import::ImportError::Cancelled => ImportEnd::Cancelled { folder },
                _ => {
                    let problem = RunProblem::of(failure);
                    ImportEnd::Failed {
                        reason: problem.reason,
                        folder,
                        stderr_tail: problem.stderr_tail,
                    }
                }
            });
        }
    }
    true
}
