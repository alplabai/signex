//! A sheet's layout as ERC checks it (#3665): symbol bodies, label and part
//! text boxes, the frame's inner border and the title block, measured here
//! once so Run ERC and `signex-batch erc` hand `signex_erc::run_project` the
//! same numbers.
//!
//! Bodies are `body_bounds`; text boxes are placed as the exported page
//! places the text and measured with the bundled faces' own glyph widths
//! (`svg::layout_text`), never an installed font, so every machine agrees.
//! The frame is read where `template::lower_sheet_frame` draws it. A sheet
//! that names no template has no border or title block to check against.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_erc::{LayoutText, SheetLayout};
use signex_types::schematic::{SchematicSheet, body_bounds};

use crate::context::FrameTemplates;
use crate::template::{FrameAreas, frame_areas};

#[cfg(test)]
mod tests;

/// The layout of `sheet`, its frame read on the template `templates` gives
/// it.
pub fn sheet_layout(sheet: &SchematicSheet, templates: &dyn FrameTemplates) -> SheetLayout {
    let mut layout = SheetLayout::default();
    for sym in &sheet.symbols {
        if let Some(lib) = sheet.resolve_lib_symbol(sym)
            && let Some(body) = body_bounds(&lib, sym)
        {
            layout.symbol_bodies.insert(sym.uuid, body);
        }
        let fields = [
            (LayoutText::Reference, crate::svg::reference_box(sheet, sym)),
            (LayoutText::Value, crate::svg::value_box(sheet, sym)),
        ];
        for (which, text) in fields {
            if let Some(text) = text {
                layout.text_boxes.insert((sym.uuid, which), text);
            }
        }
    }
    for label in &sheet.labels {
        let text = crate::svg::label_box(sheet, label);
        layout.text_boxes.insert((label.uuid, LayoutText::Label), text);
    }
    let frame = frame_of(sheet, templates);
    layout.inner_border = frame.inner_border;
    layout.title_block = frame.title_block;
    layout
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

/// The border and title block of `sheet`'s template, as its own frame
/// settings show them on its paper; none when it names no template.
fn frame_of(sheet: &SchematicSheet, templates: &dyn FrameTemplates) -> FrameAreas {
    if sheet.page_template.is_none() {
        return FrameAreas::default();
    }
    let template = templates.for_sheet(sheet);
    let (frame, title_block) = template.sheet_frame(&sheet.frame);
    let (width_mm, height_mm) = sheet.paper_mm();
    frame_areas(width_mm, height_mm, &frame, title_block)
}
