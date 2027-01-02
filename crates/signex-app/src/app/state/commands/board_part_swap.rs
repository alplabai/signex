//! `swap_pins document=<board> (ids=.. | designator=..) pins=a,b` and
//! `swap_gates document=<board> (ids=.. | designator=..) units=a,b` (#2410):
//! two pins of a component, or every pin of two of its gates, trade nets on
//! the board and the linked schematic part follows, as one undo step across
//! both. Which pins and gates may trade is the part's own rule
//! (`signex_types::part_swap`). Rules: `docs/PCB_TOOLS.md`, "Pin and gate
//! swap".

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::part_swap::{self, PlacedPin};
use signex_engine::pcb::pad_swap::{self, PadNetChange, PadSwap, SwapKind};
use signex_engine::pcb::{BoardCommand, placement};
use signex_i18n_ids::{MessageId, Translatable, command_ids, ids};
use signex_types::pcb::{PcbBoard, SymbolLink};
use signex_types::schematic::{LibSymbol, SchematicSheet, Symbol};
use uuid::Uuid;

use super::part_members::{pair, unit_pair};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::call_context::LinkedSheet;
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

/// What a swap trades.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SwapRequest {
    /// Two pins, by pad number.
    Pins(String, String),
    /// Two gates, by unit number.
    Gates(u32, u32),
    /// The gates the two pins (pad numbers) belong to.
    GatesOfPins(String, String),
}

impl SwapRequest {
    pub(crate) const fn kind(&self) -> SwapKind {
        match self {
            Self::Pins(..) => SwapKind::Pins,
            Self::Gates(..) | Self::GatesOfPins(..) => SwapKind::Gates,
        }
    }
}

/// Both halves of a swap, run as one undo step.
#[derive(Debug)]
pub(crate) struct PartSwapPlan {
    pub(crate) board: PathBuf,
    pub(crate) designator: String,
    pub(crate) kind: SwapKind,
    /// The two pad numbers, or the two unit numbers.
    pub(crate) swapped: [String; 2],
    /// None when the pads already share their nets: then nothing is run, on
    /// the sheet neither.
    pub(crate) commands: Vec<BoardCommand>,
    changes: Vec<PadNetChange>,
    /// The sheet that follows, as the swap leaves it, when it has anything to
    /// rewire.
    pub(crate) sheet: Option<(PathBuf, Box<SchematicSheet>)>,
}

impl PartSwapPlan {
    /// What the command answers once the swap has landed: each pad whose net
    /// changed and the sheet that followed.
    pub(crate) fn answer(&self) -> Value {
        let runs = !self.commands.is_empty();
        let pads: Vec<Value> = (self.changes.iter().filter(|_| runs))
            .map(|change| json!({ "pad": change.pad, "from": change.from, "to": change.to }))
            .collect();
        let sheet =
            (self.sheet.as_ref().filter(|_| runs)).map(|(path, _)| path.display().to_string());
        json!({
            "document": self.board.display().to_string(),
            "designator": self.designator,
            "kind": match self.kind {
                SwapKind::Pins => "pins",
                SwapKind::Gates => "gates",
            },
            "swapped": self.swapped,
            "pads": pads,
            "sheet": sheet,
        })
    }

    /// The line Messages gets once the swap has landed.
    pub(crate) fn notice(&self) -> Notice {
        let id = match (self.kind, self.commands.is_empty()) {
            (SwapKind::Pins, true) => ids::PCB_PART_SWAP_NOTHING,
            (SwapKind::Gates, true) => ids::PCB_GATES_SWAP_NOTHING,
            (SwapKind::Pins, false) => ids::PCB_PINS_SWAPPED,
            (SwapKind::Gates, false) => ids::PCB_GATES_SWAPPED,
        };
        let [a, b] = &self.swapped;
        let text = Translatable::new(id)
            .arg("designator", self.designator.as_str())
            .arg("a", a.as_str())
            .arg("b", b.as_str());
        Notice::new(NoticeLevel::Info, text)
    }
}

/// The menu name of the swap's command, which labels its undo step.
pub(crate) const fn swap_label(kind: SwapKind) -> MessageId {
    match kind {
        SwapKind::Pins => command_ids::CMD_MENU_SWAP_PINS,
        SwapKind::Gates => command_ids::CMD_MENU_SWAP_GATES,
    }
}

