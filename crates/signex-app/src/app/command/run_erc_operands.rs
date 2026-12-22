//! `run_erc [document=<sheet>]` (#4008): Run ERC from the named sheet, in
//! view or not, so a command client can bring the ERC panel, the counts and
//! the canvas markers up to date after it fixed what `check_erc` found.
//! Without `document`, Run ERC from the sheet in view, as F8 does. See
//! `docs/CLI.md`, "`run_erc`".

use super::operand_handlers::refused;
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;

use super::Ran;

/// `run_erc [document=..]`: answers `ran` when the run starts; its findings
/// land as Run ERC's do, and `check_erc` answers with them.
pub(super) fn run_erc(app: &mut Signex, args: &CommandArgs) -> Ran {
    if args.operand("document").is_none() {
        return (CommandOutcome::Ran, app.handle_run_erc());
    }
    match app.erc_sheet_target("run_erc", args) {
        Ok((sheet, _scope)) => (CommandOutcome::Ran, app.run_erc_from_sheet(sheet)),
        Err(reason) => refused(reason),
    }
}
