//! `annotate_schematic_quietly document=..` and
//! `force_annotate_all_schematics document=..` (#2470): the project-wide
//! numbering run on the project of the sheet named, whatever tab is active.
//! It is the menu's run (`begin_run_at`, the same read, the same pass and
//! the same undo group); the caller is answered when the run ends, with every
//! designator it changed, sheet by sheet. Nothing is written to disk.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_engine::AnnotateMode;
use signex_types::schematic::Symbol;
use uuid::Uuid;

use super::annotate_job::PassKind;
use super::annotate_outcome::SkippedSheet;
use super::annotate_settled::{RunBasis, sheets_read};
use crate::app::command::queries::change_settled_over;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document::DocumentKey;
use crate::app::project_sheets::ProjectSheetSet;
use crate::app::unread_sheets::UnreadSheet;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

type Ran = (CommandOutcome, Task<Message>);

fn refused(reason: impl Into<String>) -> Ran {
    (annotate_refused(reason), Task::none())
}

/// An annotate run's refusal, the reason under the catalog's "did not run"
/// line; the run that ends in `annotate_job` shares it.
pub(super) fn annotate_refused(why: impl Into<String>) -> CommandOutcome {
    let reason = signex_i18n::Translatable::new(signex_i18n::ids::DIALOG_ANNOTATE_COMMAND_REFUSED)
        .arg("why", why.into());
    CommandOutcome::Disabled { reason }
}

const QUIETLY: &str = "annotate_schematic_quietly";
const FORCE: &str = "force_annotate_all_schematics";

/// `annotate_schematic_quietly` from its operands: number the `?` parts.
pub(crate) fn annotate_quietly_by_operands(app: &mut Signex, args: &CommandArgs) -> Ran {
    from_one_state(app, args, QUIETLY, |app, args| {
        annotate_by_operands(app, args, QUIETLY, AnnotateMode::Incremental)
    })
}

/// `force_annotate_all_schematics` from its operands: reset and renumber.
pub(crate) fn force_annotate_by_operands(app: &mut Signex, args: &CommandArgs) -> Ran {
    from_one_state(app, args, FORCE, |app, args| {
        annotate_by_operands(app, args, FORCE, AnnotateMode::ResetAndRenumber)
    })
}

/// Run `run` of the command `id` once its project is of one state (#4445). A
/// run that waits stays with the sheet in view now when `args` name none.
fn from_one_state(
    app: &mut Signex,
    args: &CommandArgs,
    id: &str,
    run: fn(&mut Signex, &CommandArgs) -> Ran,
) -> Ran {
    let named = naming_the_sheet_in_view(app, args, id);
    let later = named.as_ref().unwrap_or(args);
    // With no sheet to number, `run` says so itself.
    let Ok(Some(sheet)) = named_sheet(app, later, id) else {
        return run(app, args);
    };
    let read = sheets_read(&app.document_state, &sheet);
    change_settled_over(app, id, (args, later), read, run)
}

fn naming_the_sheet_in_view(app: &Signex, args: &CommandArgs, id: &str) -> Option<CommandArgs> {
    if args.operand("document").is_some() {
        return None;
    }
    let sheet = app.sheet_in_view()?;
    args.with_document(app.commands.catalog(), &AppCommandId::new(id).ok()?, sheet)
}

/// The loaded sheet `document` names; `None` when the operand is left out.
fn named_sheet(app: &Signex, args: &CommandArgs, id: &str) -> Result<Option<PathBuf>, String> {
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return Ok(None);
    };
    let entry = app.resolve_document_target(target)?;
    match entry.key {
        Some(DocumentKey::Schematic(path)) if app.document_state.engines.contains_key(&path) => {
            Ok(Some(path))
        }
        Some(DocumentKey::Schematic(_)) | None => {
            Err(format!("{} is not loaded; open it first", entry.name))
        }
        Some(_) => Err(format!(
            "`{id}` numbers sheets, and {} is a {}",
            entry.name,
            entry.kind.as_str()
        )),
    }
}

fn annotate_by_operands(app: &mut Signex, args: &CommandArgs, id: &str, mode: AnnotateMode) -> Ran {
    let command = match AppCommandId::new(id) {
        Ok(command) => command,
        Err(why) => return refused(why),
    };
    let anchor = match named_sheet(app, args, id) {
        Ok(anchor) => anchor,
        Err(why) => return refused(why),
    };
    if anchor.is_none() && app.sheet_in_view().is_none() {
        return refused(format!(
            "`{id}` needs the operand `document` or a sheet in view"
        ));
    }
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    match app.begin_run_at(
        PassKind::Annotate(mode),
        None,
        anchor,
        RunBasis::Caller(waiting),
    ) {
        Ok(task) => (CommandOutcome::Deferred { ticket }, task),
        Err(why) => refused(why),
    }
}

/// Each sheet's symbols with their designators.
pub(super) type SheetDesignators = BTreeMap<PathBuf, Vec<(Uuid, String)>>;

fn designators(symbols: &[Symbol]) -> Vec<(Uuid, String)> {
    symbols
        .iter()
        .map(|symbol| (symbol.uuid, symbol.reference.clone()))
        .collect()
}

impl Signex {
    /// The designators of every sheet of `set` (open ones read from their
    /// engines), and of `anchor` when the set does not hold it.
    pub(super) fn designators_before(
        &self,
        set: &ProjectSheetSet,
        anchor: Option<&Path>,
    ) -> SheetDesignators {
        designators_before(self, set, anchor)
    }

