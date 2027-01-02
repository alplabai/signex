//! The command-line forms of Compare Board with Schematic (#2462):
//! `check_board_against_schematic document=` answers every difference as
//! JSON and changes nothing; `apply_board_schematic_differences document=
//! [to_board=<ids>] [to_schematic=<ids>] [expect_revision=<n>]` applies the
//! differences it names through the dialog's Apply. Both name the project
//! by its board, one of its sheets or its file; the board must be open.
//! Shapes: `docs/CLI.md`, "Board against schematic".

use std::path::PathBuf;

use iced::Task;
use signex_engine::pcb::eco::Direction;
use signex_i18n::{MessageId, ids};

use super::job::JobMode;
use crate::app::command::queries::change_chosen_settled;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::document_ids::{DocumentKind, NoProjectNamed};
use crate::app::project_sheets::project_root_sheet_path;
use crate::app::state::ProjectId;
use crate::app::update_pcb::file_name;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

type Ran = (CommandOutcome, Task<Message>);

const APPLY: &str = "apply_board_schematic_differences";

fn refused(reason: impl Into<String>) -> Ran {
    (command_refused(reason), Task::none())
}

/// The refusal of a command run, the reason under the catalog's "did not
/// run" line.
pub(super) fn command_refused(why: impl Into<String>) -> CommandOutcome {
    let reason =
        signex_i18n::Translatable::new(ids::COMPARE_BOARD_COMMAND_REFUSED).arg("why", why.into());
    CommandOutcome::Disabled { reason }
}

/// A refusal in the dialog's words; replies stay en-US whatever the UI
/// language.
fn en_us(id: MessageId) -> String {
    signex_i18n::I18n::en_us().message_plain(id, &[])
}

fn text_operand<'a>(args: &'a CommandArgs, name: &str) -> Option<&'a str> {
    match args.operand(name) {
        Some(OperandValue::Text(text)) => Some(text),
        _ => None,
    }
}

/// The ids of a comma separated list, trimmed, empty ones left out.
fn ids_of(text: Option<&str>) -> impl Iterator<Item = String> + '_ {
    text.into_iter()
        .flat_map(|text| text.split(','))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

impl Signex {
    /// `check_board_against_schematic document=`: the report once the reads
    /// land.
    pub(crate) fn check_board_against_schematic(
        &mut self,
        command: &AppCommandId,
        args: &CommandArgs,
    ) -> Ran {
        check_board_against_schematic(self, command, args)
    }

    /// The project `args` names (by its file, a sheet or its board) and its
    /// open board, or why there is nothing to compare.
    pub(crate) fn compare_target(
        &self,
        id: &str,
        args: &CommandArgs,
    ) -> Result<(ProjectId, PathBuf), String> {
        compare_target(self, id, args)
    }
}

fn check_board_against_schematic(
    app: &mut Signex,
    command: &AppCommandId,
    args: &CommandArgs,
) -> Ran {
    match app.compare_target(command.as_str(), args) {
        Ok(target) => app.start_compare_job(command, args, target, JobMode::Check),
        Err(why) => refused(why),
    }
}

fn compare_target(
    app: &Signex,
    id: &str,
    args: &CommandArgs,
) -> Result<(ProjectId, PathBuf), String> {
    let Some(OperandValue::Document(named)) = args.operand("document") else {
        return Err(format!("`{id}` needs the operand `document`"));
    };
    let entry = app.resolve_document_target(named)?;
    let docs = &app.document_state;
    // The project by the one rule (`project_named`); a board named is
    // the board compared, any other document names its project's board.
    let project = app.project_named(named).map_err(|why| match why {
            NoProjectNamed::Unresolved(why) => why,
            NoProjectNamed::NotInProject(name) => format!(
                "`{id}` compares a project's board with its schematic, and {name} is not part of an open project"
            ),
        })?;
    let board = match (entry.kind, entry.path) {
        (DocumentKind::Pcb, Some(path)) => Some(path),
        _ => Signex::project_board(project),
    };
    let Some(board) = board else {
        return Err(en_us(ids::COMPARE_BOARD_NO_BOARD));
    };
    if project_root_sheet_path(project).is_none() {
        return Err(en_us(ids::COMPARE_BOARD_NO_SCHEMATIC));
    }
    if docs.board_engine(&board).is_none() {
        return Err(format!(
            "`{id}`: the board {} is not open; open it first (`open_document`)",
            file_name(&board)
        ));
    }
    Ok((project.id, board))
}

/// `apply_board_schematic_differences`: the differences `to_board` and
/// `to_schematic` name take that direction, every other one is skipped,
/// and the dialog's Apply runs: one board undo step and one schematic undo
/// group. Refused, with nothing applied, when an id is unknown or named
/// twice, a direction is blocked, or the board is not at `expect_revision`.
/// The ids were chosen from an earlier check, so an Apply that meets a branch
/// switch or a reload is refused and never made on the new state (#4445).
pub(crate) fn apply_board_schematic_differences(app: &mut Signex, args: &CommandArgs) -> Ran {
    change_chosen_settled(app, APPLY, args, apply_from_one_state)
}

fn apply_from_one_state(app: &mut Signex, args: &CommandArgs) -> Ran {
    let command = match AppCommandId::new(APPLY) {
        Ok(command) => command,
        Err(reason) => return refused(reason),
    };
    let picks: Vec<(String, Direction)> = ids_of(text_operand(args, "to_board"))
        .map(|id| (id, Direction::UpdatePcb))
        .chain(
            ids_of(text_operand(args, "to_schematic")).map(|id| (id, Direction::UpdateSchematic)),
        )
        .collect();
    if picks.is_empty() {
        return refused(format!(
            "`{APPLY}` needs the difference ids to apply in `to_board` or `to_schematic`, \
             as `check_board_against_schematic` answered them"
        ));
    }
    let target = match app.compare_target(APPLY, args) {
        Ok(target) => target,
        Err(why) => return refused(why),
    };
    if let Some(text) = text_operand(args, "expect_revision") {
        let Ok(expected) = text.trim().parse::<u64>() else {
            return refused(format!(
                "`expect_revision` is the board revision the check answered, not `{text}`"
            ));
        };
        let engine = app.document_state.board_engine(&target.1);
        let now = engine.map(|engine| engine.revision());
        // A revision moved only by glyphs worked out since is still the
        // content the check answered (#4408).
        if !engine.is_some_and(|engine| engine.is_content_at(expected)) {
            return refused(format!(
                "the board {} is at revision {}, not {expected}: check it again",
                file_name(&target.1),
                now.map_or_else(|| "none".to_string(), |n| n.to_string())
            ));
        }
    }
    app.start_compare_job(&command, args, target, JobMode::Apply(picks))
}
