//! The library row commands from operands (#2944): `library_add_row`,
//! `library_set_row`, `library_remove_row`, `library_set_state` and
//! `library_set_part`. This reads and checks the operands; the write is the
//! browser's own (`dispatch::library::row_command`), answered when it lands
//! with the row it left. See docs/CLI.md, "Library rows".

use iced::Task;
use signex_i18n::{Translatable, ids};
use signex_library::{LifecycleState, RowId};

use super::library_dialog_operands::{needs, refuse};
use super::operand_handlers::refused;
use super::operand_str;
use super::part_operands::library_row;
use super::{CommandArgs, CommandOutcome};
use crate::app::dispatch::library::row_command::{RowCommand, RowRequest};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

type Ran = (CommandOutcome, Task<Message>);

/// The library and row a command names, resolved against the open libraries.
struct Target {
    command: &'static str,
    library: std::path::PathBuf,
    table: String,
    row_id: RowId,
    part: String,
    revision: Option<u64>,
}

/// The base revision the caller read, if one was given.
fn revision(args: &CommandArgs) -> Result<Option<u64>, Ran> {
    let Some(given) = operand_str(args, "revision") else {
        return Ok(None);
    };
    given.trim().parse::<u64>().map(Some).map_err(|_| {
        refuse(Translatable::new(ids::LIBRARY_COMMAND_ROW_REVISION).arg("revision", given))
    })
}

/// The open library `library` names, and the row `part` names in it.
fn target(app: &Signex, command: &'static str, args: &CommandArgs) -> Result<Target, Ran> {
    let Some(named) = operand_str(args, "library") else {
        return Err(needs(command, "library"));
    };
    let Some(part) = operand_str(args, "part") else {
        return Err(needs(command, "part"));
    };
    let library = app.open_library_named(named).map_err(refused)?;
    let (table, row) = library_row(library, part).map_err(refused)?;
    Ok(Target {
        command,
        library: library.root.clone(),
        table,
        row_id: RowId::from_uuid(row),
        part: part.trim().to_string(),
        revision: revision(args)?,
    })
}

/// Run `request` on `target`: refused with data, or written and answered
/// when the write lands.
fn run(app: &mut Signex, args: &CommandArgs, target: Target, request: RowRequest) -> Ran {
    let Target {
        command,
        library,
        table,
        row_id,
        part,
        revision,
    } = target;
    // The write names the table, which a rename running would take away.
    if let Some(reason) = app.table_renaming_refusal(&library, &table, row_id) {
        return refused(reason);
    }
    let Ok(id) = AppCommandId::new(command) else {
        return refused(format!("`{command}` is not a command"));
    };
    let run = RowCommand {
        library,
        table,
        row_id,
        part,
        revision,
        request,
    };
    app.run_library_row_command(&id, args, run)
}

/// `library_add_row library= table= part= [class=] [description=]
/// [manufacturer=] [mpn=]`: New Component's row, with the fields given.
pub(super) fn library_add_row(app: &mut Signex, args: &CommandArgs) -> Ran {
    const ID: &str = "library_add_row";
    let (Some(named), Some(table), Some(part)) = (
        operand_str(args, "library"),
        operand_str(args, "table"),
        operand_str(args, "part"),
    ) else {
        let missing = ["library", "table", "part"]
            .into_iter()
            .find(|name| operand_str(args, name).is_none())
            .unwrap_or("library");
        return needs(ID, missing);
    };
    let library = match app.open_library_named(named) {
        Ok(library) => library.root.clone(),
        Err(reason) => return refused(reason),
    };
    let given = |name: &str| operand_str(args, name).map(str::to_string);
    let target = Target {
        command: ID,
        library,
        table: table.trim().to_string(),
        row_id: RowId::new(),
        part: part.trim().to_string(),
        revision: None,
    };
    let request = RowRequest::Add {
        part: part.to_string(),
        class: given("class"),
        description: given("description"),
        manufacturer: given("manufacturer"),
        mpn: given("mpn"),
    };
    run(app, args, target, request)
}

/// `library_set_row library= part= field= [value=] [revision=]`: one
/// field as a cell commit sets it: `internal_pn`, `class`, `description`,
/// `manufacturer`, `mpn` or `parameters.<name>`.
pub(super) fn library_set_row(app: &mut Signex, args: &CommandArgs) -> Ran {
    const ID: &str = "library_set_row";
    let target = match target(app, ID, args) {
        Ok(target) => target,
        Err(refusal) => return refusal,
    };
    let Some(field) = operand_str(args, "field") else {
        return needs(ID, "field");
    };
    let request = RowRequest::SetField {
        field: field.trim().to_string(),
        value: operand_str(args, "value").unwrap_or_default().to_string(),
    };
    run(app, args, target, request)
}

/// `library_remove_row library= part= [revision=]`: the browser's confirmed
/// Delete Row.
pub(super) fn library_remove_row(app: &mut Signex, args: &CommandArgs) -> Ran {
    match target(app, "library_remove_row", args) {
        Ok(target) => run(app, args, target, RowRequest::Remove),
        Err(refusal) => refusal,
    }
}

/// `library_set_state library= part= state= [revision=]`.
pub(super) fn library_set_state(app: &mut Signex, args: &CommandArgs) -> Ran {
    const ID: &str = "library_set_state";
    let target = match target(app, ID, args) {
        Ok(target) => target,
        Err(refusal) => return refusal,
    };
    let Some(given) = operand_str(args, "state") else {
        return needs(ID, "state");
    };
    let named = given.trim();
    let Some(state) = LifecycleState::ALL
        .into_iter()
        .find(|state| state.as_str() == named)
    else {
        return refuse(Translatable::new(ids::LIBRARY_COMMAND_ROW_STATE).arg("state", named));
    };
    run(app, args, target, RowRequest::SetState(state))
}

/// `library_set_part library= part= [manufacturer=] [mpn=] [revision=]`: the
/// row's primary manufacturer part; a side left out keeps its value.
pub(super) fn library_set_part(app: &mut Signex, args: &CommandArgs) -> Ran {
    let target = match target(app, "library_set_part", args) {
        Ok(target) => target,
        Err(refusal) => return refusal,
    };
    let given = |name: &str| operand_str(args, name).map(str::to_string);
    let (manufacturer, mpn) = (given("manufacturer"), given("mpn"));
    if manufacturer.is_none() && mpn.is_none() {
        return refuse(Translatable::new(ids::LIBRARY_COMMAND_ROW_PART_NEEDS));
    }
    run(app, args, target, RowRequest::SetPart { manufacturer, mpn })
}
