//! The sheet frame, zone markers and title block a viewed sheet shows: the
//! lowering the editor and the PDF use, with the sheet's own title block.

use signex_output::template::{FramePrimitive, lower_sheet_frame, sheet_frame as template_for};
use signex_types::schematic::SchematicSheet;

use crate::canvas::SpecialStrings;

/// The frame primitives of `sheet`, in sheet mm. The viewer holds no project,
/// so `${TOKEN}`s resolve from the sheet's title block and variables only.
pub(super) fn sheet_frame(sheet: &SchematicSheet) -> Vec<FramePrimitive> {
    let template = template_for(None, sheet.page_template.as_deref());
    let (frame, title_block) = template.sheet_frame(&sheet.frame);
    let mut metadata = signex_output::context::export_metadata(None, &sheet.title_block);
    metadata.sheet_variables = sheet.variables.clone();
    let special = SpecialStrings {
        metadata,
        // The viewer is handed a sheet, not its file: no name or path, and the
        // sheet counts as the one sheet of its own project, as a lone loose
        // sheet does in the editor.
        path: std::path::PathBuf::new(),
        filename: String::new(),
        sheet_name: String::new(),
        sheet_number: Some(1),
        sheet_count: 1,
    };
    let (w, h) = sheet.paper_mm();
    lower_sheet_frame(w, h, &frame, title_block, |text| special.resolve(text))
}
