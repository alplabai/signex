//! The one write of the editing and output settings Preferences Save commits
//! (#4201): the annotate scope, the not-fitted cross-out, the PCB dimension
//! defaults and the paste designators default. A Save hands over the values
//! of this form only; the other `CoreSettings` fields (the undo depth, the
//! chosen rule profile) are left as they are, so a change of one of them made
//! while Preferences was open survives the Save.

use signex_types::paste_designators::PasteDesignators;
use signex_types::pcb_dimension_style::DimensionDefaults;
use signex_types::project::AnnotateUndo;

use super::DocumentState;

/// The dimension defaults of a form were not values a dimension could have
/// (`DimensionDefaults::is_sound`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UnsoundDimensionDefaults;

/// The values of the Preferences form that `CoreSettings` holds, checked
/// before the core takes them. The fields are private: the only way to
/// build one is [`EditingSettings::new`].
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EditingSettings {
    annotate_undo: AnnotateUndo,
    cross_out_not_fitted: bool,
    pcb_dimension_defaults: DimensionDefaults,
    paste_designators: PasteDesignators,
}

impl EditingSettings {
    /// The values of one Save. `Err` when the dimension defaults are not
    /// sound; nothing is built then.
    pub(crate) fn new(
        annotate_undo: AnnotateUndo,
        cross_out_not_fitted: bool,
        pcb_dimension_defaults: DimensionDefaults,
        paste_designators: PasteDesignators,
    ) -> Result<Self, UnsoundDimensionDefaults> {
        if !pcb_dimension_defaults.is_sound() {
            return Err(UnsoundDimensionDefaults);
        }
        Ok(Self {
            annotate_undo,
            cross_out_not_fitted,
            pcb_dimension_defaults,
            paste_designators,
        })
    }
}

impl DocumentState {
    /// Take the values of one Preferences Save. Exactly these four fields of
    /// `settings` change.
    pub(crate) fn commit_editing_settings(&mut self, values: EditingSettings) {
        let settings = &mut self.settings;
        settings.annotate_undo = values.annotate_undo;
        settings.cross_out_not_fitted = values.cross_out_not_fitted;
        settings.pcb_dimension_defaults = values.pcb_dimension_defaults;
        settings.paste_designators = values.paste_designators;
    }
}
