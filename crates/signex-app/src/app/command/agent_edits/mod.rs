//! `apply_edits` and `revert` (#2178): an agent edits the shared engine as one
//! labelled undo step per request, and takes back only its own step;
//! `restore_revisions` (#3894) puts documents back to a revision as one step;
//! `preview_edits` runs a list on a throwaway copy and keeps it as a ghost.
//! The design and its limits are in `docs/AGENT_EDITS.md`.

mod apply;
mod end_cuts;
mod final_state;
mod group_run;
mod item_nets;
mod joined;
mod land;
mod placed_run;
mod preview;
mod restore;
mod restore_board;
mod revert;
mod revert_edits;
mod revert_older;
mod revert_several;
mod single;
mod step_label;
mod sub_steps;
mod wire;

#[cfg(test)]
mod group_run_tests;
#[cfg(test)]
mod old_handlers_tests;
#[cfg(test)]
mod order_tests;
#[cfg(test)]
mod registered_edit_tests;
#[cfg(test)]
mod single_tests;

pub(super) use apply::{apply_edits, listed_edits};
pub(super) use preview::preview_edits;
pub(super) use restore::restore_revisions;
pub(super) use revert::revert;
pub(crate) use revert::{
    TakenBack, board_step_refusal, sheet_step_refusal, take_back_on_board, take_back_on_sheet,
};
pub(super) use single::{
    StepEdit, run_as_one_step, run_command_as_step, runs_as_one_step, show_landed_step,
};
pub use wire::edit_refusal;
#[cfg(test)]
pub(super) use wire::list_refusal;
pub(super) use wire::runs_old_on_a_copy;
