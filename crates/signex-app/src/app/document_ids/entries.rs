//! Every document, with its metadata: the answer behind `list_documents`,
//! `document_info`, `find` and the `Document` operand.
//!
//! A document is listed when it is held in memory (a sheet engine, a board,
//! a symbol or footprint editor, a component row, a project) and when an open
//! project references its file without any of that. The second kind has no
//! engine and no tab; its id was read from the file head in the background
//! (`headers`). Only [`DocumentState`] is read; no window, tab order, focus
//! or selection. Which documents have a window of their own, and whether an
//! agent asks, comes in with the call ([`CallContext`]).

use std::borrow::Cow;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_commands::reply::{DocumentProject, DocumentRow};
use signex_i18n_ids::Translatable;
use signex_types::document_id::DocumentId;

use crate::app::core::call_context::CallContext;
use crate::app::core::save_refusal::{LibraryRefusal, SaveRefusal};
use crate::app::document::DocumentKey;
use crate::app::state::document_kinds::document_status;
use crate::app::state::scope::path_key_with;
use crate::app::state::{DocumentState, LoadedProject};
use crate::app::{Signex, TabKind};

/// What a document is: a schematic sheet, a board, a library symbol,
/// footprint or component row, or a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DocumentKind {
    /// A schematic sheet (`.snxsch`).
    Schematic,
    /// A board (`.snxpcb`).
    Pcb,
    /// A library symbol (`.snxsym`).
    Symbol,
    /// A library footprint (`.snxfpt`).
    Footprint,
    /// A project (`.snxprj`).
    Project,
    /// A component row of a library.
    Component,
    /// A `.snxblk` block diagram (mockup row 171), held by its slice.
    BlockDiagram,
}

impl DocumentKind {
    pub(crate) const ALL: [Self; 7] = [
        Self::Schematic,
        Self::Pcb,
        Self::Symbol,
        Self::Footprint,
        Self::Project,
        Self::Component,
        Self::BlockDiagram,
    ];

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Schematic => "schematic",
            Self::Pcb => "pcb",
            Self::Symbol => "symbol",
            Self::Footprint => "footprint",
            Self::Project => "project",
            Self::Component => "component",
            Self::BlockDiagram => "block_diagram",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }

    /// The kind of the document held under `key`.
    pub(crate) fn of_key(key: &DocumentKey) -> Self {
        match key {
            DocumentKey::Schematic(_) => Self::Schematic,
            DocumentKey::Pcb(_) => Self::Pcb,
            DocumentKey::Symbol(_) => Self::Symbol,
            DocumentKey::Footprint(_) => Self::Footprint,
            DocumentKey::BlockDiagram(_) => Self::BlockDiagram,
            DocumentKey::Project(_) => Self::Project,
            DocumentKey::Row(_) => Self::Component,
        }
    }
}

/// The project a document belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectRef {
    pub id: Option<DocumentId>,
    pub path: PathBuf,
    pub name: String,
}

/// One listed document.
#[derive(Debug, Clone)]
pub(crate) struct DocumentEntry {
    /// `None` for a referenced file whose head holds no id (or could not be
    /// read yet).
    pub id: Option<DocumentId>,
    pub kind: DocumentKind,
    /// The key it is held under; `None` while it is only referenced.
    pub key: Option<DocumentKey>,
    /// `None` for a document with no file (a component row).
    pub path: Option<PathBuf>,
    pub name: String,
    pub project: Option<ProjectRef>,
    pub loaded: bool,
    pub dirty: bool,
    pub read_only: bool,
    pub saving: bool,
    /// Shown in a window of its own. Informational: never a default target.
    pub open_in_window: bool,
    /// Why its save is refused, its library left out: see
    /// [`Self::save_refusal`].
    pub save_refused: Option<SaveRefusal>,
}