    /// The designators the sheets of `before` have now: from the engine that
    /// holds each (a sheet the run changed is parked in one), else unchanged.
    pub(super) fn designators_now(&self, before: &SheetDesignators) -> SheetDesignators {
        designators_now(self, before)
    }
}

fn designators_before(
    app: &Signex,
    set: &ProjectSheetSet,
    anchor: Option<&Path>,
) -> SheetDesignators {
    let mut found: SheetDesignators = set
        .sheets
        .iter()
        .map(|(path, sheet)| (path.clone(), designators(&sheet.symbols)))
        .collect();
    if let Some(anchor) = anchor
        && !found.contains_key(anchor)
        && let Some(engine) = app.document_state.engines.get(anchor)
    {
        found.insert(
            anchor.to_path_buf(),
            designators(&engine.document().symbols),
        );
    }
    found
}

fn designators_now(app: &Signex, before: &SheetDesignators) -> SheetDesignators {
    before
        .iter()
        .map(|(path, was)| {
            let now = app
                .document_state
                .engines
                .get(path)
                .map_or_else(|| was.clone(), |e| designators(&e.document().symbols));
            (path.clone(), now)
        })
        .collect()
}

/// A symbol of `sheet` whose designator went from `old` to `new`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DesignatorChange {
    pub sheet: PathBuf,
    pub symbol: Uuid,
    pub old: String,
    pub new: String,
}

/// What changed between `before` and `after`, sheet by sheet in path order,
/// each sheet's symbols in their order.
pub(super) fn designator_changes(
    before: &SheetDesignators,
    after: &SheetDesignators,
) -> Vec<DesignatorChange> {
    let mut changes = Vec::new();
    for (sheet, was) in before {
        let Some(now) = after.get(sheet) else {
            continue;
        };
        let now: HashMap<Uuid, &str> = now.iter().map(|(id, r)| (*id, r.as_str())).collect();
        for (symbol, old) in was {
            if let Some(new) = now.get(symbol)
                && *new != old.as_str()
            {
                changes.push(DesignatorChange {
                    sheet: sheet.clone(),
                    symbol: *symbol,
                    old: old.clone(),
                    new: (*new).to_string(),
                });
            }
        }
    }
    changes
}

fn mode_name(mode: AnnotateMode) -> &'static str {
    match mode {
        AnnotateMode::Incremental => "incremental",
        AnnotateMode::ResetAndRenumber => "reset_and_renumber",
        AnnotateMode::ResetOnly => "reset_only",
    }
}

/// The answer: the run's mode, each change, how many sheets changed, and the
/// sheets it did not read or left as they were, each list empty when none.
pub(super) fn answer(
    mode: AnnotateMode,
    changes: &[DesignatorChange],
    unread: &[UnreadSheet],
    skipped: &[SkippedSheet],
) -> Value {
    let sheets: BTreeSet<&PathBuf> = changes.iter().map(|change| &change.sheet).collect();
    let rows: Vec<Value> = changes
        .iter()
        .map(|change| {
            json!({
                "sheet": change.sheet.display().to_string(),
                "symbol": change.symbol.to_string(),
                "old": change.old,
                "new": change.new,
            })
        })
        .collect();
    json!({
        "mode": mode_name(mode),
        "changes": rows,
        "sheets_changed": sheets.len(),
        "unread_sheets": unread.iter().map(UnreadSheet::to_json).collect::<Vec<_>>(),
        "skipped_sheets": skipped.iter().map(SkippedSheet::to_json).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(refs: &[(u128, &str)]) -> Vec<(Uuid, String)> {
        refs.iter()
            .map(|(id, r)| (Uuid::from_u128(*id), (*r).to_string()))
            .collect()
    }

    #[test]
    fn only_changed_designators_are_listed_sheet_by_sheet() {
        let before = SheetDesignators::from([
            ("a.snxsch".into(), sheet(&[(1, "R?"), (2, "C4")])),
            ("b.snxsch".into(), sheet(&[(3, "U?")])),
        ]);
        let after = SheetDesignators::from([
            ("a.snxsch".into(), sheet(&[(1, "R1"), (2, "C4")])),
            ("b.snxsch".into(), sheet(&[(3, "U1")])),
        ]);
        let changes = designator_changes(&before, &after);
        let listed: Vec<_> = changes
            .iter()
            .map(|c| (c.sheet.clone(), c.old.as_str(), c.new.as_str()))
            .collect();
        assert_eq!(
            listed,
            [
                (PathBuf::from("a.snxsch"), "R?", "R1"),
                (PathBuf::from("b.snxsch"), "U?", "U1"),
            ]
        );
        let value = answer(AnnotateMode::Incremental, &changes, &[], &[]);
        assert_eq!(value["mode"], "incremental");
        assert_eq!(value["sheets_changed"], 2);
        assert_eq!(
            value["changes"][0]["symbol"],
            Uuid::from_u128(1).to_string()
        );
    }

    #[test]
    fn a_symbol_gone_since_is_not_a_change() {
        let before = SheetDesignators::from([("a.snxsch".into(), sheet(&[(1, "R?")]))]);
        let after = SheetDesignators::from([("a.snxsch".into(), sheet(&[]))]);
        assert!(designator_changes(&before, &after).is_empty());
    }
}
