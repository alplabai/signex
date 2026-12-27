//! `list_documents` and `document_info`: which documents exist and what
//! each is.

use serde_json::{Value, json};
use signex_commands::reply::{DocumentList, DocumentRow, reply_data};

use super::{Answer, bool_operand, text_operand};
use crate::app::Signex;
use crate::app::command::{CommandArgs, OperandValue};
use crate::app::document::{DocumentKey, UndoTarget};
use crate::app::document_ids::{DocumentEntry, DocumentKind};
use crate::app::state::LoadedProject;
use signex_types::lexical_path::resolve_declared;

/// Which documents a listing keeps: every filter given must hold.
pub(super) struct DocumentFilter {
    kind: Option<DocumentKind>,
    project: Option<String>,
    name: Option<String>,
    dirty: Option<bool>,
}

impl DocumentFilter {
    /// The filters in `args`; a `kind` that is no document kind is refused.
    pub(super) fn from_args(args: &CommandArgs) -> Result<Self, String> {
        let kind = match text_operand(args, "kind") {
            None => None,
            Some(text) => Some(DocumentKind::parse(text).ok_or_else(|| {
                let kinds: Vec<&str> = DocumentKind::ALL.iter().map(|k| k.as_str()).collect();
                format!("`{text}` is not a document kind ({})", kinds.join(", "))
            })?),
        };
        Ok(Self {
            kind,
            project: text_operand(args, "project").map(str::to_lowercase),
            name: text_operand(args, "name").map(str::to_lowercase),
            dirty: bool_operand(args, "dirty"),
        })
    }

    pub(super) fn matches(&self, entry: &DocumentEntry) -> bool {
        self.kind.is_none_or(|kind| entry.kind == kind)
            && self.dirty.is_none_or(|dirty| entry.dirty == dirty)
            && self
                .name
                .as_ref()
                .is_none_or(|name| entry.name.to_lowercase().contains(name))
            && self.project.as_ref().is_none_or(|wanted| {
                entry.project.as_ref().is_some_and(|project| {
                    project.name.to_lowercase() == *wanted
                        || project.path.display().to_string().to_lowercase() == *wanted
                        || project.id.is_some_and(|id| id.to_string() == *wanted)
                })
            })
    }
}

impl Signex {
    pub(super) fn list_documents(&self, args: &CommandArgs) -> Answer {
        list_documents(self, args)
    }

    /// The document the required `document` operand names.
    pub(super) fn document_operand(&self, args: &CommandArgs) -> Result<DocumentEntry, String> {
        document_operand(self, args)
    }

    pub(super) fn document_info(&self, args: &CommandArgs) -> Answer {
        document_info(self, args)
    }

    /// What is particular to the kind: a sheet's placements and page, a
    /// project's sheets and net classes, and whether Undo / Redo have a step.
    fn document_details(&self, entry: &DocumentEntry, args: &CommandArgs) -> Value {
        document_details(self, entry, args)
    }

    /// How a board in view is turned on screen (#2316): the main window's
    /// canvas while it shows the board, else an undocked window's; `null`
    /// while no window shows it (and so always in a headless run).
    fn board_view_details(&self, entry: &DocumentEntry) -> Value {
        board_view_details(self, entry)
    }

    fn sheet_details(&self, entry: &DocumentEntry) -> Value {
        sheet_details(self, entry)
    }

    fn project_details(&self, id: crate::app::state::ProjectId, args: &CommandArgs) -> Value {
        project_details(self, id, args)
    }
}

fn list_documents(app: &Signex, args: &CommandArgs) -> Answer {
    let filter = DocumentFilter::from_args(args)?;
    let documents: Vec<DocumentRow> = app
        .document_entries()
        .iter()
        .filter(|entry| filter.matches(entry))
        .map(DocumentEntry::row)
        .collect();
    reply_data(&DocumentList {
        count: documents.len(),
        documents,
    })
}

fn document_operand(app: &Signex, args: &CommandArgs) -> Result<DocumentEntry, String> {
    match args.operand("document") {
        Some(OperandValue::Document(target)) => app.resolve_document_target(target),
        _ => Err("`document` is needed".to_string()),
    }
}

