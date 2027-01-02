//! Routing the export part of BOM Studio: the popover, the three files it
//! writes and the opening of a `.snxbom`.
//!
//! A file is made when it is asked for, so it holds the tab of that moment,
//! and then waits for the person to name its place. It is written through
//! the export write (atomic, off the UI thread, refused while the project's
//! folder moves), which reports a failure in Messages. The time a snapshot
//! was taken is read here, from the clock port, and handed to the codec.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chrono::Utc;
use iced::Task;
use signex_i18n::ids;
use signex_types::bom_snapshot::{self, SNXBOM_EXTENSION, SnapshotProject};

use super::msg::{ExportEvent, ExportKind, Prepared};
use super::rows::sheet_of;
use super::settled;
use super::snapshot::{rfc3339, snapshot_of, tab_of, with_folder};
use super::state::Alternates;
use crate::app::bom_tab::msg::{BomStudioMsg, TabEvent};
use crate::app::page_tab::{page_title, project_display_name};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, TabInfo, TabKind};

/// The largest `.snxbom` Open reads; a snapshot is lines of text.
const MAX_SNAPSHOT_BYTES: u64 = 64 * 1024 * 1024;

fn message(event: ExportEvent) -> Message {
    Message::from(BomStudioMsg::Export(event))
}

/// Whether `event` would change what a snapshot tab shows from its build
/// (a variant, a quantity, an overage, a currency) or reach into a project
/// it does not have. A snapshot is data to read: these are refused.
pub(in crate::app::bom_tab) fn refused_on_snapshot(event: &TabEvent) -> bool {
    matches!(
        event,
        TabEvent::VariantMenuToggled
            | TabEvent::VariantPicked(_)
            | TabEvent::BuildQtyEdited(_)
            | TabEvent::OverageEdited(_)
            | TabEvent::CurrencyMenuToggled
            | TabEvent::CurrencyPicked(_)
            | TabEvent::CrossProbeRequested(_)
    )
}

impl Signex {
    /// Route one export message.
    pub(in crate::app::bom_tab) fn bom_export_event(
        &mut self,
        event: ExportEvent,
    ) -> Task<Message> {
        bom_export_event(self, event)
    }

    /// Close the popover, make the file of `kind` from the tab as it is now
    /// and ask where to save it.
    fn ask_for_export_place(&mut self, id: ProjectId, kind: ExportKind) -> Task<Message> {
        ask_for_export_place(self, id, kind)
    }

    /// The file of `kind` for `id`'s tab as it is now; Messages says why
    /// when it cannot be made.
    pub(super) fn prepare_export(&self, id: ProjectId, kind: ExportKind) -> Option<Prepared> {
        prepare_export(self, id, kind)
    }

    /// Write the prepared file to `path` through the export write.
    pub(super) fn write_prepared(
        &mut self,
        file: Prepared,
        path: crate::io_ports::SavePick,
    ) -> Task<Message> {
        write_prepared(self, file, path)
    }

    /// Ask for a `.snxbom` to open.
    fn pick_bom_snapshot(&mut self) -> Task<Message> {
        pick_bom_snapshot(self)
    }

    /// Open the `.snxbom` at `path` as a read-only tab: focus the tab the
    /// file is already open in, else read it off the UI thread.
    pub(crate) fn open_bom_snapshot_file(&mut self, path: PathBuf) -> Task<Message> {
        open_bom_snapshot_file(self, path)
    }

    /// Show the tab of the snapshot file at `path`, if one is open.
    fn focus_bom_snapshot_tab(&mut self, path: &Path) -> bool {
        focus_bom_snapshot_tab(self, path)
    }

    /// A file was read, or not: decode it and show it, or say in Messages
    /// which file and why not, and open nothing.
    fn show_read_snapshot(&mut self, path: PathBuf, text: Result<String, String>) {
        show_read_snapshot(self, path, text)
    }
}

fn bom_export_event(app: &mut Signex, event: ExportEvent) -> Task<Message> {
    match event {
        ExportEvent::MenuToggled { project_id } => {
            if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&project_id) {
                tab.menu = None;
                tab.export.is_open = !tab.export.is_open;
            }
            Task::none()
        }
        ExportEvent::AlternatesPicked {
            project_id,
            alternates,
        } => {
            if let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&project_id) {
                tab.export.alternates = alternates;
            }
            Task::none()
        }
        ExportEvent::FileRequested { project_id, kind } => {
            app.ask_for_export_place(project_id, kind)
        }
        ExportEvent::FilePicked {
            file,
            made_from,
            path,
        } => match path {
            Some(path) => settled::write_picked(app, file, made_from, path),
            None => Task::none(),
        },
        ExportEvent::SnapshotOpenRequested => app.pick_bom_snapshot(),
        ExportEvent::SnapshotPicked(path) => match path {
            Some(path) => app.open_bom_snapshot_file(path),
            None => Task::none(),
        },
        ExportEvent::SnapshotRead { path, text } => {
            app.show_read_snapshot(path, text);
            Task::none()
        }
    }
}

