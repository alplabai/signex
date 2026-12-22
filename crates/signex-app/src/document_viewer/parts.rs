//! The library cases of the viewer (#4127): a symbol and a footprint, drawn
//! by the Components panel previews' own drawing (`symbol_canvas::
//! paint_symbol`, `footprint_canvas::paint_footprint`) under the viewer's
//! camera, and read from the text of a library file. Nothing here reads a
//! file: the caller reads it, in a `Task`, and passes its text.

use iced::Rectangle;
use iced::widget::canvas::Frame;
use signex_library::primitive::{FootprintFile, FootprintFileError, SymbolFile, SymbolFileError};
use signex_types::schematic::LibSymbol;
use signex_types::theme::{CanvasColors, theme_tokens};
use uuid::Uuid;

use super::PreviewFootprint;
use super::overlays::theme_of;
use super::program::ViewCamera;
use super::style::SheetStyle;
use crate::canvas::Camera;
use crate::canvas::grid::GRID_SIZES_MM;
use crate::library::editor::footprint::FootprintCanvasState;
use crate::panels::components_panel::details::footprint_canvas::{board_look, paint_footprint};
use crate::panels::components_panel::details::symbol_canvas::{
    SheetGrid, paint_symbol, placed_symbol_bounds, symbol_paper_look,
};

/// The symbols of a `.snxsym` file, from the file's text, in the file's
/// order, for [`super::ViewedDocument::Symbol`]. A file the library refuses
/// to read gives its error.
pub fn symbols_from_file_text(text: &str) -> Result<Vec<LibSymbol>, SymbolFileError> {
    let file = SymbolFile::from_toml_str(text)?;
    Ok(file
        .symbols
        .iter()
        .map(|symbol| symbol.to_lib_symbol(symbol.name.clone()))
        .collect())
}

/// The footprints of a `.snxfpt` file, from the file's text, in the file's
/// order, for [`super::ViewedDocument::Footprint`]. A file the library
/// refuses to read gives its error.
pub fn footprints_from_file_text(text: &str) -> Result<Vec<PreviewFootprint>, FootprintFileError> {
    let file = FootprintFile::from_toml_str(text)?;
    Ok(file
        .footprints
        .iter()
        .map(PreviewFootprint::build)
        .collect())
}

/// What a viewed symbol's fit frames, mm: its body with its pins, placed as
/// the Symbol preview places it.
pub(super) fn symbol_extent(lib: &LibSymbol) -> [f64; 4] {
    let b = placed_symbol_bounds(lib);
    [b.min_x, b.min_y, b.max_x, b.max_y]
}

/// What a viewed footprint's fit frames, mm: its pads, courtyard, silk and
/// fab; `None` for an empty footprint.
pub(super) fn footprint_extent(model: &PreviewFootprint) -> Option<[f64; 4]> {
    model.bbox_mm().map(|(x0, y0, x1, y1)| [x0, y0, x1, y1])
}

/// The highlight boxes of a footprint: its own uuid, the one in its file,
/// names the whole footprint; no other uuid names anything in it.
pub(super) fn footprint_boxes(model: &PreviewFootprint, ids: &[Uuid]) -> Vec<[f64; 4]> {
    if ids.contains(&model.key().0) {
        footprint_extent(model).into_iter().collect()
    } else {
        Vec::new()
    }
}

/// The grid a viewed symbol is drawn over: the editor's default pitch, in
/// the sheet style's grid style.
pub(super) fn symbol_grid(style: SheetStyle) -> SheetGrid {
    SheetGrid {
        visible: true,
        pitch_mm: GRID_SIZES_MM[1],
        style: style.grid_style(),
    }
}

/// Draw `lib` as the Symbol preview draws it, through `camera`.
pub(super) fn paint_viewed_symbol(
    frame: &mut Frame,
    lib: &LibSymbol,
    colors: &CanvasColors,
    style: SheetStyle,
    camera: ViewCamera,
) {
    let size = frame.size();
    let look = symbol_paper_look(colors, symbol_grid(style), 1.0);
    let camera = Camera {
        offset: camera.offset,
        scale: camera.scale,
    };
    paint_symbol(frame, lib, colors, &look, &camera, size);
}

/// Draw `model` as the footprint preview draws it, on the board ground of
/// the theme `colors` belong to, through `camera`.
pub(super) fn paint_viewed_footprint(
    frame: &mut Frame,
    model: &PreviewFootprint,
    colors: &CanvasColors,
    camera: ViewCamera,
) {
    let area = Rectangle::with_size(frame.size());
    let camera = FootprintCanvasState::with_view(camera.scale, camera.offset);
    let ground = board_look(&theme_tokens(theme_of(colors)));
    paint_footprint(frame, model, &camera, area, Some(ground));
}
