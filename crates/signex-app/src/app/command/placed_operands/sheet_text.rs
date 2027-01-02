//! The size of a sheet symbol's name or file name, or of a sheet entry
//! (#4400), as the Properties Size row sets it. `set_object_text` sets their
//! fonts in the core (`state/commands/sheet_text_fonts.rs`).

use signex_engine::{Command, TextTarget};

use super::text::apply_placed_edits;
use super::{PlacedRefusal, end_parameter_typing_run};
use crate::app::Signex;

/// Set the size of the sheet text `target`, `None` back to the default: one
/// undo step. The Properties Size row sets it here.
pub(crate) fn set_sheet_text_size(
    app: &mut Signex,
    target: TextTarget,
    size: Option<f64>,
) -> Result<(), PlacedRefusal> {
    end_parameter_typing_run(app);
    let applied = apply_placed_edits(app, vec![Command::SetSheetTextSize { target, size }]);
    end_parameter_typing_run(app);
    applied
}
