//! `new_project_with_profile`: create a project from operands, with the
//! choices the dialog offers and no dialog (#2232). For headless runs and
//! agents; it writes through the same worker as the dialog's Create.

use iced::Task;
use signex_types::project::{ProjectSetup, SetupProfile, UserProfile};

use super::check_name;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::handlers::document_files::new_project::{NewProjectLayout, NewProjectPlan};
use crate::app::{Message, Signex};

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

/// Read the operands into the setup the dialog would have produced: a
/// built-in the user edited takes its override's values (#2536).
fn setup_from(args: &CommandArgs, users: &[UserProfile]) -> Result<ProjectSetup, String> {
    let profile = match text(args, "profile") {
        None => SetupProfile::Standard,
        Some(t) => SetupProfile::from_token(t)
            .ok_or_else(|| format!("profile `{t}` is not standard, advanced, hdi or custom"))?,
    };
    let mut setup = ProjectSetup::from_profile(profile);
    setup.pick_profile(profile, users);
    if let Some(overrides) = text(args, "overrides") {
        setup.apply_overrides(overrides)?;
    }
    Ok(setup)
}

/// The folder of the library's project template `template` names (#1283);
/// `None` when none is named. Reads no disk: the write reads the template.
fn project_template(args: &CommandArgs) -> Result<Option<std::path::PathBuf>, String> {
    let Some(name) = text(args, "template") else {
        return Ok(None);
    };
    let name = crate::app::design_reuse::checked_name(name, "project template")?;
    let root = crate::app::design_reuse::user_library_root()
        .ok_or("this machine has no user folder for a library")?;
    Ok(Some(
        signex_types::reuse::ReuseKind::ProjectTemplate.entry_path(&root, &name),
    ))
}

/// `new_project_with_profile name=.. location=.. [make_folder=..] [profile=..]
/// [overrides=..] [template=..]`.
pub(crate) fn new_project_with_profile(app: &mut Signex, args: &CommandArgs) -> Ran {
    let (Some(name), Some(location)) = (text(args, "name"), text(args, "location")) else {
        return refused("`new_project_with_profile` needs the operands `name` and `location`");
    };
    let name = match check_name(name) {
        Ok(name) => name.to_string(),
        Err(_) => return refused(format!("`{name}` is not a usable project name")),
    };
    let setup = match setup_from(args, &app.document_state.setup_profiles) {
        Ok(setup) => setup,
        Err(reason) => return refused(reason),
    };
    let make_folder = !matches!(args.operand("make_folder"), Some(OperandValue::Bool(false)));
    let layout = if make_folder {
        NewProjectLayout::NamedFolder
    } else {
        NewProjectLayout::InPlace
    };
    let template = match project_template(args) {
        Ok(template) => template,
        Err(reason) => return refused(format!("`new_project_with_profile`: {reason}")),
    };
    let chosen = std::path::Path::new(location).join(format!("{name}.snxprj"));
    let plan = NewProjectPlan {
        layout,
        setup: Some(setup),
        template,
        extension_data: Default::default(),
    };
    match app.start_new_project(chosen, plan) {
        Ok(task) => (CommandOutcome::Ran, task),
        Err(reason) => refused(reason),
    }
}
