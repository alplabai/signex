//! The curve shapes of the symbol body placed from their geometry (#2838):
//! the Bezier tool's last click makes the graphic with the rules the
//! `symbol_draw_*` commands are planned by (`crate::app::symbol_edit`) and
//! pushes it as every tool's click does, so a shape placed by a command is
//! the shape the clicks place.

use signex_library::SymbolGraphicKind;

use super::{SymEditor, place_graphic};
use crate::app::symbol_edit::{ShapeRefusal, curve_graphic};

/// One click of the Bezier gesture. The fourth takes the stash and places
/// the curve as a single undo step; four clicks on one point place nothing,
/// as a degenerate polygon does.
pub(super) fn bezier_click(editor: &mut SymEditor, x: f64, y: f64) {
    editor.gui.polygon_vertices.push((x, y));
    let &[a, b, c, d] = editor.gui.polygon_vertices.as_slice() else {
        editor.gui.canvas_cache.clear();
        return;
    };
    editor.gui.polygon_vertices.clear();
    let points = [a, b, c, d].map(|(x, y)| [x, y]);
    if place_shape(editor, SymbolGraphicKind::Bezier { points }).is_err() {
        editor.gui.canvas_cache.clear();
    }
}

/// Place the curve `kind` on the symbol as one undo step. Refused, with
/// nothing changed, for another kind or a shape that draws nothing.
pub(super) fn place_shape(
    editor: &mut SymEditor,
    kind: SymbolGraphicKind,
) -> Result<(), ShapeRefusal> {
    let graphic = curve_graphic(&editor.draft, kind)?;
    place_graphic(editor, graphic);
    Ok(())
}