/// The refusal of a swap the board or the schematic does not take: answered
/// as `why`, and said in Messages under the command's name.
pub(crate) fn swap_refusal(kind: SwapKind, why: String) -> PlanRefusal {
    PlanRefusal::Warned {
        warned_as: Translatable::new(ids::PCB_PART_SWAP_REFUSED)
            .arg("what", Translatable::new(swap_label(kind))),
        reason: why,
    }
}

impl DocumentState {
    pub(super) fn plan_swap_pins(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        // The board menu sends the pad numbers as they are, spaces included.
        let request = pair(operands.get("pins"), "pins", call.from_view)
            .map(|(a, b)| SwapRequest::Pins(a, b));
        planned(self, call, operands, request)
    }

    pub(super) fn plan_swap_gates(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let request = unit_pair(operands.get("units")).map(|(a, b)| SwapRequest::Gates(a, b));
        planned(self, call, operands, request)
    }

    /// Both halves of the swap `request` on `footprint` of `board`, checked:
    /// the part's swap groups, the board's locks and switches, and what
    /// `linked`, the open sheet with the schematic part, can move.
    pub(crate) fn part_swap(
        &self,
        board: &Path,
        footprint: Uuid,
        request: &SwapRequest,
        linked: Option<&LinkedSheet>,
    ) -> Result<PartSwapPlan, String> {
        let part = linked_part(self, board, footprint, linked)?;
        match request {
            SwapRequest::Pins(a, b) => part.pins(a, b),
            SwapRequest::Gates(a, b) => part.gates(*a, *b),
            SwapRequest::GatesOfPins(a, b) => {
                let (gate_a, gate_b) = (part.gate_of(a)?, part.gate_of(b)?);
                if gate_a == gate_b {
                    return Err(format!(
                        "pins {a} and {b} of {} are on one gate; pick a pin of each gate",
                        part.designator
                    ));
                }
                part.gates(gate_a, gate_b)
            }
        }
    }
}

/// The swap the operands ask for. The board, then the pair, then the
/// component are read before the swap itself; what they get wrong is
/// answered and not said in Messages.
fn planned(
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
    request: Result<SwapRequest, String>,
) -> Result<CommandPlan, PlanRefusal> {
    let (path, board) = docs.output_board(call, operands)?;
    let request = request?;
    let footprint = docs.board_component(&path, board, operands)?;
    docs.part_swap(&path, footprint, &request, call.linked_sheet.as_ref())
        .map(CommandPlan::PartSwap)
        .map_err(|why| swap_refusal(request.kind(), why))
}

/// A component and its schematic part on an open sheet.
struct LinkedPart<'a> {
    path: &'a Path,
    board: &'a PcbBoard,
    footprint: Uuid,
    link: &'a SymbolLink,
    designator: String,
    sheet: &'a Path,
    doc: &'a SchematicSheet,
    /// The units of the part placed on the sheet.
    units: Vec<&'a Symbol>,
    first: &'a Symbol,
    lib: Cow<'a, LibSymbol>,
}

/// The component `footprint` of the board at `path` with the schematic part
/// `linked` names, when its sheet takes an edit.
fn linked_part<'a>(
    docs: &'a DocumentState,
    path: &'a Path,
    footprint: Uuid,
    linked: Option<&'a LinkedSheet>,
) -> Result<LinkedPart<'a>, String> {
    let board = docs.pcb_board(path).ok_or("the board is not open")?;
    let fp = (board.footprints.iter())
        .find(|fp| fp.uuid == footprint)
        .ok_or("the component is no longer on the board")?;
    let designator = placement::name(fp);
    let link = fp.schematic_link.as_ref().ok_or_else(|| {
        format!("{designator} has no schematic part to say which pins and gates may swap")
    })?;
    let linked = linked.ok_or_else(|| {
        format!("the sheet of {designator} is not open; open it to swap its pins or gates")
    })?;
    let doc = (docs.engines.get(&linked.path))
        .map(|engine| engine.document())
        .ok_or_else(|| format!("the sheet of {designator} is not open"))?;
    if doc.is_read_only() {
        return Err(format!("the sheet of {designator} opened read-only"));
    }
    if let Some(held) = &linked.held {
        return Err(held.clone());
    }
    let units: Vec<&Symbol> = signex_engine::placed_unit_ids(doc, linked.unit)
        .into_iter()
        .filter_map(|id| doc.symbols.iter().find(|s| s.uuid == id))
        .collect();
    let first =
        *(units.first()).ok_or_else(|| format!("{designator} is not placed on its sheet"))?;
    let lib = (doc.resolve_lib_symbol(first))
        .ok_or_else(|| format!("the library symbol of {designator} is not on its sheet"))?;
    Ok(LinkedPart {
        path,
        board,
        footprint,
        link,
        designator,
        sheet: &linked.path,
        doc,
        units,
        first,
        lib,
    })
}

