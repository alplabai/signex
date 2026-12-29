//! How objects of a sheet turn and mirror. The rotate and mirror rows have no
//! operands yet: the window hands the objects, the "keep wires" choice and
//! its grid. A lone symbol (with or without its own texts) turns in place
//! about its own origin; any other selection turns about its centre, moved to
//! the grid, as one engine command.

use signex_engine::{Command, Engine, MirrorAxis, SelectionTransform};
use signex_types::schematic::{Point, SelectedItem, SelectedKind};

/// The one command that does `transform` to `items`; `None` when there is
/// nothing to turn. An object that cannot turn is left in: the engine refuses
/// the whole command and names it.
pub(crate) fn transform_command(
    engine: &Engine,
    items: &[SelectedItem],
    transform: SelectionTransform,
    keep_wires: bool,
    grid_mm: f64,
) -> Option<Command> {
    if let Some(part) = lone_symbol(engine, items) {
        let with_texts = placed_texts_command(engine, part, transform, keep_wires);
        return with_texts.or_else(|| Some(in_place(vec![part], transform, keep_wires)));
    }
    // An entry turns about its bus end, so it stays on its bus.
    if engine.selection_is_single_bus_entry(items)
        || (!matches!(transform, SelectionTransform::Mirror(_)) && only_part_texts(engine, items))
    {
        return Some(in_place(items.to_vec(), transform, keep_wires));
    }
    about_centre(engine, items, transform, keep_wires, grid_mm)
}

/// The command that turns or mirrors the one part `item` about its own origin
/// when its texts stand where the user put them (#4070), so they go round with
/// it as a selection's do; `None` for any other part, whose texts the engine
/// autoplaces. A power port's text is fixed to the port.
pub(crate) fn placed_texts_command(
    engine: &Engine,
    item: SelectedItem,
    transform: SelectionTransform,
    keep_wires: bool,
) -> Option<Command> {
    let part = (engine.document().symbols.iter())
        .find(|s| s.uuid == item.uuid && s.fields_user_placed && !s.is_power)?;
    Some(Command::TransformSelection {
        items: vec![item],
        centre: part.position,
        transform,
        keep_wires,
    })
}

/// `items`, each turned about its own origin. The engine's angle is
/// counter-clockwise on screen for every symbol (it compensates for
/// mirroring), so clockwise is -90.
fn in_place(items: Vec<SelectedItem>, transform: SelectionTransform, keep_wires: bool) -> Command {
    let turn = |items, angle_degrees| Command::RotateSelection {
        items,
        angle_degrees,
        keep_wires,
    };
    match transform {
        SelectionTransform::RotateClockwise => turn(items, -90.0),
        SelectionTransform::RotateCounterclockwise => turn(items, 90.0),
        SelectionTransform::Mirror(axis) => Command::MirrorSelection {
            items,
            axis,
            keep_wires,
        },
    }
}

/// `items` turned about the centre of their box, moved to a pivot
/// ([`grid_pivot`]) that keeps on-grid pins, wire ends and labels on the
/// grid; one anchor (a lone label, note, junction...) turns in place.
fn about_centre(
    engine: &Engine,
    items: &[SelectedItem],
    transform: SelectionTransform,
    keep_wires: bool,
    grid_mm: f64,
) -> Option<Command> {
    if items.is_empty() {
        return None;
    }
    let centre = match engine.selection_centre(items) {
        // Nothing here can turn: the engine names what blocks it.
        None => Point::new(0.0, 0.0),
        Some(centre) if engine.selection_anchor_count(items) == 1 => centre,
        Some(centre) => grid_pivot(centre, transform, grid_mm),
    };
    Some(Command::TransformSelection {
        items: items.to_vec(),
        centre,
        transform,
        keep_wires,
    })
}

/// The symbol of `items` when that is all they are: one symbol, optionally
/// with its own designator, value and parameter texts (box-select and lasso
/// pick those up with it, #4070). About a centre moved to the grid an
/// off-grid symbol would shift.
fn lone_symbol(engine: &Engine, items: &[SelectedItem]) -> Option<SelectedItem> {
    let mut symbols = items.iter().filter(|i| i.kind == SelectedKind::Symbol);
    let symbol = *symbols.next()?;
    if symbols.next().is_some() {
        return None;
    }
    let sheet = engine.document();
    let only_own_fields = (items.iter()).all(|i| sheet.part_of_item(i) == Some(symbol.uuid));
    (only_own_fields && engine.selection_is_single_symbol(&[symbol])).then_some(symbol)
}

/// Whether `items` are only part texts (designators, values, parameter
/// texts, #4070): each turns on its own, in place, as the text's own turn,
/// not about a centre (`TransformSelection` leaves a text alone). A power
/// port's text is fixed to the port, so a selection holding one is not.
fn only_part_texts(engine: &Engine, items: &[SelectedItem]) -> bool {
    let symbols = &engine.document().symbols;
    let is_port = |id| symbols.iter().any(|s| s.uuid == id && s.is_power);
    !items.is_empty()
        && items.iter().all(|i| match i.kind {
            SelectedKind::SymbolRefField | SelectedKind::SymbolValField => !is_port(i.uuid),
            SelectedKind::SymbolParamField => true,
            _ => false,
        })
}

/// A pivot near `centre` about which `transform` maps grid points to grid
/// points, so an on-grid selection stays on the grid without drifting.
///
/// The bounding-box centre of on-grid points lies on the half-grid lattice.
/// A mirror about a half-grid line keeps grid points on the grid, so the
/// mirrored coordinate is only snapped to the half grid (exact for on-grid
/// selections, so repeated mirrors cancel). A quarter turn keeps grid
/// points on the grid when both pivot coordinates are whole grid steps or
/// both are half steps; a centre that mixes the two (an odd-by-even box) has
/// no drift-free pivot, so its y is moved half a step down.
fn grid_pivot(centre: Point, transform: SelectionTransform, grid: f64) -> Point {
    if !grid.is_finite() || grid <= 0.0 {
        return centre;
    }
    let half = grid / 2.0;
    let steps = |v: f64| (v / half).round();
    match transform {
        // `Vertical` flips y (top-bottom), `Horizontal` flips x.
        SelectionTransform::Mirror(MirrorAxis::Vertical) => {
            Point::new(centre.x, steps(centre.y) * half)
        }
        SelectionTransform::Mirror(MirrorAxis::Horizontal) => {
            Point::new(steps(centre.x) * half, centre.y)
        }
        SelectionTransform::RotateClockwise | SelectionTransform::RotateCounterclockwise => {
            let (u, mut v) = (steps(centre.x), steps(centre.y));
            if (u + v).rem_euclid(2.0) != 0.0 {
                v += 1.0;
            }
            Point::new(u * half, v * half)
        }
    }
}
