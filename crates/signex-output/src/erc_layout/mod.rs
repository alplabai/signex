//! A sheet's layout as ERC checks it (#3665): symbol bodies, label and part
//! text boxes, the frame's inner border and the title block, measured here
//! once so Run ERC and `signex-batch erc` hand `signex_erc::run_project` the
//! same numbers.
//!
//! Bodies are `body_bounds`; text boxes are placed as the exported page
//! places the text and measured with the bundled faces' own glyph widths
//! (`svg::layout_text`), never an installed font, so every machine agrees.
//! The frame is read where `template::lower_sheet_frame` draws it, on the
//! template the caller says the sheet draws with (the standard one for a
//! sheet that names none): Run ERC the one on screen, `signex-batch erc` the
//! one it can read (`FrameSet::known_for_sheet`). A border or title block
//! the sheet does not draw, or a template the run cannot read, is `None`.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;

use signex_erc::{LayoutText, SheetLayout};
use signex_types::schematic::{SchematicSheet, body_bounds};

use crate::template::{FrameAreas, Template, frame_areas};

mod border_objects;
pub use border_objects::{BorderObject, border_objects};

#[cfg(test)]
mod parameter_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod transform_tests;

/// The template a sheet's frame is checked on; `None` when the run cannot
/// know it, which leaves the sheet without a border or title block.
pub type FrameTemplateOf<'t> = &'t dyn Fn(&SchematicSheet) -> Option<Cow<'t, Template>>;

/// The layout of `sheet`, its frame read on `template`.
pub fn sheet_layout(sheet: &SchematicSheet, template: Option<&Template>) -> SheetLayout {
    let mut layout = border_layout(sheet);
    for sym in &sheet.symbols {
        let fields = [
            (LayoutText::Reference, crate::svg::reference_box(sheet, sym)),
            (LayoutText::Value, crate::svg::value_box(sheet, sym)),
        ];
        for (which, text) in fields {
            if let Some(text) = text {
                layout.text_boxes.insert((sym.uuid, which), text);
            }
        }
        // Shown parameter texts are measured as the value is (#4070).
        for field in &sym.field_texts {
            if let Some(text) = crate::svg::parameter_box(sheet, sym, field) {
                let which = LayoutText::Parameter(field.uuid);
                layout.text_boxes.insert((sym.uuid, which), text);
            }
        }
    }
    let frame = template.map_or_else(FrameAreas::default, |t| frame_of(sheet, t));
    layout.inner_border = frame.inner_border;
    layout.title_block = frame.title_block;
    layout
}

/// The part of [`sheet_layout`] the border test reads (#3859): the symbol
/// bodies and the labels' text boxes, without the parts' reference and
/// value boxes or the frame. The off-sheet cue measures this on every edit.
fn border_layout(sheet: &SchematicSheet) -> SheetLayout {
    let mut layout = SheetLayout::default();
    for sym in &sheet.symbols {
        if let Some(lib) = sheet.resolve_lib_symbol(sym)
            && let Some(body) = body_bounds(&lib, sym)
        {
            layout.symbol_bodies.insert(sym.uuid, body);
        }
    }
    for label in &sheet.labels {
        let text = crate::svg::label_box(sheet, label);
        layout
            .text_boxes
            .insert((label.uuid, LayoutText::Label), text);
    }
    layout
}

/// [`sheet_layout`] of every sheet, by path, each on the template
/// `template_of` gives it.
pub fn sheet_layouts(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    template_of: FrameTemplateOf<'_>,
) -> HashMap<PathBuf, SheetLayout> {
    sheets
        .iter()
        .map(|(path, sheet)| {
            let template = template_of(sheet);
            (path.clone(), sheet_layout(sheet, template.as_deref()))
        })
        .collect()
}

/// The inner border `template` draws for `sheet`, the corner sheet keepouts
/// are measured from (#3666); `None` when the sheet draws no border.
pub fn sheet_inner_border(
    sheet: &SchematicSheet,
    template: &Template,
) -> Option<signex_types::schematic::Aabb> {
    frame_of(sheet, template).inner_border
}

/// The border and title block `template` draws for `sheet`, as the sheet's
/// own frame settings show them on its paper.
fn frame_of(sheet: &SchematicSheet, template: &Template) -> FrameAreas {
    let (frame, title_block) = template.sheet_frame(&sheet.frame);
    let (width_mm, height_mm) = sheet.paper_mm();
    frame_areas(width_mm, height_mm, &frame, title_block)
}
