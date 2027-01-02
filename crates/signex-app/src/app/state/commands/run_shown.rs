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
    /// Whether the sheet's fonts are checked after the run, also when it
    /// changed nothing: a family, or its bold, that a text asks for and
    /// nothing holds is then said in Messages.
    pub(crate) checks_fonts: bool,
    /// Whether a placed part that the sheet has in another version is said in
    /// Messages.
    pub(crate) warns_of_versions: bool,
}

impl RunShown {
    /// An edit from operands.
    pub(crate) const COMMAND: Self = Self {
        failure: ids::NOTICE_EDIT_COMMAND_EXECUTION_FAILED,
        clear_overlay: true,
        update_selection_info: true,
        checks_fonts: false,
        warns_of_versions: false,
    };
    /// [`Self::COMMAND`] that sets the font, bold or italic of a text.
    pub(crate) const COMMAND_FONTS_CHECKED: Self = Self {
        checks_fonts: true,
        ..Self::COMMAND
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
        checks_fonts: false,
        warns_of_versions: false,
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
        checks_fonts: false,
        warns_of_versions: false,
    };
    /// A part, a power port or the content of a file placed.
    pub(crate) const PLACED_BATCH: Self = Self {
        failure: ids::NOTICE_EDIT_COMMAND_EXECUTION_FAILED,
        clear_overlay: false,
        update_selection_info: false,
        checks_fonts: false,
        warns_of_versions: false,
    };
    /// [`Self::PLACED_BATCH`], and the sheet's fonts are checked after it.
    pub(crate) const PLACED_BATCH_FONTS_CHECKED: Self = Self {
        checks_fonts: true,
        ..Self::PLACED_BATCH
    };
    /// The parts of a file placed: fonts and part versions are checked.
    pub(crate) const PLACED_BLOCK: Self = Self {
        warns_of_versions: true,
        ..Self::PLACED_BATCH_FONTS_CHECKED
    };
}
