//! Opening a stock symbol or footprint edits a copy (#813): the handlers of
//! the Copy to Library dialog and of the copy it starts.
//!
//! `update` only decides and records; the copy itself (reading the stock
//! file, creating a library, writing files, committing) is a
//! [`StockCopyJob`] on a blocking worker.

use std::path::{Path, PathBuf};

use signex_commands::admission::Subject;

use super::*;
use crate::app::state::ErrorNotice;
use crate::library::mount::{MountIntent, MountRequest, spawn_pending_mounts};
use crate::library::refresh::{RefreshFollowUp, refresh_task};
use crate::library::stock_copy::job::{OlderCopy, StockCopyJob, StockCopyOutcome, StockSource};
use crate::library::stock_copy::{CopyTarget, StockCopyMsg, StockCopyState, StockPrimitiveKind};

impl Signex {
    /// A stock primitive was asked for. With a usable remembered library
    /// the copy (or the copy already there) opens at once; otherwise the
    /// dialog asks which library.
    pub(crate) fn request_stock_copy(
        &mut self,
        path: PathBuf,
        kind: StockPrimitiveKind,
        asked_by: &Subject,
    ) -> Task<Message> {
        request_stock_copy(self, path, kind, asked_by)
    }

    pub(super) fn handle_stock_copy(&mut self, msg: StockCopyMsg) -> Task<Message> {
        handle_stock_copy(self, msg)
    }

    fn handle_stock_copy_target_picked(&mut self, root: PathBuf) -> Task<Message> {
        handle_stock_copy_target_picked(self, root)
    }

    /// Close the dialog and copy the file it asked about into `target`.
    fn start_dialog_copy(&mut self, target: CopyTarget) -> Task<Message> {
        start_dialog_copy(self, target)
    }

    /// Copy Again: a fresh copy of the stock primitive the copy at
    /// `copy_path` was made from, into the library that holds it.
    fn copy_again(&mut self, copy_path: PathBuf) -> Task<Message> {
        copy_again(self, copy_path)
    }

    fn start_stock_copy(
        &mut self,
        key: PathBuf,
        source: StockSource,
        kind: StockPrimitiveKind,
        target: CopyTarget,
        copy_again: bool,
    ) -> Task<Message> {
        start_stock_copy(self, key, source, kind, target, copy_again)
    }

    fn finish_stock_copy(&mut self, outcome: StockCopyOutcome) -> Task<Message> {
        finish_stock_copy(self, outcome)
    }
}

fn request_stock_copy(
    app: &mut Signex,
    path: PathBuf,
    kind: StockPrimitiveKind,
    asked_by: &Subject,
) -> Task<Message> {
    if app.library.stock_copies_in_flight.contains_key(&path) {
        return Task::none();
    }
    if let Some(open) = &app.library.stock_copy {
        // One question at a time: the second request is refused, not
        // dropped silently.
        if open.source != path {
            crate::diagnostics::log_warning(format!(
                "Finish the Copy to Library dialog for {} before opening {}.",
                open.label,
                app.library
                    .stock_primitive_label(&path, kind, app.identity_fold_for(&path))
            ));
        }
        return Task::none();
    }
    if let Some(target) = app.library.usable_stock_copy_target() {
        let target = target.to_path_buf();
        let in_flight = &mut app.library.stock_copies_in_flight;
        in_flight.insert(path.clone(), asked_by.clone());
        return app.start_stock_copy(
            path.clone(),
            StockSource::File(path),
            kind,
            CopyTarget::Existing(target),
            false,
        );
    }
    let label = app
        .library
        .stock_primitive_label(&path, kind, app.identity_fold_for(&path));
    // The preselect is fixed now, so a copy finishing while the dialog
    // is open cannot move the radio (mockup row 134).
    let selected = app
        .library
        .stock_copy_choice(None)
        .map(|(root, _)| root.to_path_buf());
    app.library.stock_copy = Some(StockCopyState {
        source: path,
        kind,
        label,
        previous_unavailable: app.library.stock_copy_target.clone(),
        error: None,
        selected,
    });
    Task::none()
}

fn handle_stock_copy(app: &mut Signex, msg: StockCopyMsg) -> Task<Message> {
    match msg {
        // Selecting only moves the radio; the copy waits for the
        // footer's Copy to <library> (mockup row 134).
        StockCopyMsg::TargetSelected(root) => {
            if let Some(state) = app.library.stock_copy.as_mut() {
                state.selected = Some(root);
            }
            Task::none()
        }
        StockCopyMsg::TargetPicked(root) => app.handle_stock_copy_target_picked(root),
        StockCopyMsg::NewLibraryRequested => {
            new_library_dialog(app.ui_state.io.picker.clone(), &app.ui_state.i18n)
        }
        StockCopyMsg::NewLibraryPathChosen(Some(path)) => {
            let path =
                crate::app::handlers::document_files::with_primitive_extension(path, "snxlib");
            app.start_dialog_copy(CopyTarget::New(path))
        }
        StockCopyMsg::NewLibraryPathChosen(None) => Task::none(),
        StockCopyMsg::Cancelled => {
            app.library.stock_copy = None;
            Task::none()
        }
        StockCopyMsg::CopyAgainRequested(copy_path) => app.copy_again(copy_path),
        StockCopyMsg::CopyFinished(outcome) => app.finish_stock_copy(outcome),
    }
}