fn document_info(app: &Signex, args: &CommandArgs) -> Answer {
    let entry = app.document_operand(args)?;
    let mut info = entry.to_json();
    // The same revision `read_document` reports; `null` for a document
    // with none (#2959).
    info["revision"] = json!(app.document_revision(&entry));
    let details = app.document_details(&entry, args);
    if let (Value::Object(map), Value::Object(extra)) = (&mut info, details) {
        map.extend(extra);
    }
    Ok(info)
}

fn document_details(app: &Signex, entry: &DocumentEntry, args: &CommandArgs) -> Value {
    let history = entry.key.as_ref().map(|key| {
        let (undo, redo) = app.undo_availability(&UndoTarget::Document(key.clone()));
        json!({ "can_undo": undo, "can_redo": redo })
    });
    let mut details = json!({ "history": history });
    let kind_details = match (&entry.key, entry.kind) {
        (Some(DocumentKey::Project(id)), _) => app.project_details(*id, args),
        (_, DocumentKind::Schematic) => app.sheet_details(entry),
        (_, DocumentKind::Pcb) => app.board_view_details(entry),
        _ => Value::Null,
    };
    if let (Value::Object(map), Value::Object(extra)) = (&mut details, kind_details) {
        map.extend(extra);
    }
    // What saving a project writes besides its file (the libraries it has
    // pending), so a client that confines writes can check them (#1924).
    if let (Value::Object(map), DocumentKind::Project, Some(path)) =
        (&mut details, entry.kind, entry.path.as_deref())
    {
        let writes: Vec<String> = app
            .save_side_writes(path, false)
            .iter()
            .map(|file| file.display().to_string())
            .collect();
        map.insert("save_writes".into(), json!(writes));
    }
    details
}

fn board_view_details(app: &Signex, entry: &DocumentEntry) -> Value {
    let Some(path) = entry.path.as_deref() else {
        return Value::Null;
    };
    json!({ "view_rotation_deg": app.board_view_angle(path) })
}

fn sheet_details(app: &Signex, entry: &DocumentEntry) -> Value {
    let placements = app.placements_of(entry);
    let page = entry
        .path
        .as_deref()
        .and_then(|path| app.document_state.engines.get(path))
        .map(|engine| engine.document().root_sheet_page.clone());
    json!({ "placements": placements, "sheet_number": page })
}

fn project_details(app: &Signex, id: crate::app::state::ProjectId, args: &CommandArgs) -> Value {
    let Some(project) = app.document_state.project_by_id(id) else {
        return Value::Null;
    };
    let sheets: Vec<Value> = app
            .document_entries()
            .iter()
            .filter(|e| e.kind == DocumentKind::Schematic)
            .filter(|e| e.project.as_ref().is_some_and(|p| p.path == project.path))
            .map(|e| json!({ "id": e.id.map(|id| id.to_string()), "name": e.name, "path": e.path.as_ref().map(|p| p.display().to_string()), "loaded": e.loaded }))
            .collect();
    let classes: Vec<&str> = project
        .data
        .net_classes
        .iter()
        .map(|class| class.name.as_str())
        .collect();
    let mut details = json!({ "sheets": sheets, "net_classes": classes });
    // The libraries the project declares, loaded or not (#4054); left out
    // for a project outside the request's scope.
    if app.project_libraries_in_scope(project, args) {
        details["libraries"] = json!(declared_libraries(app, project));
    }
    details
}

/// The libraries `project` declares in its file, in its order, each with
/// whether it is open now. A `path` is the full file path (a relative one
/// read from the project folder), so an attached run's scrub can judge it.
fn declared_libraries(app: &Signex, project: &LoadedProject) -> Vec<Value> {
    project
        .data
        .libraries
        .iter()
        .map(|entry| {
            let open = app.declared_library(project, entry);
            let name = open.map_or_else(
                || {
                    entry.path.file_stem().map_or_else(
                        || entry.path.display().to_string(),
                        |stem| stem.to_string_lossy().into_owned(),
                    )
                },
                |library| library.display_name.clone(),
            );
            json!({
                "name": name,
                "id": open.map(|library| library.library_id.to_string()),
                "path": resolve_declared(project.dir(), &entry.path)
                    .display()
                    .to_string(),
                "scope": entry.kind,
                "loaded": open.is_some(),
            })
        })
        .collect()
}
