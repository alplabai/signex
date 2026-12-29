//! The `project_*` catalog commands (#1689-#1693): the agent and CLI surface
//! of the Project tab's sections. `project_settings` answers every section as
//! JSON; each edit runs the same commit path as the tab's control (one step
//! of the project's General history) and answers with its section. The
//! project is named by `document` (the `.snxprj` or any of its documents).
//! Shapes: `docs/PROJECT_TAB.md`, "Commands".

use std::path::PathBuf;

use iced::Task;
use serde_json::{Value, json};
use signex_engine::ProjectSectionCommand;
use signex_types::designator::NumberingScheme;
use signex_types::project::{AnnotateUndo, LibraryEntryKind, ListMove};

use super::erc_annotation::ErcSource;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

pub(in crate::app::project_tab) type Ran = (CommandOutcome, Task<Message>);

pub(in crate::app::project_tab) fn refused(reason: impl Into<String>) -> Ran {
    (CommandOutcome::disabled(reason), Task::none())
}

fn text<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text.as_str()),
        _ => None,
    }
}

fn direction(args: &CommandArgs) -> Result<ListMove, String> {
    text(args, "direction")
        .and_then(ListMove::parse)
        .ok_or_else(|| "`direction` is up or down".to_string())
}

/// The section a command's answer carries.
#[derive(Clone, Copy)]
enum Section {
    Sheets,
    Variants,
    Libraries,
    Annotation,
    VersionControl,
}

/// Apply `command` to the project `args` names and answer with `section`.
fn edit(
    app: &mut Signex,
    args: &CommandArgs,
    command: ProjectSectionCommand,
    section: Section,
) -> Ran {
    let id = match app.rules_project_named(args) {
        Ok(id) => id,
        Err(reason) => return refused(reason),
    };
    // A held project is a refusal, not an edit that changed nothing (#3743).
    if let Some(reason) = app.refuse_if_project_leased(id, crate::extension::EditKind::Edit) {
        return refused(reason);
    }
    if let ProjectSectionCommand::SetVersionControl { on } = command
        && let Some(reason) = app.version_control_refusal(id, on)
    {
        return refused(reason);
    }
    match app.apply_project_section(id, &command) {
        Ok(changed) => {
            let mut answer = app.project_section_json(id, section);
            if let Value::Object(map) = &mut answer {
                map.insert("changed".into(), json!(changed));
            }
            (CommandOutcome::Answered(answer), Task::none())
        }
        Err(problem) => refused(problem.to_string()),
    }
}

/// Apply a Variant Manager part edit (#3038) to the project `args` names
/// and answer with the Variants section.
pub(in crate::app::project_tab) fn variants_edit(
    app: &mut Signex,
    args: &CommandArgs,
    command: ProjectSectionCommand,
) -> Ran {
    edit(app, args, command, Section::Variants)
}

/// The Variants section of `id` for an edit that changes nothing.
pub(in crate::app::project_tab) fn variants_unchanged(app: &Signex, id: ProjectId) -> Ran {
    let mut answer = app.project_section_json(id, Section::Variants);
    if let Value::Object(map) = &mut answer {
        map.insert("changed".into(), json!(false));
    }
    (CommandOutcome::Answered(answer), Task::none())
}

/// `project_move_sheet {document, sheet, direction}`.
pub(crate) fn project_move_sheet(app: &mut Signex, args: &CommandArgs) -> Ran {
    let Some(filename) = text(args, "sheet") else {
        return refused("needs the operand `sheet`: a sheet file of the project");
    };
    let step = match direction(args) {
        Ok(step) => step,
        Err(reason) => return refused(reason),
    };
    let known = app
        .rules_project_named(args)
        .ok()
        .and_then(|id| app.document_state.project_by_id(id))
        .is_some_and(|p| p.data.sheets.iter().any(|s| s.filename == filename));
    if !known {
        return refused(format!("the project lists no sheet `{filename}`"));
    }
    let command = ProjectSectionCommand::MoveSheet {
        filename: filename.to_string(),
        step,
    };
    edit(app, args, command, Section::Sheets)
}

