//! `rotate_clockwise document=.. ids=<objects>` and its siblings (#2326): the
//! objects `ids` names, by uuid, on an open sheet, or the footprints on an
//! open board, turned, mirrored or flipped as one undo step; never the
//! person's selection. On a sheet a lone symbol (with or without its own
//! texts) turns in place about its own origin; any other list turns about its
//! centre, moved to the grid, as one engine command.

use std::collections::BTreeSet;
use std::path::Path;

use signex_engine::pcb::placement::{self, PlacementTransform};
use signex_engine::{Command, Engine, MirrorAxis, SelectionTransform};
use signex_i18n_ids::ids;
use signex_types::pcb::PcbBoard;
use signex_types::schematic::{Point, SelectedItem, SelectedKind};

use super::align::{keeps_wires, sheet_grid_mm};
use super::selection::{answer_passing_over, refuse_given};
use super::sheet_targets::{footprint_targets, named_items, named_targets, names_where};
use super::{
    AskedAs, BoardAnswer, BoardPlan, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer,
    SheetPlan,
};
use crate::app::core::locked_items::locked_items_pruned;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

/// A turn or a mirror: what it is on a sheet and on a board. The board's y
/// axis points down the screen, so a model turn of +90° is clockwise there.
struct Turn {
    on_sheet: SelectionTransform,
    on_board: PlacementTransform,
}

const CLOCKWISE: Turn = Turn {
    on_sheet: SelectionTransform::RotateClockwise,
    on_board: PlacementTransform::Rotate { quarter_turns: 1 },
};
const COUNTERCLOCKWISE: Turn = Turn {
    on_sheet: SelectionTransform::RotateCounterclockwise,
    on_board: PlacementTransform::Rotate { quarter_turns: -1 },
};
const LEFT_RIGHT: Turn = Turn {
    on_sheet: SelectionTransform::Mirror(MirrorAxis::Horizontal),
    on_board: PlacementTransform::FlipLeftRight,
};
const TOP_BOTTOM: Turn = Turn {
    on_sheet: SelectionTransform::Mirror(MirrorAxis::Vertical),
    on_board: PlacementTransform::FlipTopBottom,
};

impl DocumentState {
    pub(super) fn plan_rotate_clockwise(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_turn(call, operands, &CLOCKWISE)
    }

    pub(super) fn plan_rotate_counterclockwise(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_turn(call, operands, &COUNTERCLOCKWISE)
    }

    /// `mirror_x`: left to right.
    pub(super) fn plan_mirror_x(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_turn(call, operands, &LEFT_RIGHT)
    }

    /// `mirror_y`: top to bottom.
    pub(super) fn plan_mirror_y(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_turn(call, operands, &TOP_BOTTOM)
    }

    /// `flip_selection`: footprints to the other side; a sheet has none.
    pub(super) fn plan_flip_selection(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_on_sheet_or_board(
            call,
            ids::ARRANGE_DOCUMENT_NOT_OPEN,
            |_, _| Err("a sheet has no other side; name a board".to_string().into()),
            |board, path| turn_on_board(board, path, operands, LEFT_RIGHT.on_board),
        )
    }

    fn plan_turn(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
        turn: &Turn,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_on_sheet_or_board(
            call,
            ids::ARRANGE_DOCUMENT_NOT_OPEN,
            |engine, path| turn_on_sheet(engine, path, operands, turn.on_sheet),
            |board, path| turn_on_board(board, path, operands, turn.on_board),
        )
    }
}