fn handle_stock_copy_target_picked(app: &mut Signex, root: PathBuf) -> Task<Message> {
    if !app.library.can_receive_stock_copy(&root) {
        let reason = signex_i18n::t!(
            &app.ui_state.i18n,
            signex_i18n::ids::LIBRARY_STOCK_COPY_NOT_WRITABLE,
            "path" => root.display().to_string()
        )
        .into_string();
        if let Some(state) = app.library.stock_copy.as_mut() {
            state.error = Some(reason);
        }
        return Task::none();
    }
    app.start_dialog_copy(CopyTarget::Existing(root))
}

fn start_dialog_copy(app: &mut Signex, target: CopyTarget) -> Task<Message> {
    let Some(state) = app.library.stock_copy.take() else {
        return Task::none();
    };
    app.start_stock_copy(
        state.source.clone(),
        StockSource::File(state.source),
        state.kind,
        target,
        false,
    )
}

fn copy_again(app: &mut Signex, copy_path: PathBuf) -> Task<Message> {
    let Some(kind) = StockPrimitiveKind::of_path(&copy_path) else {
        return Task::none();
    };
    let copied_from = match kind {
        StockPrimitiveKind::Symbol => app
            .document_state
            .symbol_editors
            .get(&copy_path)
            .and_then(|editor| editor.draft.file.copied_from),
        StockPrimitiveKind::Footprint => app
            .document_state
            .footprint_editors
            .get(&copy_path)
            .and_then(|editor| editor.draft.file.copied_from),
    };
    let stock_dir = app
        .library
        .stock_library_root
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf);
    let library = app
        .library
        .containing_library_with(&copy_path, app.identity_fold_for(&copy_path))
        .map(|lib| lib.root.clone());
    let (Some(uuid), Some(stock_dir), Some(library)) = (copied_from, stock_dir, library) else {
        crate::diagnostics::log_warning(
            "Copy Again needs the stock library and the library holding this copy to be open.",
        );
        return Task::none();
    };
    if app.library.stock_copies_in_flight.contains_key(&copy_path) {
        return Task::none();
    }
    app.start_stock_copy(
        copy_path,
        StockSource::ByUuid { stock_dir, uuid },
        kind,
        CopyTarget::Existing(library),
        true,
    )
}

fn start_stock_copy(
    app: &mut Signex,
    key: PathBuf,
    source: StockSource,
    kind: StockPrimitiveKind,
    target: CopyTarget,
    copy_again: bool,
) -> Task<Message> {
    // Set already when the open that wants the copy came from someone else
    // than who runs now (`request_stock_copy`).
    let running = app.command_subject();
    let in_flight = &mut app.library.stock_copies_in_flight;
    let asked_by = in_flight.entry(key.clone()).or_insert(running).clone();
    let source_library_dir = source_library_dir(app, &source);
    let library = match &target {
        CopyTarget::Existing(path) | CopyTarget::New(path) => path.clone(),
    };
    let permit = match app.admit_library_write(&library, asked_by) {
        Ok(permit) => permit,
        Err(error) => {
            app.library.stock_copies_in_flight.remove(&key);
            show_copy_failure(app, &key, &library, &error);
            return Task::none();
        }
    };
    let claim = permit.claim;
    let job = StockCopyJob {
        key: key.clone(),
        source,
        kind,
        source_library_dir,
        target,
        copy_again,
        new_library_defaults: app.library.new_library_defaults.clone(),
        global_prefs: crate::panels::components_panel::global_prefs::prefs_path(),
        library_fold: app.listed_path_fold(&library),
        now: chrono::Utc::now(),
    };
    let failed = StockCopyOutcome {
        source: key,
        library,
        created_library: false,
        reused: false,
        older_copy: None,
        result: Err("the copy worker stopped before it finished".to_string()),
        registered_global: None,
    };
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                crate::persist::hold_claimed(claim.as_ref(), || job.run())
            })
            .await
            .unwrap_or(failed)
        },
        |outcome| {
            Message::Library(LibraryMessage::StockCopy(StockCopyMsg::CopyFinished(
                outcome,
            )))
        },
    )
}

