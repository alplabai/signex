//! Cross-sheet net navigation (#1270, #1271, #1272): jump to a port's
//! partners, step back and forward through the sheets visited, highlight a
//! net on every sheet, and the hover insight.
//!
//! Connectivity is the stitched project netlist's: a [`signex_net::NetIndex`]
//! built on a blocking thread and cached per project (`state::net_nav`). A
//! request made while the index is stale starts the build and is remembered
//! as pending; the answer re-runs it. Nothing here re-derives a net.

use iced::Task;

use super::super::*;
use crate::app::state::net_nav::PendingNetAction;

mod component_rows;
mod cross_refs;
mod highlight;
mod hover;
mod index_job;
mod inspector;
mod messages;
// #3522: a net named by a timing lane, previewed and highlighted.
mod named;
mod navigate;
mod selection_nets;
mod target;

#[cfg(test)]
mod tests;

impl Signex {
    pub(crate) fn dispatch_net_nav_message(&mut self, msg: NetNavMsg) -> Task<Message> {
        dispatch_net_nav_message(self, msg)
    }

    /// Run again what was waiting for the index; `point` is the point the
    /// request named, parked with it.
    fn run_pending_net_action(
        &mut self,
        action: PendingNetAction,
        point: Option<(f64, f64)>,
    ) -> Task<Message> {
        run_pending_net_action(self, action, point)
    }
}

fn dispatch_net_nav_message(app: &mut Signex, msg: NetNavMsg) -> Task<Message> {
    let task = match msg {
        NetNavMsg::PartnerJumpRequested => app.jump_to_partner(),
        NetNavMsg::SheetBackRequested => app.step_sheet_history(false),
        NetNavMsg::SheetForwardRequested => app.step_sheet_history(true),
        NetNavMsg::NetHighlightRequested => app.highlight_net_under_cursor(),
        NetNavMsg::NetHighlightAtRequested { at } => app.highlight_net_at(at),
        NetNavMsg::RelatedNetHighlightRequested => app.highlight_related_net_objects(),
        NetNavMsg::HighlightStepRequested { forward } => app.step_net_highlight(forward),
        NetNavMsg::HighlightClearRequested => app.clear_net_highlight(),
        // A timer tick: nothing to refresh until the dwell is answered.
        NetNavMsg::HoverDwellTicked => return app.hover_dwell_ticked(),
        NetNavMsg::IndexResolved(outcome) => app.apply_net_index(&outcome),
    };
    app.sync_diagnostics_panel_ctx();
    Task::batch([task, app.finish_update()])
}

fn run_pending_net_action(
    app: &mut Signex,
    action: PendingNetAction,
    point: Option<(f64, f64)>,
) -> Task<Message> {
    match action {
        PendingNetAction::JumpToPartner => app.jump_to_partner(),
        PendingNetAction::HighlightUnderCursor => app.highlight_net_under_cursor(),
        PendingNetAction::HighlightAtPoint => match point {
            Some(at) => app.highlight_net_at(at),
            None => app.highlight_net_under_cursor(),
        },
        PendingNetAction::HighlightRelated => app.highlight_related_net_objects(),
        PendingNetAction::StepHighlight { forward } => app.step_net_highlight(forward),
        PendingNetAction::HoverDwell => app.hover_dwell_ticked(),
    }
}