/// Turn the objects named on the sheet at `path`. A locked object stays and
/// is named; when all are, or one cannot turn, the run refuses, as for a
/// person. How an agent's call should take a locked one is asked (#2326), and
/// here is the one place to change it.
fn turn_on_sheet(
    engine: &Engine,
    path: &Path,
    operands: &OperandValues,
    transform: SelectionTransform,
) -> Result<SheetPlan, PlanRefusal> {
    refuse_given(operands, &["snap"], "a sheet")?;
    let targets = named_targets(operands);
    let items = named_items(engine, &targets)?;
    let grid_mm = sheet_grid_mm(engine, operands);
    let command = transform_command(engine, &items, transform, keeps_wires(operands), grid_mm);
    let commands: Vec<Command> = command.into_iter().collect();
    let (_, mut skipped) = locked_items_pruned(engine, commands.clone());
    skipped.extend(names_where(&targets, &items, |item| {
        stays_in_turn(engine, &items, item, transform)
    }));
    Ok(SheetPlan {
        sheet: path.to_path_buf(),
        commands,
        answer: SheetAnswer::Planned(answer_passing_over(path, &targets, &skipped)),
        shown: RunShown::ONE_EDIT,
        asked: AskedAs::Click,
        notices: Vec::new(),
    })
}

/// Whether `item`, one of `items`, is left as it is by [`transform_command`]:
/// it has no point to turn about. A text of a part goes with its part, and
/// turns in place when only texts are named.
fn stays_in_turn(
    engine: &Engine,
    items: &[SelectedItem],
    item: &SelectedItem,
    transform: SelectionTransform,
) -> bool {
    let is_text = matches!(
        item.kind,
        SelectedKind::SymbolRefField
            | SelectedKind::SymbolValField
            | SelectedKind::SymbolParamField
    );
    if !is_text {
        return engine.selection_anchor_count(&[*item]) == 0;
    }
    let part = engine.document().part_of_item(item);
    let with_part = (items.iter()).any(|i| i.kind == SelectedKind::Symbol && Some(i.uuid) == part);
    !with_part && !turns_texts_in_place(engine, items, transform)
}

/// Turn or flip the footprints named on the board at `path` about their
/// centre, on the board's grid unless `snap` is false. An unknown or a locked
/// one refuses the whole command, in the placement's words.
fn turn_on_board(
    board: &PcbBoard,
    path: &Path,
    operands: &OperandValues,
    transform: PlacementTransform,
) -> Result<BoardPlan, PlanRefusal> {
    refuse_given(operands, &["keep_wires", "grid_spacing"], "a board")?;
    let targets = footprint_targets(operands)?;
    let footprints: BTreeSet<_> = targets.iter().copied().collect();
    let on_grid = !matches!(operands.get("snap"), Some(OperandValue::Bool(false)));
    let commands = placement::transform_commands_with(board, &footprints, transform, on_grid)
        .map_err(|refusal| refusal.to_string())?;
    Ok(BoardPlan {
        board: path.to_path_buf(),
        commands,
        label: None,
        refused_as: None,
        logs_refusal: false,
        notices: Vec::new(),
        answer: BoardAnswer::Planned(answer_passing_over(path, targets, &[])),
    })
}

/// The one command that does `transform` to `items`; `None` when there is
/// nothing to turn. An object that cannot turn is left in: the engine refuses
/// the whole command and names it.
fn transform_command(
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
    if engine.selection_is_single_bus_entry(items) || turns_texts_in_place(engine, items, transform)
    {
        return Some(in_place(items.to_vec(), transform, keep_wires));
    }
    about_centre(engine, items, transform, keep_wires, grid_mm)
}

/// The command that turns or mirrors the one part `item` about its own origin
/// when its texts stand where the user put them (#4070), so they go round with
/// it as a selection's do; `None` for any other part, whose texts the engine
/// autoplaces. A power port's text is fixed to the port.
fn placed_texts_command(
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

/// Whether `transform` turns each of `items`, all part texts, in place: a
/// quarter turn does, a mirror leaves a text alone.
fn turns_texts_in_place(
    engine: &Engine,
    items: &[SelectedItem],
    transform: SelectionTransform,
) -> bool {
    !matches!(transform, SelectionTransform::Mirror(_)) && only_part_texts(engine, items)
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
