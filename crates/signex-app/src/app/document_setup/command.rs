//! `new_pcb_document [document=..] [profile=..] [name=..]` and
//! `new_schematic_sheet [profile=..] [name=..]`: make the document with a
//! profile and no dialog (#2232, #2470), for
//! headless runs and agents. They run the same paths as the dialogs' Create.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_types::project::{PROJECT_PROFILE_TOKEN, ProjectSetup};
use signex_types::reuse::{ReuseKind, ReuseScope};

use super::SheetChoice;
use crate::app::command::queries::change_settled_over;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::design_reuse;
use crate::app::document_ids::NoProjectNamed;
use crate::app::handlers::dock::project_navigation::add_io::on_blocking_pool;
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::state::{
    ProjectId, SecondBoard, SheetNameRefusal, listed_sheet_names, name_new_sheet, named_board_path,
    new_board_target,
};
use crate::app::{Message, ProjectMsg, Signex};

type Ran = (CommandOutcome, Task<Message>);

fn refused(reason: impl Into<String>) -> Ran {
    (CommandOutcome::disabled(reason), Task::none())
}

fn text<'a>(args: &'a CommandArgs, key: &str) -> Option<&'a str> {
    match args.operand(key) {
        Some(OperandValue::Text(t) | OperandValue::Path(t)) => Some(t.as_str()),
        _ => None,
    }
}

/// The project `document` names (the project itself or a document of it),
/// else the one a run that waited was asked for, else the project in view,
/// and the setup its `profile` operand names.
fn project_and_setup(
    app: &mut Signex,
    args: &CommandArgs,
    command: &str,
) -> Result<(ProjectId, ProjectSetup), String> {
    // No `profile`: the project's own setup, as before the dialog existed.
    let token = text(args, "profile").unwrap_or(PROJECT_PROFILE_TOKEN);
    let project = match args.operand("document") {
        Some(OperandValue::Document(target)) => named_project(app, target, command)?,
        _ => (app.agent.rerun_project)
            .or_else(|| app.project_in_view())
            .ok_or_else(|| format!("`{command}` needs an open project"))?,
    };
    let resolved = app
        .resolved_project_setup(project)
        .ok_or_else(|| format!("`{command}`: the project is no longer open"))?;
    let setup = ProjectSetup::for_command(token, &resolved, &app.document_state.setup_profiles)?;
    Ok((project, setup))
}

/// The open project `target` is, or the one its document belongs to.
fn named_project(
    app: &Signex,
    target: &crate::app::document_ids::DocumentTarget,
    command: &str,
) -> Result<ProjectId, String> {
    app.project_named(target)
        .map(|project| project.id)
        .map_err(|why| match why {
            NoProjectNamed::Unresolved(why) => why,
            NoProjectNamed::NotInProject(name) => {
                format!("`{command}`: {name} is in no open project")
            }
        })
}

/// `new_pcb_document [document=..] [profile=..] [name=..]`: the project's
/// board with the profile's rules, opened unsaved, as the New PCB dialog's
/// Create makes it. Nothing is written: the board and the project stay
/// unsaved, so the run needs no `save` capability (#2470). A headless run
/// answers with the board's `{id, path, kind}` (`command::opened`).
pub(crate) fn new_pcb_document(app: &mut Signex, args: &CommandArgs) -> Ran {
    let (project, setup) = match project_and_setup(app, args, "new_pcb_document") {
        Ok(found) => found,
        Err(why) => return refused(why),
    };
    let Some(loaded) = app.document_state.project_by_id(project) else {
        return refused("`new_pcb_document`: the project is no longer open");
    };
    let asked = match text(args, "name") {
        Some(name) => match named_board_path(loaded.dir(), name) {
            Ok(path) => Some(path),
            Err(_) => return refused(format!("`{name}` is not a usable board file name")),
        },
        None => None,
    };
    let path = new_board_target(loaded, asked.as_deref());
    let plan = (app.document_state).plan_new_board(loaded, asked.as_deref(), &|board| {
        app.is_board_opening(board)
    });
    match plan {
        Ok(()) => {}
        Err(SecondBoard::Named(named)) => {
            return refused(format!(
                "`new_pcb_document`: the project already names the board {}; a project holds one board",
                named.display()
            ));
        }
        Err(SecondBoard::Open { held, .. }) => {
            return refused(format!(
                "`new_pcb_document`: {} is already open; a project holds one board",
                held.display()
            ));
        }
    }
    // A late failure of the board at `path` is this request's answer (#4064).
    app.document_state.bind_command_refusal(&path);
    let task = app.request_new_pcb_at(Some(project), asked, Some(setup.pcb), setup.fab);
    (CommandOutcome::Ran, task)
}