/// `project_add_variant {document, name}`.
pub(crate) fn project_add_variant(app: &mut Signex, args: &CommandArgs) -> Ran {
    let name = text(args, "name").unwrap_or_default().to_string();
    edit(
        app,
        args,
        ProjectSectionCommand::AddVariant { name },
        Section::Variants,
    )
}

/// `project_rename_variant {document, name, value}`.
pub(crate) fn project_rename_variant(app: &mut Signex, args: &CommandArgs) -> Ran {
    let (Some(from), Some(to)) = (text(args, "name"), text(args, "value")) else {
        return refused("needs the operands `name` and `value`");
    };
    let command = ProjectSectionCommand::RenameVariant {
        from: from.to_string(),
        to: to.to_string(),
    };
    edit(app, args, command, Section::Variants)
}

/// `project_remove_variant {document, name}`.
pub(crate) fn project_remove_variant(app: &mut Signex, args: &CommandArgs) -> Ran {
    let name = text(args, "name").unwrap_or_default().to_string();
    edit(
        app,
        args,
        ProjectSectionCommand::RemoveVariant { name },
        Section::Variants,
    )
}

/// `project_set_active_variant {document, name?}`; none is Base.
pub(crate) fn project_set_active_variant(app: &mut Signex, args: &CommandArgs) -> Ran {
    let name = text(args, "name").map(str::to_string);
    edit(
        app,
        args,
        ProjectSectionCommand::SetActiveVariant { name },
        Section::Variants,
    )
}

/// `project_set_default_variant {document, name?}` (#2949): the variant
/// defaults, as Set as default sets them; none is Base.
pub(crate) fn project_set_default_variant(app: &mut Signex, args: &CommandArgs) -> Ran {
    let name = text(args, "name").map(str::to_string);
    edit(
        app,
        args,
        ProjectSectionCommand::SetDefaultVariant { name },
        Section::Variants,
    )
}

/// `project_move_library {document, library, direction}`: `library` is the
/// path as the project stores it.
pub(crate) fn project_move_library(app: &mut Signex, args: &CommandArgs) -> Ran {
    let Some(library) = text(args, "library") else {
        return refused("needs the operand `library`: a library path as the project stores it");
    };
    let step = match direction(args) {
        Ok(step) => step,
        Err(reason) => return refused(reason),
    };
    let path = PathBuf::from(library);
    let known = app
        .rules_project_named(args)
        .ok()
        .and_then(|id| app.document_state.project_by_id(id))
        .is_some_and(|p| p.data.libraries.iter().any(|l| l.path == path));
    if !known {
        return refused(format!("the project lists no library `{library}`"));
    }
    edit(
        app,
        args,
        ProjectSectionCommand::MoveLibrary { path, step },
        Section::Libraries,
    )
}

/// `project_set_annotate_undo {document, value?}`: `project` or
/// `per_sheet`; none follows Preferences.
pub(crate) fn project_set_annotate_undo(app: &mut Signex, args: &CommandArgs) -> Ran {
    let choice = match text(args, "value") {
        None => None,
        Some(token) => match AnnotateUndo::parse(token) {
            Some(choice) => Some(choice),
            None => {
                return refused("`value` is project or per_sheet; leave it out for Preferences");
            }
        },
    };
    edit(
        app,
        args,
        ProjectSectionCommand::SetAnnotateUndo { choice },
        Section::Annotation,
    )
}

/// `project_set_annotate_numbering {document, value?}` (#1292):
/// `continuous`, `page_hundreds`, `page_thousands` or `sheet_prefix`
/// (#3458); none is continuous.
pub(crate) fn project_set_annotate_numbering(app: &mut Signex, args: &CommandArgs) -> Ran {
    let scheme = match text(args, "value") {
        None => NumberingScheme::Continuous,
        Some(token) => match NumberingScheme::parse(token) {
            Some(scheme) => scheme,
            None => {
                return refused(
                    "`value` is continuous, page_hundreds, page_thousands or sheet_prefix; leave it out for continuous",
                );
            }
        },
    };
    edit(
        app,
        args,
        ProjectSectionCommand::SetAnnotateNumbering { scheme },
        Section::Annotation,
    )
}

