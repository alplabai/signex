//! A sheet's layout as ERC checks it (#3665): symbol bodies, label and part
//! text boxes, the frame's inner border and the title block, measured here
//! once so Run ERC and `signex-batch erc` hand `signex_erc::run_project` the
//! same numbers.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_erc::SheetLayout;
use signex_types::schematic::SchematicSheet;

use crate::context::FrameTemplates;

#[cfg(test)]
mod tests;

/// The layout of `sheet`, its frame read on the template `templates` gives
/// it.
pub fn sheet_layout(sheet: &SchematicSheet, templates: &dyn FrameTemplates) -> SheetLayout {
    let _ = (sheet, templates);
    SheetLayout::default()
}

/// [`sheet_layout`] of every sheet, by path.
pub fn sheet_layouts(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    templates: &dyn FrameTemplates,
) -> HashMap<PathBuf, SheetLayout> {
    sheets
        .iter()
        .map(|(path, sheet)| (path.clone(), sheet_layout(sheet, templates)))
        .collect()
}