fn finish_stock_copy(app: &mut Signex, outcome: StockCopyOutcome) -> Task<Message> {
    let in_flight = &mut app.library.stock_copies_in_flight;
    let asked_by = in_flight.remove(&outcome.source);
    let asked_by = asked_by.unwrap_or_else(|| app.command_subject());
    let mut tasks = Vec::new();
    // A library this copy created is recorded as global so it is
    // mounted again at the next start, whether or not the copy worked.
    // Merge rather than replace: the user may have added a global
    // library from the Components panel while the worker ran (#1758).
    match outcome.registered_global {
        Some(Ok(())) => {
            let fold = app.listed_path_fold(&outcome.library);
            crate::panels::components_panel::global_prefs::merge_path(
                &mut app.library.global_libraries,
                outcome.library.clone(),
                fold,
            );
        }
        Some(Err(reason)) => {
            app.report_global_libraries_save_failure("register the new library", &reason)
        }
        None => {}
    }
    if outcome.created_library
        && app
            .library
            .request_mount(&outcome.library, MountIntent::Silent)
            == MountRequest::Spawn
    {
        tasks.push(spawn_pending_mounts(vec![outcome.library.clone()]));
    }
    let copy_path = match outcome.result {
        Ok(path) => path,
        Err(reason) => {
            let error = anyhow::Error::msg(reason);
            show_copy_failure(app, &outcome.source, &outcome.library, &error);
            return Task::batch(tasks);
        }
    };
    if outcome.reused {
        crate::diagnostics::log_info(format!(
            "Opened your existing copy {}. Use Copy Again in its editor for a fresh one.",
            copy_path.display()
        ));
    }
    if let Some(older) = &outcome.older_copy {
        // Kept whole: the line names two paths, past a log record's cut.
        crate::diagnostics::log_worded_info(older_copy_line(older, &copy_path));
    }
    if app.library.stock_copy_target.as_deref() != Some(outcome.library.as_path()) {
        app.library.stock_copy_target = Some(outcome.library.clone());
        let remembered = outcome.library.clone();
        tasks.push(crate::fonts::background_pref_write(
            "stock_copy_library",
            move || crate::fonts::write_stock_copy_target_pref(&remembered),
        ));
    }
    if !outcome.created_library && !outcome.reused {
        tasks.push(refresh_task(
            &mut app.library,
            &outcome.library,
            RefreshFollowUp::Nothing,
        ));
    }
    tasks.push(app.handle_open_primitive_from(copy_path, false, &asked_by));
    Task::batch(tasks)
}

/// The Messages line for a new copy made because the library's copy was
/// older than the stock footprint (#4249); the old copy is left as it is.
fn older_copy_line(older: &OlderCopy, new_copy: &Path) -> String {
    format!(
        "Your copy {} is at version {}, older than the stock footprint ({}). Made a new copy, {}; the old copy is left as it is.",
        older.path.display(),
        older.version,
        older.stock_version,
        new_copy.display()
    )
}

fn source_library_dir(app: &Signex, source: &StockSource) -> PathBuf {
    match source {
        StockSource::File(path) => app
            .library
            .library_dir_of(path, app.identity_fold_for(path))
            .or_else(|| path.parent().and_then(Path::parent).map(Path::to_path_buf))
            .unwrap_or_default(),
        StockSource::ByUuid { stock_dir, .. } => stock_dir.clone(),
    }
}

/// Say that `source` was not copied into `library`. An unbound project
/// folder raises the card with its way out.
fn show_copy_failure(app: &mut Signex, source: &Path, library: &Path, error: &anyhow::Error) {
    if crate::app::handlers::document_files::UnboundSave::find(error).is_some() {
        app.report_save_failure("Failed to copy a stock primitive", error);
        return;
    }
    crate::diagnostics::log_error("Failed to copy a stock primitive", error);
    let noun = StockPrimitiveKind::of_path(source).map_or("primitive", StockPrimitiveKind::noun);
    app.document_view.error_notice = Some(ErrorNotice::open(
        signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_STOCK_COPY_FAILED)
            .arg("kind", noun)
            .arg("library", library.display().to_string())
            .arg("error", format!("{error:#}")),
    ));
}

/// The save dialog that names the library to create.
fn new_library_dialog(picker: crate::io_ports::Picker, i18n: &signex_i18n::I18n) -> Task<Message> {
    use signex_i18n::ids;
    let dialog = picker
        .dialog()
        .title_in(i18n, ids::FILE_DIALOG_NEW_LIBRARY)
        .filter_in(i18n, ids::FILE_FILTER_LIBRARY, &["snxlib"]);
    Task::perform(
        async move {
            dialog
                .set_file_name("MyLibrary.snxlib")
                .save_file()
                .await
                .map(crate::io_ports::SavePick::into_path)
        },
        |picked| {
            Message::Library(LibraryMessage::StockCopy(
                StockCopyMsg::NewLibraryPathChosen(picked),
            ))
        },
    )
}
