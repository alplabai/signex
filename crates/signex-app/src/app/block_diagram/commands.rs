//! `new_block_diagram` (mockup row 171, #2796) and the steps and saves of a
//! diagram a command names. Each answers with JSON naming what it made, or
//! is refused with the reason. The edits (`block_*`) are planned by the core
//! (`state/commands/block_diagram.rs`).

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::{Translatable, ids};
use signex_types::block_diagram::BlockDiagram;

use super::refusal::Refusal;
use super::state::BlockDiagramEditor;
use super::{BLOCK_DIAGRAM_EXTENSION, file_name};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::{Message, Signex};

/// What running one command did, and any follow-up task.
type Ran = (CommandOutcome, Task<Message>);

fn answered(result: Result<Value, Refusal>) -> Ran {
    let outcome = match result {
        Ok(value) => CommandOutcome::Answered(value),
        Err(refusal) => CommandOutcome::Disabled {
            reason: refusal.translatable(),
        },
    };
    (outcome, Task::none())
}

fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

impl Signex {
    /// The path of the open diagram the `document` operand names.
    pub(crate) fn named_block_diagram(&self, args: &CommandArgs) -> Result<PathBuf, Refusal> {
        named_block_diagram(self, args)
    }

    fn diagram_at(&self, path: &Path) -> Option<&BlockDiagram> {
        diagram_at(self, path)
    }

    /// Make an empty diagram in the active project's folder and open it,
    /// unsaved: [`Self::new_block_diagram_in`].
    pub(crate) fn new_block_diagram(&mut self, name: Option<&str>) -> Result<PathBuf, Refusal> {
        new_block_diagram_body(self, name)
    }

    /// Make an empty diagram named `name` in `project`'s folder and open it,
    /// unsaved. Without a name it takes the project's, or the next free
    /// `<project>-2`, `-3`… when a diagram is open, being read or found in
    /// the folder under that name (mockup row 171): a new diagram never
    /// takes an existing one's place. A name given is refused while a
    /// diagram is open under it. Nothing is written; its first save refuses
    /// to replace a file already there.
    pub(crate) fn new_block_diagram_in(
        &mut self,
        project: crate::app::ProjectId,
        name: Option<&str>,
    ) -> Result<PathBuf, Refusal> {
        new_block_diagram_in(self, project, name)
    }

    /// The first of `<stem>.snxblk`, `<stem>-2.snxblk`, `<stem>-3.snxblk`…
    /// in `project`'s folder that no diagram holds: none open, none being
    /// read, none the folder probe listed. Names compare in the project's
    /// letter case rules. Nothing here reads the disk.
    fn free_diagram_path(&self, project: &crate::app::state::LoadedProject, stem: &str) -> PathBuf {
        free_diagram_path(self, project, stem)
    }
}

fn named_block_diagram(app: &Signex, args: &CommandArgs) -> Result<PathBuf, Refusal> {
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return Err(Refusal::NoDocument);
    };
    let entry = app.resolve_document_target(target).ok();
    (app.document_state).diagram_named(target, entry.as_ref())
}

fn diagram_at<'app>(app: &'app Signex, path: &Path) -> Option<&'app BlockDiagram> {
    app.document_state
        .block_diagrams
        .editors
        .get(path)
        .map(|editor| &editor.diagram)
}

fn new_block_diagram_body(app: &mut Signex, name: Option<&str>) -> Result<PathBuf, Refusal> {
    let project = app
        .document_state
        .active_project
        .ok_or(Refusal::NoProject)?;
    app.new_block_diagram_in(project, name)
}