/// `project_set_version_control {document, on}`.
pub(crate) fn project_set_version_control(app: &mut Signex, args: &CommandArgs) -> Ran {
    let Some(OperandValue::Bool(on)) = args.operand("on") else {
        return refused("needs the operand `on`");
    };
    let command = ProjectSectionCommand::SetVersionControl { on: *on };
    edit(app, args, command, Section::VersionControl)
}

fn kind_token(kind: LibraryEntryKind) -> &'static str {
    match kind {
        LibraryEntryKind::ProjectLocal => "project_local",
        LibraryEntryKind::Shared => "shared",
        LibraryEntryKind::Global => "global",
    }
}

impl Signex {
    /// `project_settings {document}`: every section of the project's tab.
    pub(crate) fn project_settings(&mut self, args: &CommandArgs) -> Result<Value, String> {
        project_settings(self, args)
    }

    /// One section of `id` as a JSON object keyed by the section.
    fn project_section_json(&self, id: ProjectId, section: Section) -> Value {
        project_section_json(self, id, section)
    }
}

fn project_settings(app: &mut Signex, args: &CommandArgs) -> Result<Value, String> {
    let id = app.rules_project_named(args)?;
    let path = app
        .document_state
        .project_by_id(id)
        .map(|p| p.path.display().to_string())
        .ok_or("the project is no longer open")?;
    let mut answer = json!({ "project": path });
    for section in [
        Section::Sheets,
        Section::Variants,
        Section::Libraries,
        Section::Annotation,
        Section::VersionControl,
    ] {
        if let (Value::Object(all), Value::Object(part)) =
            (&mut answer, app.project_section_json(id, section))
        {
            all.extend(part);
        }
    }
    // #2339: the Requirements section; #1178: the Fonts section.
    for part in [
        app.project_requirements_json(id),
        app.project_fonts_json(id),
    ] {
        if let (Value::Object(all), Value::Object(part)) = (&mut answer, part) {
            all.extend(part);
        }
    }
    Ok(answer)
}

fn project_section_json(app: &Signex, id: ProjectId, section: Section) -> Value {
    let Some(project) = app.document_state.project_by_id(id) else {
        return json!({});
    };
    let data = &project.data;
    match section {
        // `file` as the project stores it; `path` the project folder joined
        // with it, as the app opens the sheet, `..` and all: a command client
        // judges it where the OS takes it, links before `..` (#4187).
        Section::Sheets => {
            let dir = project.dir();
            let sheets: Vec<Value> = data
                .sheets
                .iter()
                .enumerate()
                .map(|(index, s)| {
                    let path = dir.join(&s.filename);
                    json!({ "page": index + 1, "name": s.name, "file": s.filename,
                        "path": path.display().to_string() })
                })
                .collect();
            json!({ "sheets": sheets })
        }
        Section::Variants => json!({
            "variants": {
                "defined": data.variant_definitions,
                "active": data.active_variant_name(),
                "default": data
                    .default_variant()
                    .unwrap_or(signex_types::project::BASE_VARIANT),
            }
        }),
        Section::Libraries => {
            let rows: Vec<Value> = app
                .project_library_rows(project)
                .iter()
                .map(|row| {
                    json!({
                        "name": row.name(),
                        "path": row.stored.display().to_string(),
                        "kind": kind_token(row.kind),
                        "state": row.mount.token(),
                    })
                })
                .collect();
            json!({ "libraries": rows })
        }
        Section::Annotation => {
            let own = data.annotate_undo();
            let effective = app.document_state.settings.effective_annotate_undo(own);
            json!({
                "annotation": {
                    "annotate_undo": own.map(AnnotateUndo::token),
                    "annotate_undo_effective": effective.token(),
                    "numbering": data.annotate_numbering().token(),
                    "erc_rules": ErcSource::of(project).token(),
                }
            })
        }
        Section::VersionControl => {
            let facts = app.version_control_facts(project);
            json!({
                "version_control": {
                    "commit_on_save": data.enable_git,
                    "repository": facts.repository.token(),
                    "pending_commits": facts.pending,
                }
            })
        }
    }
}