fn ask_for_export_place(app: &mut Signex, id: ProjectId, kind: ExportKind) -> Task<Message> {
    let Some(tab) = app.document_view.bom_studio_tabs.get_mut(&id) else {
        return Task::none();
    };
    tab.export.is_open = false;
    let Some(file) = app.prepare_export(id, kind) else {
        return Task::none();
    };
    let made_from = settled::MadeFrom::of(app, id, kind);
    let (title, filter, ext) = match kind {
        ExportKind::Csv => (ids::FILE_DIALOG_EXPORT_BOM, ids::FILE_FILTER_CSV_EXT, "csv"),
        ExportKind::Xlsx => (
            ids::FILE_DIALOG_EXPORT_BOM,
            ids::FILE_FILTER_XLSX_EXT,
            "xlsx",
        ),
        ExportKind::Snapshot => (
            ids::BOM_STUDIO_SNAPSHOT_SAVE_TITLE,
            ids::BOM_STUDIO_SNAPSHOT_FILTER,
            SNXBOM_EXTENSION,
        ),
    };
    let source = app.document_state.bom_source(id);
    let target = app.save_target(source.as_deref());
    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, title)
        .filter_in(i18n, filter, &[ext])
        .set_file_name(target.file_name("bom", "-bom", ext));
    Task::perform(
        async move { target.dialog(dialog).await.save_file().await },
        move |path| {
            message(ExportEvent::FilePicked {
                file: file.clone(),
                made_from: made_from.clone(),
                path,
            })
        },
    )
}

fn prepare_export(app: &Signex, id: ProjectId, kind: ExportKind) -> Option<Prepared> {
    let tab = app.document_view.bom_studio_tabs.get(&id)?;
    if kind == ExportKind::Snapshot && tab.snapshot.is_some() {
        return None;
    }
    let resolved = app.approved_book(id, tab);
    let writes_alternates =
        kind == ExportKind::Snapshot || tab.export.alternates != Alternates::PreferredOnly;
    if writes_alternates && resolved.unresolved > 0 {
        let count = u32::try_from(resolved.unresolved).unwrap_or(u32::MAX);
        crate::diagnostics::log_worded_warning(app.ui_state.i18n.message_plain(
            ids::BOM_STUDIO_EXPORT_UNRESOLVED,
            &[("count", signex_i18n::Arg::from(count))],
        ));
    }
    if kind == ExportKind::Snapshot {
        let project = app.document_state.project_by_id(id)?;
        let named = SnapshotProject {
            name: project_display_name(project),
            path: project.path.display().to_string(),
        };
        // The clock is read here, in update; the codec never reads it.
        let taken_at = rfc3339(app.ui_state.io.clock.now().with_timezone(&Utc));
        let snapshot = snapshot_of(tab, named, taken_at, &resolved.book)?;
        return Some(Prepared::Snapshot(Box::new(snapshot)));
    }
    let sheet = sheet_of(
        &app.ui_state.i18n,
        tab,
        tab.export.alternates,
        &resolved.book,
    )?;
    let made = match kind {
        ExportKind::Csv => sheet.csv(),
        _ => sheet.xlsx(),
    };
    match made {
        Ok(bytes) => Some(Prepared::Sheet(kind, Arc::new(bytes))),
        Err(why) => {
            crate::diagnostics::log_worded_warning(app.ui_state.i18n.message_plain(
                ids::BOM_STUDIO_EXPORT_NOT_MADE,
                &[("why", why.to_string().into())],
            ));
            None
        }
    }
}

fn write_prepared(
    app: &mut Signex,
    file: Prepared,
    path: crate::io_ports::SavePick,
) -> Task<Message> {
    match file {
        Prepared::Sheet(kind, bytes) => {
            let ext = if kind == ExportKind::Csv {
                "csv"
            } else {
                "xlsx"
            };
            let path = path.with_default_extension(ext);
            let log = format!("Wrote {}", path.display());
            app.write_export(path, bytes.to_vec(), "BOM", log, None, Vec::new())
        }
        Prepared::Snapshot(snapshot) => {
            let path = path.with_default_extension(SNXBOM_EXTENSION);
            let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
            let text = bom_snapshot::encode(&with_folder(*snapshot, &folder));
            let log = format!("Wrote {}", path.display());
            app.write_export(
                path,
                text.into_bytes(),
                "BOM snapshot",
                log,
                None,
                Vec::new(),
            )
        }
    }
}

