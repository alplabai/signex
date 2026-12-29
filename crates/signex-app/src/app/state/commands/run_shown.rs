//! How a run of engine commands on a sheet is shown. A plan of the core says
//! it, and so does a handler the shell still holds.

use signex_i18n_ids::{MessageId, ids};

/// How the run of a handler's commands shows in Messages and in Properties.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RunShown {
    /// The line of one command the engine refuses; several commands always
    /// have the batch's own.
    pub(crate) failure: MessageId,
    /// Whether the canvas draws the selection overlay anew.
    pub(crate) clear_overlay: bool,
    /// Whether Properties takes the selection anew. A placement leaves it.
    pub(crate) update_selection_info: bool,
}

impl RunShown {
    /// An edit from operands.
    pub(crate) const COMMAND: Self = Self {
        failure: ids::NOTICE_EDIT_COMMAND_EXECUTION_FAILED,
        clear_overlay: true,
        update_selection_info: true,
    };
    /// [`Self::COMMAND`] that keeps the drawn overlay.
    pub(crate) const COMMAND_OVERLAY_KEPT: Self = Self {
        clear_overlay: false,
        ..Self::COMMAND
    };
    /// [`Self::COMMAND`] that leaves Properties as it is.
    pub(crate) const COMMAND_PROPERTIES_KEPT: Self = Self {
        update_selection_info: false,
        ..Self::COMMAND
    };
    /// One command, as a click or a Properties row sends it.
    pub(crate) const ONE_EDIT: Self = Self {
        failure: ids::NOTICE_EDIT_COMMAND_FAILED,
        clear_overlay: true,
        update_selection_info: true,
    };
    /// [`Self::ONE_EDIT`] that keeps the drawn overlay.
    pub(crate) const ONE_EDIT_OVERLAY_KEPT: Self = Self {
        clear_overlay: false,
        ..Self::ONE_EDIT
    };
    /// [`Self::ONE_EDIT`] that leaves Properties as it is.
    pub(crate) const ONE_EDIT_PROPERTIES_KEPT: Self = Self {
        update_selection_info: false,
        ..Self::ONE_EDIT
    };
    /// An object of one command placed.
    pub(crate) const PLACED: Self = Self {
        failure: ids::NOTICE_EDIT_COMMAND_FAILED,
        clear_overlay: false,
        update_selection_info: false,
    };
    /// A part, a power port or the content of a file placed.
    pub(crate) const PLACED_BATCH: Self = Self {
        failure: ids::NOTICE_EDIT_COMMAND_EXECUTION_FAILED,
        clear_overlay: false,
        update_selection_info: false,
    };
}