fn new_block_diagram_in(
    app: &mut Signex,
    project: crate::app::ProjectId,
    name: Option<&str>,
) -> Result<PathBuf, Refusal> {
    let project = (app.document_state)
        .project_by_id(project)
        .ok_or(Refusal::NoProject)?;
    let stem = name.map_or_else(|| project.data.name.clone(), |n| n.trim().to_string());
    if stem.is_empty() || stem.contains(['/', '\\']) || stem == "." || stem == ".." {
        return Err(Refusal::BadName { name: stem });
    }
    let path = match name {
        Some(_) => project
            .dir()
            .join(format!("{stem}.{BLOCK_DIAGRAM_EXTENSION}")),
        None => app.free_diagram_path(project, &stem),
    };
    let diagrams = &mut app.document_state.block_diagrams;
    if diagrams.editors.contains_key(&path) || diagrams.opening.contains(&path) {
        return Err(Refusal::AlreadyOpen {
            file: file_name(&path),
        });
    }
    let editor = BlockDiagramEditor::created(BlockDiagram::new());
    diagrams.editors.insert(path.clone(), editor);
    app.document_state.forget_file_records(&path);
    // Seen now, as a read diagram is: a copy opened later yields to it.
    app.document_state.note_block_diagram_seen(&path);
    super::view_of(&mut app.document_view.block_diagrams, &path);
    app.document_state.sync_block_diagram_dirty(&path);
    app.show_block_diagram_tab(&path);
    Ok(path)
}

fn free_diagram_path(
    app: &Signex,
    project: &crate::app::state::LoadedProject,
    stem: &str,
) -> PathBuf {
    use crate::app::state::scope::path_key_with;
    let fold = crate::app::state::project_case::fold_of(Some(project));
    let docs = &app.document_state;
    let taken: std::collections::HashSet<String> = (docs.block_diagrams.editors.keys())
        .chain(docs.block_diagrams.opening.iter())
        .chain(docs.project_fs.facts.diagrams_in(project.dir()).iter())
        .map(|path| path_key_with(path, fold))
        .collect();
    (1usize..)
        .map(|n| {
            let name = match n {
                1 => format!("{stem}.{BLOCK_DIAGRAM_EXTENSION}"),
                n => format!("{stem}-{n}.{BLOCK_DIAGRAM_EXTENSION}"),
            };
            project.dir().join(name)
        })
        .find(|path| !taken.contains(&path_key_with(path, fold)))
        .unwrap_or_else(|| {
            project
                .dir()
                .join(format!("{stem}.{BLOCK_DIAGRAM_EXTENSION}"))
        })
}

/// `new_block_diagram [name=]`.
pub(crate) fn new_block_diagram(app: &mut Signex, args: &CommandArgs) -> Ran {
    let made = app.new_block_diagram(text(args, "name")).map(|path| {
        let id = app.diagram_at(&path).map(|diagram| diagram.id.to_string());
        json!({ "id": id, "path": path.display().to_string(), "kind": "block_diagram" })
    });
    answered(made)
}

/// `undo` / `redo` with a `document` that names a diagram: one step of
/// that diagram's own history; a lease hook's refusal is the answer.
pub(crate) fn step_by_command(app: &mut Signex, path: &Path, undo: bool) -> Ran {
    match app.try_step_block_diagram(path, undo) {
        Ok(true) => return (CommandOutcome::Ran, Task::none()),
        Ok(false) => {}
        Err(refusal) => return answered(Err(refusal)),
    }
    let id = if undo {
        ids::BLOCK_DIAGRAM_NOTHING_TO_UNDO
    } else {
        ids::BLOCK_DIAGRAM_NOTHING_TO_REDO
    };
    let outcome = CommandOutcome::Disabled {
        reason: Translatable::new(id),
    };
    (outcome, Task::none())
}

/// `save_document` with a `document` that names a diagram: write it in a
/// task. The command runs once the write is started; the write's own
/// failure is a notice, as for a click on Save.
pub(crate) fn save_by_command(app: &mut Signex, path: &Path) -> Ran {
    match app.begin_block_diagram_save(path) {
        Ok(task) => (CommandOutcome::Ran, task),
        Err(refusal) => answered(Err(refusal)),
    }
}