fn pick_bom_snapshot(app: &mut Signex) -> Task<Message> {
    let target = app.save_target(None);
    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::BOM_STUDIO_SNAPSHOT_OPEN_TITLE)
        .filter_in(i18n, ids::BOM_STUDIO_SNAPSHOT_FILTER, &[SNXBOM_EXTENSION]);
    Task::perform(
        async move { target.dialog(dialog).await.pick_file().await },
        |path| message(ExportEvent::SnapshotPicked(path)),
    )
}

fn open_bom_snapshot_file(app: &mut Signex, path: PathBuf) -> Task<Message> {
    if app.focus_bom_snapshot_tab(&path) {
        return Task::none();
    }
    Task::perform(
        async move {
            let read = path.clone();
            let text = crate::io_ports::worker::run_job(move || read_snapshot(&read))
                .await
                .and_then(std::convert::identity);
            (path, text)
        },
        |(path, text)| message(ExportEvent::SnapshotRead { path, text }),
    )
}

fn focus_bom_snapshot_tab(app: &mut Signex, path: &Path) -> bool {
    let found = app.document_state.tabs.iter().position(|tab| {
        tab.kind.as_bom_studio().is_some_and(|id| {
            app.document_view
                .bom_studio_tabs
                .get(&id)
                .and_then(|state| state.snapshot.as_ref())
                .is_some_and(|meta| meta.file == path)
        })
    });
    let Some(at) = found else {
        return false;
    };
    if at != app.document_state.active_tab {
        app.park_active_schematic_session();
        app.document_state.active_tab = at;
        app.sync_active_tab();
    }
    true
}

fn show_read_snapshot(app: &mut Signex, path: PathBuf, text: Result<String, String>) {
    let decoded = text.and_then(|text| bom_snapshot::decode(&text).map_err(|e| e.to_string()));
    let snapshot = match decoded {
        Ok(snapshot) => snapshot,
        Err(why) => {
            crate::diagnostics::log_worded_warning(app.ui_state.i18n.message_plain(
                ids::BOM_STUDIO_SNAPSHOT_NOT_OPENED,
                &[
                    ("file", path.display().to_string().into()),
                    ("why", why.into()),
                ],
            ));
            return;
        }
    };
    if app.focus_bom_snapshot_tab(&path) {
        return;
    }
    let id = app.document_state.mint_project_id();
    // A state whose tab was closed is gone with it.
    let open: Vec<ProjectId> = app
        .document_state
        .tabs
        .iter()
        .filter_map(|tab| tab.kind.as_bom_studio())
        .collect();
    app.document_view
        .bom_studio_tabs
        .retain(|key, tab| tab.snapshot.is_none() || open.contains(key));
    app.document_view
        .bom_studio_tabs
        .insert(id, tab_of(&snapshot, path.clone()));
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    app.document_state.tabs.push(TabInfo {
        title: page_title(&app.ui_state.i18n, &name, ids::BOM_STUDIO_SNAPSHOT_PAGE),
        path,
        project_id: None,
        kind: TabKind::BomStudio(id),
    });
    app.park_active_schematic_session();
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.sync_active_tab();
}

/// Blocking: the text of the `.snxbom` at `path`, refused over
/// [`MAX_SNAPSHOT_BYTES`].
fn read_snapshot(path: &Path) -> Result<String, String> {
    read_snapshot_capped(path, MAX_SNAPSHOT_BYTES)
}

/// Blocking: the text of the regular file at `path`, at most `max` bytes:
/// the size is checked on the opened handle before anything is read, so an
/// oversize file is never loaded (#3620).
pub(super) fn read_snapshot_capped(path: &Path, max: u64) -> Result<String, String> {
    use crate::app::state::untrusted_file::UntrustedRead;
    let bytes = crate::io_ports::read_capped(path, max).map_err(|why| match why {
        UntrustedRead::TooLarge { .. } => format!("the file is larger than {max} bytes"),
        UntrustedRead::NotARegularFile => "it is not a regular file".to_string(),
        UntrustedRead::Io(error) => error.to_string(),
    })?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}
