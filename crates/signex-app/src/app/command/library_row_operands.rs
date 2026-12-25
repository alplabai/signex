//! The library row commands from operands (#2944): `library_add_row`,
//! `library_set_row`, `library_remove_row`, `library_set_state` and
//! `library_set_part`. This reads and checks the operands; the write is the
//! browser's own (`dispatch::library::row_command`), answered when it lands
//! with the row it left. See docs/CLI.md, "Library rows".

use signex_i18n::{Translatable, ids};
use signex_library::{LifecycleState, PrimitiveKind, PrimitiveRef, PrimitiveSummary, RowId};
use uuid::Uuid;

use super::CommandArgs;
use super::library_dialog_operands::{needs, refuse};
use super::operand_handlers::refused;
use super::operand_str;
use super::part_operands::library_row;
use crate::app::Signex;
use crate::app::dispatch::library::row_command::{RowCommand, RowRequest};
use crate::keymap::AppCommandId;
use crate::library::state::OpenLibrary;

use super::Ran;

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
    target_in(app, command, args).map(|(target, _)| target)
}

/// [`target`], with the open library it was resolved in.
fn target_in<'a>(
    app: &'a Signex,
    command: &'static str,
    args: &CommandArgs,
) -> Result<(Target, &'a OpenLibrary), Ran> {
    let Some(named) = operand_str(args, "library") else {
        return Err(needs(command, "library"));
    };
    let Some(part) = operand_str(args, "part") else {
        return Err(needs(command, "part"));
    };
    let library = app.open_library_named(named, args).map_err(refused)?;
    let (table, row) = library_row(library, part).map_err(refused)?;
    let target = Target {
        command,
        library: library.root.clone(),
        table,
        row_id: RowId::from_uuid(row),
        part: part.trim().to_string(),
        revision: revision(args)?,
    };
    Ok((target, library))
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
    let open = match app.open_library_named(named, args) {
        Ok(open) => open,
        Err(reason) => return refused(reason),
    };
    let (symbol, footprint) = match links(open, args) {
        Ok(links) => links,
        Err(reason) => return refused(reason),
    };
    let library = open.root.clone();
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
        symbol,
        footprint,
    };
    run(app, args, target, request)
}

/// `library_set_row library= part= [field= [value=]] [symbol=] [footprint=]
/// [revision=]`: one field as a cell commit sets it: `internal_pn`, `class`,
/// `description`, `manufacturer`, `mpn` or `parameters.<name>`; and the
/// symbol or footprint the row links (#4044). One of `field`, `symbol` and
/// `footprint` is needed; a `value` without `field` is refused.
pub(super) fn library_set_row(app: &mut Signex, args: &CommandArgs) -> Ran {
    const ID: &str = "library_set_row";
    let (target, open) = match target_in(app, ID, args) {
        Ok(resolved) => resolved,
        Err(refusal) => return refusal,
    };
    let field = operand_str(args, "field").map(|field| {
        let value = operand_str(args, "value").unwrap_or_default();
        (field.trim().to_string(), value.to_string())
    });
    if field.is_none() && operand_str(args, "value").is_some() {
        return needs(ID, "field");
    }
    let (symbol, footprint) = match links(open, args) {
        Ok(links) => links,
        Err(reason) => return refused(reason),
    };
    if field.is_none() && symbol.is_none() && footprint.is_none() {
        return needs(ID, "field");
    }
    let request = RowRequest::SetField {
        field,
        symbol,
        footprint,
    };
    run(app, args, target, request)
}

/// The `symbol` and `footprint` operands, each read in `open` (#4044).
fn links(
    open: &OpenLibrary,
    args: &CommandArgs,
) -> Result<(Option<PrimitiveRef>, Option<PrimitiveRef>), String> {
    let link = |kind: PrimitiveKind| {
        let operand = if kind == PrimitiveKind::Symbol {
            "symbol"
        } else {
            "footprint"
        };
        operand_str(args, operand)
            .map(|given| primitive_named(open, kind, given))
            .transpose()
    };
    Ok((
        link(PrimitiveKind::Symbol)?,
        link(PrimitiveKind::Footprint)?,
    ))
}

/// The symbol or footprint of `open` that `given` names: its id, or the name
/// exactly one carries. A name no primitive carries, or several do, is
/// refused naming what the library has.
fn primitive_named(
    open: &OpenLibrary,
    kind: PrimitiveKind,
    given: &str,
) -> Result<PrimitiveRef, String> {
    let (listed, noun) = match kind {
        PrimitiveKind::Symbol => (&open.cached_symbols, "symbol"),
        _ => (&open.cached_footprints, "footprint"),
    };
    let given = given.trim();
    let library = &open.display_name;
    let by_id = Uuid::parse_str(given).ok();
    let found: Vec<&PrimitiveSummary> = match by_id {
        Some(id) => listed.iter().filter(|p| p.uuid == id).collect(),
        None => listed.iter().filter(|p| p.name == given).collect(),
    };
    match found.as_slice() {
        [one] => Ok(PrimitiveRef::new(open.library_id, one.uuid)),
        [] => {
            let mut names: Vec<&str> = listed.iter().map(|p| p.name.as_str()).collect();
            names.sort_unstable();
            let has = if names.is_empty() {
                format!("it has no {noun}s")
            } else {
                format!("its {noun}s are {}", names.join(", "))
            };
            Err(format!("library {library} has no {noun} `{given}`: {has}"))
        }
        many => {
            let mut ids: Vec<String> = many.iter().map(|p| p.uuid.to_string()).collect();
            ids.sort_unstable();
            Err(format!(
                "{noun} name `{given}` matches {} {noun}s of library {library} ({}); give the id",
                many.len(),
                ids.join(", ")
            ))
        }
    }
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