impl DocumentEntry {
    /// Why a save of it to its own place will be refused, when `library` is
    /// what its library says. The library comes first, as the save asks it.
    pub(crate) fn save_refusal(&self, library: Option<LibraryRefusal>) -> Option<SaveRefusal> {
        library
            .map(SaveRefusal::Library)
            .or_else(|| self.save_refused.clone())
    }

    /// `refusal` in words. The file is named, not its path.
    pub(crate) fn save_refusal_reason(&self, refusal: &SaveRefusal) -> Translatable {
        let file = self.path.as_deref().and_then(Path::file_name);
        let name = file.map_or(Cow::Borrowed(self.name.as_str()), OsStr::to_string_lossy);
        refusal.reason(&name)
    }

    /// The entry as a reply names it.
    pub(crate) fn row(&self) -> DocumentRow {
        DocumentRow {
            id: self.id.map(|id| id.to_string()),
            kind: self.kind.as_str(),
            path: self.path.as_ref().map(|p| p.display().to_string()),
            name: self.name.clone(),
            project: self.project.as_ref().map(|p| DocumentProject {
                id: p.id.map(|id| id.to_string()),
                path: p.path.display().to_string(),
                name: p.name.clone(),
            }),
            loaded: self.loaded,
            dirty: self.dirty,
            read_only: self.read_only,
            saving: self.saving,
            open_in_window: self.open_in_window,
        }
    }

    /// [`Self::row`] in an answer that has no reply type yet.
    pub(crate) fn to_json(&self) -> Value {
        json!(self.row())
    }

    /// The path of the loaded sheet this is, for `what`, or why it is none.
    pub(crate) fn sheet(&self, what: &str) -> Result<&Path, String> {
        match &self.key {
            Some(DocumentKey::Schematic(path)) => Ok(path),
            Some(_) => Err(format!(
                "{what} acts on a sheet, and {} is a {}",
                self.name,
                self.kind.as_str()
            )),
            None => Err(format!(
                "{} is referenced by a project but not loaded; open it first",
                self.name
            )),
        }
    }

    /// The folder file of the project the entry was named through, for
    /// `DocumentState::board_project`: the one resolution `check_drc` and
    /// `fix_drc` share (#4332).
    pub(crate) fn named_project(&self) -> Option<PathBuf> {
        self.project.as_ref().map(|named| named.path.clone())
    }
}

