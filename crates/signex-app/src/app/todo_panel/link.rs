//! A task's link (#3505, mockup row 225): the one object selected on a
//! sheet or the board of the project in view, kept as its document and
//! uuid; whether that object is still in the design; and the jump to it,
//! through the sheet open's reveal or the board's selection, as the
//! Annotations panel's placed notes go to theirs.

use std::path::Path;
use std::sync::Arc;

use iced::Task;
use signex_engine::pcb::BoardItemId;
use signex_i18n::{ids, t};
use signex_types::project::{TaskTarget, UnknownJson};
use signex_types::schematic::SelectedKind;
use uuid::Uuid;

use crate::app::handlers::canvas::{AfterOpen, SheetOpen};
use crate::app::sheet_in_view::engine_in_view;
use crate::app::state::child_sheet_path::reference_from;
use crate::app::{LoadedProject, Message, Signex, TabKind, path_key_with};

/// The file's name without its extension, for a link (`power_in`).
pub(super) fn document_name(document: &str) -> String {
    Path::new(document).file_stem().map_or_else(
        || document.to_string(),
        |s| s.to_string_lossy().into_owned(),
    )
}

/// Whether `listed` and `document`, both relative to the project's folder,
/// name one file: compared by path key under the project's volume rules
/// (`./` and `a/..` resolved, case folded where the volume ignores it), as
/// the rest of the project compares names (#3549 item 8).
fn same_document(project: &LoadedProject, listed: &str, document: &str) -> bool {
    let dir = project.dir();
    let key = |name: &str| path_key_with(&dir.join(name), project.case_fold);
    key(listed) == key(document)
}

/// The project's board name, when `document` names the board.
fn project_board<'a>(project: &'a LoadedProject, document: &str) -> Option<&'a str> {
    let board = project.data.pcb_file.as_deref().map(str::trim)?;
    same_document(project, board, document).then_some(board)
}

/// Whether `document` is the project's board.
pub(super) fn is_project_board(project: &LoadedProject, document: &str) -> bool {
    project_board(project, document).is_some()
}

/// The name the project's file lists for `document` (a listed sheet, its
/// root sheet or its board), relative to its folder. A link opens by this
/// name, never by its own text: `lnk/../x` through a symlink, or a case
/// variant, would name another file or a second tab.
fn project_lists<'a>(project: &'a LoadedProject, document: &str) -> Option<&'a str> {
    let data = &project.data;
    let named = |listed: &&'a str| same_document(project, listed, document);
    let sheets = data.sheets.iter().map(|sheet| sheet.filename.as_str());
    sheets
        .chain(data.schematic_root.as_deref())
        .find(named)
        .or_else(|| project_board(project, document))
}

impl Signex {
    /// What a new task links to: the one object selected on the sheet or
    /// board in the main window, when that document belongs to the project
    /// in view. A board links a part (a footprint) only.
    pub(super) fn todo_selection_target(&self) -> Option<TaskTarget> {
        let docs = &self.document_state;
        let tab = docs.tabs.get(docs.active_tab)?;
        let project = docs.document_project(&tab.path)?;
        if Some(project.id) != self.todo_project() {
            return None;
        }
        let (object, label) = match tab.kind {
            TabKind::Schematic => {
                let engine = docs.engines.get(&tab.path)?;
                let [item] = self.interaction_state.canvas.selected.as_slice() else {
                    return None;
                };
                let sheet = engine.document();
                let label = match item.kind {
                    SelectedKind::Symbol => sheet
                        .symbols
                        .iter()
                        .find(|s| s.uuid == item.uuid)
                        .map(|s| s.reference.clone()),
                    SelectedKind::Label => sheet
                        .labels
                        .iter()
                        .find(|l| l.uuid == item.uuid)
                        .map(|l| l.text.clone()),
                    _ => None,
                };
                (item.uuid, label)
            }
            TabKind::Pcb => {
                let board = docs.pcb_board(&tab.path)?;
                let selection = &self.interaction_state.pcb_selection;
                if selection.document() != Some(tab.path.as_path()) {
                    return None;
                }
                let items: Vec<_> = selection.selection().items().collect();
                let [pcb_geom::ItemRef::Footprint(uuid)] = items.as_slice() else {
                    return None;
                };
                let part = board.footprints.iter().find(|f| f.uuid == *uuid)?;
                (*uuid, Some(part.reference.clone()))
            }
            _ => return None,
        };
        Some(TaskTarget {
            document: reference_from(project.dir(), &tab.path, project.case_fold),
            object,
            label: label.filter(|label| !label.trim().is_empty()),
            unknown: UnknownJson::default(),
        })
    }

