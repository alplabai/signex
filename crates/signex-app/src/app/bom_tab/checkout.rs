//! What a BOM Studio message does while a branch checkout runs. Every
//! variant is named, so a new one must be classified.
//!
//! Pure view changes (menus, filter, sort, selection, columns, the pane's
//! layout) run: they touch only the tab. A completion of a task started
//! before the switch is held, so its result lands after the checkout. What
//! edits the project, writes a file or the prefs, opens an editor or asks
//! for a build is refused whole; a refusal changes nothing.

use super::edit::EditEvent;
use super::refresh::RefreshMsg;
use super::sourcing::SourcingEvent;
use super::{BomStudioMsg, ExportEvent, TabEvent};
use crate::app::branch_checkout::DuringCheckout;

/// Sort a BOM Studio message while a checkout runs.
pub(crate) fn bom_studio_during_checkout(message: &BomStudioMsg) -> DuringCheckout {
    match message {
        BomStudioMsg::Tab { event, .. } => tab_during_checkout(event),
        BomStudioMsg::Refresh(refresh) => match refresh {
            RefreshMsg::Pressed(_) => DuringCheckout::Refuse,
            RefreshMsg::Finished { .. } | RefreshMsg::Reloaded(_) => DuringCheckout::Hold,
        },
        BomStudioMsg::Built { .. } => DuringCheckout::Hold,
        BomStudioMsg::Export(export) => export_during_checkout(export),
    }
}

fn tab_during_checkout(event: &TabEvent) -> DuringCheckout {
    match event {
        TabEvent::VariantMenuToggled
        | TabEvent::CurrencyMenuToggled
        | TabEvent::FilterEdited(_)
        | TabEvent::FilterPicked(_)
        | TabEvent::FilterCleared
        | TabEvent::FilterFocusRequested
        | TabEvent::HeaderPressed(_)
        | TabEvent::LineSelected(_)
        | TabEvent::LineToggled(_)
        | TabEvent::LineChecked(_)
        | TabEvent::AllChecked
        | TabEvent::SelectionMoved { .. }
        | TabEvent::SelectionToggled
        | TabEvent::ColumnsMenuToggled
        | TabEvent::ColumnToggled(_)
        | TabEvent::ColumnsReset
        | TabEvent::ColumnGripPressed(_)
        | TabEvent::ColumnDropped(_) => DuringCheckout::Run,
        // A pick asks for a build; the two numbers edit the project;
        // the column preset is a file; cross-probe opens a sheet.
        TabEvent::VariantPicked(_)
        | TabEvent::CurrencyPicked(_)
        | TabEvent::BuildQtyEdited(_)
        | TabEvent::OverageEdited(_)
        | TabEvent::ColumnPresetRequested
        | TabEvent::CrossProbeRequested(_) => DuringCheckout::Refuse,
        TabEvent::Edit(edit) => edit_during_checkout(edit),
        TabEvent::Sourcing(sourcing) => sourcing_during_checkout(sourcing),
    }
}

/// Hovering, the row menu and the ways out of an edit run; starting or
/// finishing an edit, an approved list or a review is refused.
fn edit_during_checkout(event: &EditEvent) -> DuringCheckout {
    match event {
        EditEvent::Hovered(_)
        | EditEvent::MenuOpened(_)
        | EditEvent::MenuClosed
        | EditEvent::MpnCopied(_)
        | EditEvent::Cancelled
        | EditEvent::AddCancelled
        | EditEvent::ReviewClosed
        | EditEvent::SelectionCleared
        | EditEvent::MoveListCancelled => DuringCheckout::Run,
        EditEvent::Started { .. }
        | EditEvent::Typed(_)
        | EditEvent::Committed
        | EditEvent::AddRequested(_)
        | EditEvent::ApprovedShown(_)
        | EditEvent::FindRequested(_)
        | EditEvent::CrossProbeRequested(_)
        | EditEvent::AddModeChanged(_)
        | EditEvent::AddQueryEdited(_)
        | EditEvent::AddTicked(_)
        | EditEvent::AddConfirmed
        | EditEvent::ProposalAccepted(_)
        | EditEvent::ProposalRejected(_)
        | EditEvent::AcceptAll
        | EditEvent::MoveListRequested(_)
        | EditEvent::ListMoved { .. } => DuringCheckout::Refuse,
        // A search started before the switch lands after it.
        EditEvent::AddAnswered { .. } | EditEvent::ReviewAnswered { .. } => DuringCheckout::Hold,
    }
}

/// The mode, the grip, the price breaks, the divider and the pane's
/// collapse run; every pick, drop, removal and overage edit changes the
/// project and is refused.
fn sourcing_during_checkout(event: &SourcingEvent) -> DuringCheckout {
    match event {
        SourcingEvent::ModePicked(_)
        | SourcingEvent::PartGripPressed { .. }
        | SourcingEvent::BreaksToggled
        | SourcingEvent::DividerPressed
        | SourcingEvent::DividerMoved(_)
        | SourcingEvent::DividerReleased
        | SourcingEvent::PaneToggled => DuringCheckout::Run,
        SourcingEvent::RulePicked { .. }
        | SourcingEvent::CellPicked { .. }
        | SourcingEvent::PartDropped { .. }
        | SourcingEvent::PartRemoved { .. }
        | SourcingEvent::CheapestPickRequested
        | SourcingEvent::PreferredPicked { .. }
        | SourcingEvent::LineOverageEdited { .. } => DuringCheckout::Refuse,
    }
}

/// The popover runs; a file to write or a dialog to open is refused; the
/// answer of the open dialog and the file it read are held.
fn export_during_checkout(event: &ExportEvent) -> DuringCheckout {
    match event {
        ExportEvent::MenuToggled { .. } | ExportEvent::AlternatesPicked { .. } => {
            DuringCheckout::Run
        }
        ExportEvent::FileRequested { .. }
        | ExportEvent::FilePicked { .. }
        | ExportEvent::SnapshotOpenRequested => DuringCheckout::Refuse,
        ExportEvent::SnapshotPicked(_) | ExportEvent::SnapshotRead { .. } => DuringCheckout::Hold,
    }
}