fn file_stem(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

impl Signex {
    /// [`DocumentState::document_entries`] for the request being served.
    pub(crate) fn document_entries(&self) -> Vec<DocumentEntry> {
        document_entries(self)
    }

    /// [`DocumentState::all_document_entries`] with the windows open now.
    pub(crate) fn all_document_entries(&self) -> Vec<DocumentEntry> {
        all_document_entries(self)
    }
}

fn document_entries(app: &Signex) -> Vec<DocumentEntry> {
    app.document_state.document_entries(&app.call_context(()))
}

fn all_document_entries(app: &Signex) -> Vec<DocumentEntry> {
    app.document_state
        .all_document_entries(&app.call_context(()).in_own_window)
}

impl DocumentState {
    /// The entry of the document held under `key`, listed with the id and
    /// kind the context reads (`held_document_id`, `DocumentKind::of_key`).
    /// A row has no path, so no status by path: its draft says whether it is
    /// unsaved.
    fn entry_of_held(
        &self,
        in_own_window: &[PathBuf],
        key: DocumentKey,
        path: Option<PathBuf>,
        name: String,
    ) -> DocumentEntry {
        let status = path.as_deref().and_then(|p| document_status(self, p));
        let open_in_window = path
            .as_deref()
            .is_some_and(|p| in_own_window.iter().any(|shown| shown == p));
        let loaded = !path
            .as_deref()
            .is_some_and(|p| self.document_ids.is_transient(p));
        let project = match (&key, path.as_deref()) {
            (DocumentKey::Project(_), _) | (_, None) => None,
            (_, Some(path)) => self.project_of(path).map(project_ref),
        };
        DocumentEntry {
            id: self.held_document_id(&key),
            kind: DocumentKind::of_key(&key),
            dirty: (status.as_ref()).map_or_else(|| self.is_held_dirty(&key), |s| s.is_unsaved),
            read_only: status.as_ref().is_some_and(|s| s.read_only.is_some()),
            saving: status.as_ref().is_some_and(|s| s.save.is_running),
            save_refused: status.and_then(|s| s.save_refused),
            key: Some(key),
            path,
            name,
            project,
            loaded,
            open_in_window,
        }
    }

    /// Every document: the ones held in memory, then the files open projects
    /// reference that are not. Ordered by kind, then path, so the answer
    /// does not depend on a map's iteration order.
    ///
    /// For an agent's request (#1924) only the documents of an open project:
    /// the queries and the `document` operand never see a loose sheet.
    pub(crate) fn document_entries<T>(&self, call: &CallContext<T>) -> Vec<DocumentEntry> {
        let mut entries = self.all_document_entries(&call.in_own_window);
        if call.project_documents_only {
            entries.retain(|entry| entry.project.is_some());
        }
        entries
    }

    /// [`Self::document_entries`] for every caller: the id repair reads all.
    pub(crate) fn all_document_entries(&self, in_own_window: &[PathBuf]) -> Vec<DocumentEntry> {
        let held = |key, path, name| self.entry_of_held(in_own_window, key, path, name);
        let mut entries = Vec::new();
        for path in self.engines.keys() {
            entries.push(held(
                DocumentKey::Schematic(path.clone()),
                Some(path.clone()),
                file_stem(path),
            ));
        }
        for (idx, tab) in self.tabs.iter().enumerate() {
            if matches!(tab.kind, TabKind::Pcb) && self.tab_board_engine(idx).is_some() {
                entries.push(held(
                    DocumentKey::Pcb(tab.path.clone()),
                    Some(tab.path.clone()),
                    tab.title.clone(),
                ));
            }
        }
        // A board parked by its closed dirty tab is still a loaded, dirty
        // document: it holds the unsaved edits (#2149).
        for path in self.parked_pcb_boards.keys() {
            entries.push(held(
                DocumentKey::Pcb(path.clone()),
                Some(path.clone()),
                file_stem(path),
            ));
        }
        for path in self.symbol_editors.keys() {
            entries.push(held(
                DocumentKey::Symbol(path.clone()),
                Some(path.clone()),
                file_stem(path),
            ));
        }
        for path in self.footprint_editors.keys() {
            entries.push(held(
                DocumentKey::Footprint(path.clone()),
                Some(path.clone()),
                file_stem(path),
            ));
        }
        for project in &self.projects {
            entries.push(held(
                DocumentKey::Project(project.id),
                Some(project.path.clone()),
                project.data.name.clone(),
            ));
        }
        for address in self.row_drafts.keys() {
            let name = self
                .tabs
                .iter()
                .find(|tab| {
                    DocumentKey::of(tab)
                        .is_some_and(|key| matches!(key, DocumentKey::Row(a) if a == *address))
                })
                .map_or_else(|| address.table.clone(), |tab| tab.title.clone());
            entries.push(held(DocumentKey::Row(address.clone()), None, name));
        }
        self.push_block_diagrams(&mut entries);
        self.push_referenced_files(&mut entries);
        entries.sort_by(|a, b| {
            (a.kind as u8, a.path.as_deref(), a.name.as_str()).cmp(&(
                b.kind as u8,
                b.path.as_deref(),
                b.name.as_str(),
            ))
        });
        entries
    }

    /// The open block diagrams, held under their [`DocumentKey`]. Its
    /// project is the open project whose folder holds it, not the one that
    /// lists it: a diagram is not listed in `.snxprj`.
    fn push_block_diagrams(&self, entries: &mut Vec<DocumentEntry>) {
        for (path, editor) in &self.block_diagrams.editors {
            let Some(status) = document_status(self, path) else {
                continue;
            };
            let project = self.project_of(path).map(project_ref);
            entries.push(DocumentEntry {
                id: Some(editor.diagram.id),
                kind: DocumentKind::BlockDiagram,
                key: Some(DocumentKey::BlockDiagram(path.clone())),
                name: file_stem(path),
                project,
                loaded: true,
                dirty: status.is_unsaved,
                read_only: status.read_only.is_some(),
                saving: status.save.is_running,
                open_in_window: false,
                save_refused: status.save_refused,
                path: Some(path.clone()),
            });
        }
    }

    /// A `.snxblk` at `path`, inside an open project's folder, that is not
    /// open: a command naming it opens it on demand
    /// (`block_diagram::on_demand`). Nothing is read here; a file that is not
    /// there fails that read. An absolute path with no `..` only.
    pub(crate) fn unopened_block_diagram(&self, path: &Path) -> Option<DocumentEntry> {
        let climbs = path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir));
        if !path.is_absolute() || climbs || !crate::app::block_diagram::is_block_diagram_path(path)
        {
            return None;
        }
        let project = crate::app::block_diagram::project_holding(self, path)?;
        Some(DocumentEntry {
            id: None,
            kind: DocumentKind::BlockDiagram,
            key: None,
            name: file_stem(path),
            project: Some(project_ref(project)),
            loaded: false,
            dirty: false,
            read_only: false,
            saving: false,
            open_in_window: false,
            save_refused: None,
            path: Some(path.to_path_buf()),
        })
    }

    /// The files an open project references that no loaded document covers,
    /// as entries with the id read from their head.
    fn push_referenced_files(&self, entries: &mut Vec<DocumentEntry>) {
        let mut taken: HashSet<DocumentId> = entries.iter().filter_map(|e| e.id).collect();
        for project in &self.projects {
            let known: HashSet<String> = entries
                .iter()
                .filter_map(|e| e.path.as_deref())
                .map(|p| path_key_with(p, project.case_fold))
                .collect();
            for (path, kind) in referenced_files(project) {
                if known.contains(&path_key_with(&path, project.case_fold)) {
                    continue;
                }
                // A head id another document already holds is not claimed
                // twice: it is listed without one until a copy is renamed.
                let id = self
                    .document_ids
                    .header(&path)
                    .flatten()
                    .filter(|id| taken.insert(*id));
                entries.push(DocumentEntry {
                    id,
                    kind,
                    key: None,
                    name: file_stem(&path),
                    project: Some(project_ref(project)),
                    loaded: false,
                    dirty: false,
                    read_only: false,
                    saving: self.document_saves.is_saving(&path),
                    open_in_window: false,
                    // A board that was not read again after a History restore
                    // keeps its tab, and its save is refused.
                    save_refused: document_status(self, &path).and_then(|s| s.save_refused),
                    path: Some(path),
                });
            }
        }
    }
}

fn project_ref(project: &LoadedProject) -> ProjectRef {
    ProjectRef {
        id: project.data.document_id,
        path: project.path.clone(),
        name: project.data.name.clone(),
    }
}

/// The files `project` names: its root sheet, its sheet list and its board,
/// resolved against the project folder.
pub(crate) fn referenced_files(project: &LoadedProject) -> Vec<(PathBuf, DocumentKind)> {
    let dir = project.dir();
    let data = &project.data;
    let sheets = data
        .schematic_root
        .iter()
        .chain(data.sheets.iter().map(|sheet| &sheet.filename));
    let mut files: Vec<(PathBuf, DocumentKind)> = Vec::new();
    for name in sheets {
        let path = dir.join(name);
        if !files.iter().any(|(held, _)| *held == path) {
            files.push((path, DocumentKind::Schematic));
        }
    }
    if let Some(pcb) = &data.pcb_file {
        files.push((dir.join(pcb), DocumentKind::Pcb));
    }
    files
}