    /// Whether `target`'s object is gone from the design: the project no
    /// longer names its document, or the document is open and no longer
    /// holds it. A listed document that is not open is taken at its word.
    pub(super) fn is_todo_target_gone(&self, project: &LoadedProject, target: &TaskTarget) -> bool {
        let Some(listed) = project_lists(project, &target.document) else {
            return true;
        };
        let path = project.dir().join(listed);
        let docs = &self.document_state;
        if let Some(engine) = docs.engines.get(&path) {
            return engine.item_by_uuid(target.object).is_none();
        }
        docs.pcb_board(&path)
            .is_some_and(|board| BoardItemId::on_board(board, target.object).is_none())
    }

    /// Go to the object task `id` links to: its sheet opens with the object
    /// selected, or its board with the part selected and centred.
    pub(super) fn go_to_todo_target(&mut self, id: u64) -> Task<Message> {
        let Some(project) = self.todo_project() else {
            return Task::none();
        };
        let Some(project) = self.document_state.project_by_id(project) else {
            return Task::none();
        };
        let target = project
            .data
            .project_tasks()
            .ok()
            .and_then(|tasks| tasks.into_iter().find(|task| task.id == id))
            .and_then(|task| task.target);
        let Some(target) = target else {
            return Task::none();
        };
        // Only a document the project names is opened, and by the name it
        // lists: a crafted `.snxprj` cannot point a link at `../x`, an
        // absolute path or `lnk/../x` through a symlink.
        let Some(listed) = project_lists(project, &target.document) else {
            self.say_todo_target_gone(Path::new(&target.document));
            return Task::none();
        };
        let path = project.dir().join(listed);
        let on_board =
            is_project_board(project, listed) || self.document_state.pcb_board(&path).is_some();
        if !on_board {
            let open = SheetOpen {
                refuse_missing: true,
                ..SheetOpen::plain()
            };
            let then = AfterOpen::RevealObject {
                object: target.object,
            };
            return self.open_sheet(path, open.then(then));
        }
        if self.document_state.has_pcb_tab(&path) {
            self.activate_tab_for_path(&path);
            self.show_todo_board_object(&path, target.object);
            return Task::none();
        }
        let task = match self.open_path_reported(path.clone()) {
            Ok(task) => task,
            // The open said why in Messages.
            Err(_) => return Task::none(),
        };
        self.ui_state.todo.pending_board = Some((path, target.object));
        task
    }

    /// The waiting board link, once its board is the one in view; dropped
    /// when its board is no longer being opened (the open failed).
    pub(super) fn show_pending_todo_board(&mut self) {
        let Some((path, object)) = self.ui_state.todo.pending_board.clone() else {
            return;
        };
        let in_view = self.active_tab_path().as_deref() == Some(path.as_path())
            && self.active_pcb().is_some();
        if in_view {
            self.ui_state.todo.pending_board = None;
            self.show_todo_board_object(&path, object);
        } else if !self.document_state.pending_opens.contains(&path) {
            self.ui_state.todo.pending_board = None;
        }
    }

    /// Select the part `object` on the board in view and centre on it; one
    /// no longer on the board is said in Messages.
    fn show_todo_board_object(&mut self, path: &Path, object: Uuid) {
        let at = self
            .active_pcb()
            .and_then(|board| board.footprints.iter().find(|f| f.uuid == object))
            .map(|part| part.position);
        let Some(at) = at else {
            self.say_todo_target_gone(path);
            return;
        };
        self.select_pcb_items(&[pcb_geom::ItemRef::Footprint(object)]);
        let canvas = &mut self.interaction_state.pcb_canvas;
        // A queued fit would land afterwards and undo the centring.
        canvas.pending_fit.set(None);
        canvas.center_on_world(at.x as f32, at.y as f32);
        canvas.clear_bg_cache();
        canvas.clear_content_cache();
    }

    /// The sheet a To-Do link opened is in view: select its object there.
    pub(crate) fn reveal_todo_object(&mut self, path: &Path, object: Uuid) -> Task<Message> {
        let item = engine_in_view(self).and_then(|engine| engine.item_by_uuid(object));
        if item.is_none() {
            self.say_todo_target_gone(path);
            return Task::none();
        }
        self.reveal_item_on_active_sheet(path, item)
    }

    fn say_todo_target_gone(&self, path: &Path) {
        let i18n = Arc::clone(&self.ui_state.i18n);
        let file = path
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let line = t!(i18n, ids::PANELS_TODO_TARGET_NOT_FOUND, "document" => file.as_str());
        crate::diagnostics::log_info(line.into_string());
    }
}