/// `new_schematic_sheet [profile=..] [name=..] [template=.. [scope=..]]`: a
/// blank sheet named `<name>.snxsch` in the project folder, with the
/// profile's sheet values and the frame of a sheet template when one is
/// named (#1283), as the New Schematic dialog's Create and file dialog make
/// it. With no `name` it is the first `Sheet<n>` the project does not list
/// and the folder does not hold, found off the update thread. The parts of a
/// template are numbered on from the project, so that run waits until the
/// project is of one state (#4445).
pub(crate) fn new_schematic_sheet(app: &mut Signex, args: &CommandArgs) -> Ran {
    const ID: &str = "new_schematic_sheet";
    if text(args, "template").is_none() {
        return make_schematic_sheet(app, args);
    }
    let project = match project_and_setup(app, args, ID) {
        Ok((project, _)) => project,
        Err(why) => return refused(why),
    };
    let Some(loaded) = app.document_state.project_by_id(project) else {
        return refused("`new_schematic_sheet`: the project is no longer open");
    };
    let read = WholeRead::of_project(loaded, ProjectReads::Sheets);
    change_settled_over(app, ID, (args, args), read, make_schematic_sheet)
}

fn make_schematic_sheet(app: &mut Signex, args: &CommandArgs) -> Ran {
    let (project, setup) = match project_and_setup(app, args, "new_schematic_sheet") {
        Ok(found) => found,
        Err(why) => return refused(why),
    };
    let Some(loaded) = app.document_state.project_by_id(project) else {
        return refused("`new_schematic_sheet`: the project is no longer open");
    };
    // The designator standard is the project's: a saved profile named here
    // sets it only on a project that stores none; `project` and a built-in
    // leave it.
    let names_saved_profile = text(args, "profile").is_some_and(|token| {
        signex_types::project::find_user_profile(token, &app.document_state.setup_profiles)
            .is_some()
    });
    let template = match sheet_template(args, loaded.dir()) {
        // Its real file, the extension in any case, as listed (#3756).
        Ok(template) => template.map(|entry| app.reuse_file(ReuseKind::SheetTemplate, &entry)),
        Err(why) => return refused(format!("`new_schematic_sheet`: {why}")),
    };
    let choice = SheetChoice {
        sheet: setup.sheet,
        designators: (names_saved_profile && loaded.data.designator_standard().is_none())
            .then_some(setup.designators),
        template,
    };
    let Some(name) = text(args, "name") else {
        let listed = listed_sheet_names(loaded);
        let dir = loaded.dir().to_path_buf();
        let i18n = app.ui_state.i18n.clone();
        let task = Task::perform(
            async move {
                match on_blocking_pool(move || Ok(free_sheet_path(&dir, &listed))).await {
                    Ok(path) => Some(path),
                    Err(why) => {
                        // The search died (a panic or a join error): say it.
                        crate::diagnostics::log_warning(
                            signex_i18n::t!(
                                i18n,
                                signex_i18n::ids::SETUP_SHEET_NAME_FAILED,
                                "why" => why
                            )
                            .into_string(),
                        );
                        None
                    }
                }
            },
            move |found| match found {
                Some(path) => Message::Project(ProjectMsg::AddNewSchematicPicked {
                    project_id: project,
                    path: Some(path),
                    choice: Some(choice.clone()),
                }),
                None => Message::noop(),
            },
        );
        return (CommandOutcome::Ran, task);
    };
    let sheet = match name_new_sheet(loaded, name) {
        Ok(sheet) => sheet,
        Err(SheetNameRefusal::OtherKind(why)) => {
            return refused(format!("`new_schematic_sheet`: {why}"));
        }
        Err(SheetNameRefusal::Unusable) => {
            return refused(format!("`{name}` is not a usable sheet name"));
        }
        Err(SheetNameRefusal::Listed(file)) => {
            return refused(format!(
                "`new_schematic_sheet`: the project already lists {file}"
            ));
        }
    };
    // The project is of one state here: `new_schematic_sheet` waited for it.
    let task = app.handle_add_new_schematic_picked(project, Some(sheet), Some(choice));
    (CommandOutcome::Ran, task)
}

/// The file of the sheet template `template` names, kept in `scope` (the
/// project in `dir`, the default, or the user's library) (#1283); `None`
/// when no template is named. Reads no disk: the write reads the template.
fn sheet_template(args: &CommandArgs, dir: &Path) -> Result<Option<PathBuf>, String> {
    let Some(name) = text(args, "template") else {
        return match text(args, "scope") {
            Some(_) => Err("`scope` says where the `template` is kept; name the template".into()),
            None => Ok(None),
        };
    };
    let name = design_reuse::checked_name(name, "sheet template")?;
    let root = match design_reuse::scope_of(text(args, "scope"))? {
        ReuseScope::Project => dir.to_path_buf(),
        ReuseScope::Library => design_reuse::user_library_root()
            .ok_or("this machine has no user folder for a library")?,
    };
    Ok(Some(ReuseKind::SheetTemplate.entry_path(&root, &name)))
}

/// `<dir>/Sheet<n>.snxsch` with the first `n` that `listed` (lower-case
/// file names) does not name and `dir` does not hold. Blocking: reads `dir`.
pub(super) fn free_sheet_path(dir: &Path, listed: &[String]) -> PathBuf {
    (1..=9999)
        .map(|n| format!("Sheet{n}.snxsch"))
        .find(|file| !listed.contains(&file.to_lowercase()) && !dir.join(file).exists())
        .map_or_else(|| dir.join("Sheet.snxsch"), |file| dir.join(file))
}