impl LinkedPart<'_> {
    fn pins(self, a: &str, b: &str) -> Result<PartSwapPlan, String> {
        part_swap::check_pin_group(self.first, &self.designator, a, b)
            .map_err(|refusal| refusal.to_string())?;
        let pairs = part_swap::pad_pairs(&self.designator, &[(a.to_string(), b.to_string())])
            .map_err(|refusal| refusal.to_string())?;
        let swap = self.pads(&pairs, SwapKind::Pins)?;
        let (pin_a, pin_b) = (self.placed(a)?, self.placed(b)?);
        let sheet = part_swap::rewire_pins(self.doc, pin_a, pin_b)
            .map_err(|refusal| refusal.to_string())?;
        Ok(self.plan(SwapKind::Pins, [a.to_string(), b.to_string()], swap, sheet))
    }

    fn gates(self, a: u32, b: u32) -> Result<PartSwapPlan, String> {
        part_swap::check_gate_group(self.first, &self.designator, a, b)
            .map_err(|refusal| refusal.to_string())?;
        let pairs = part_swap::gate_pin_pairs(&self.lib, &self.designator, a, b)
            .and_then(|pins| part_swap::pad_pairs(&self.designator, &pins))
            .map_err(|refusal| refusal.to_string())?;
        let swap = self.pads(&pairs, SwapKind::Gates)?;
        let is_here = |unit: &Uuid| self.doc.symbols.iter().any(|s| s.uuid == *unit);
        if !self.link.units.iter().all(is_here) {
            return Err(format!(
                "the gates of {} are on more than one sheet; swap them on the sheet",
                self.designator
            ));
        }
        let trades: Vec<(Uuid, u32)> = (self.units.iter())
            .filter_map(|s| match s.unit {
                u if u == a => Some((s.uuid, b)),
                u if u == b => Some((s.uuid, a)),
                _ => None,
            })
            .collect();
        let sheet = if trades.is_empty() {
            None
        } else {
            let swapped =
                part_swap::swap_units(self.doc, &trades).map_err(|refusal| refusal.to_string())?;
            Some(swapped)
        };
        Ok(self.plan(SwapKind::Gates, [a.to_string(), b.to_string()], swap, sheet))
    }

    /// The gate the pin numbered `pin` belongs to.
    fn gate_of(&self, pin: &str) -> Result<u32, String> {
        let designator = &self.designator;
        match part_swap::unit_of_pin(&self.lib, pin) {
            Some(0) => Err(format!("pin {pin} of {designator} belongs to every gate")),
            Some(unit) => Ok(unit),
            None => Err(format!("{designator} has no pin {pin}")),
        }
    }

    /// The pin numbered `number`, on the placed unit that holds it.
    fn placed<'p>(&self, number: &'p str) -> Result<PlacedPin<'p>, String> {
        part_swap::unit_holding(&self.units, &self.lib, number, &self.designator)
            .map(|symbol| PlacedPin { symbol, number })
            .map_err(|refusal| refusal.to_string())
    }

    fn pads(&self, pairs: &[(String, String)], kind: SwapKind) -> Result<PadSwap, String> {
        pad_swap::pad_swap(self.board, self.footprint, pairs, kind)
            .map_err(|refusal| refusal.to_string())
    }

    fn plan(
        self,
        kind: SwapKind,
        swapped: [String; 2],
        swap: PadSwap,
        sheet: Option<SchematicSheet>,
    ) -> PartSwapPlan {
        PartSwapPlan {
            board: self.path.to_path_buf(),
            designator: self.designator,
            kind,
            swapped,
            commands: swap.commands,
            changes: swap.changes,
            sheet: sheet.map(|sheet| (self.sheet.to_path_buf(), Box::new(sheet))),
        }
    }
}
