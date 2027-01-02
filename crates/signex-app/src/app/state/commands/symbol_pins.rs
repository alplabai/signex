//! `edit_symbol_pins` (#2817, mockup row 122b): the Pin table tab's bulk
//! edit, Delete selected and Paste rows for an agent or the CLI, on the open
//! `.snxsym` that `document` names. `pins` sets fields by pin number or
//! removes a pin; `paste` reads rows as Apply paste does, with `fields` as
//! the column map and `mode` as the paste mode. Exactly one of the two. One
//! undo step on the symbol file; `dry_run=true` answers with what the edit
//! would leave and changes nothing. Rules: docs/CLI.md, "Symbol pins".

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n_ids::{Translatable, ids};
use signex_library::{Symbol, SymbolPin};

use super::{
    CommandCall, CommandPlan, PinsEdit, PlanRefusal, SymbolEdit, SymbolPlan, named, refuse_repaired,
};
use crate::app::core::operand_value::OperandValues;
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;
use crate::app::state::queries::{flag, text};
use crate::app::symbol_edit::{
    PartView, PasteMode, apply_paste, apply_rows, comma_lengths, electrical_id, orientation_id,
    parse_paste_fields, parse_paste_mode, parse_pin_rows, paste_preview, pin_length_ok,
    read_mapped, unescape_paste,
};

/// What the edit did, for the answer.
#[derive(Debug, Default)]
struct PinsDone {
    updated: usize,
    added: usize,
    /// The pins `pins` removed, by their index before the edit.
    removed: BTreeSet<usize>,
    /// The pins a `replace_all` paste replaced.
    replaced: usize,
    pasted: bool,
    /// Pasted lengths a pin cannot have; each such pin keeps its length.
    lengths_refused: usize,
    /// Pasted lengths left out for a comma (#2182); each such pin keeps its
    /// length, a new one the default.
    lengths_comma: usize,
}

impl DocumentState {
    /// `edit_symbol_pins document=<.snxsym> [symbol=<name>] pins=<json> |
    /// paste=<rows> [fields=..] [mode=..] [dry_run=true]`: one undo step on
    /// the symbol file; nothing when the symbol already reads so.
    pub(super) fn plan_edit_symbol_pins(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let path = named_symbol_file(call)?;
        plan_pins(self, &path, operands)
            .map(CommandPlan::Symbol)
            .map_err(|reason| PlanRefusal::OnEditor {
                path,
                reason: Box::new(reason),
            })
    }
}

/// The symbol file `document` names.
fn named_symbol_file(call: &CommandCall) -> Result<PathBuf, String> {
    let entry = named(call)?;
    match &entry.key {
        Some(DocumentKey::Symbol(path)) => Ok(path.clone()),
        Some(_) => Err(format!(
            "`edit_symbol_pins` acts on a symbol file (.snxsym), and {} is a {}",
            entry.name,
            entry.kind.as_str()
        )),
        None => Err(format!("{} is not loaded; open it first", entry.name)),
    }
}

fn plan_pins(
    docs: &DocumentState,
    path: &Path,
    operands: &OperandValues,
) -> Result<SymbolPlan, PlanRefusal> {
    let editor = (docs.symbol_editors.get(path))
        .ok_or_else(|| PlanRefusal::Named(Translatable::new(ids::EDITORS_SYMBOL_FILE_NOT_OPEN)))?;
    refuse_repaired(&editor.draft)?;
    let symbols = &editor.draft.file.symbols;
    let index = symbol_index(symbols, text(operands, "symbol"))?;
    let before = &symbols[index];
    let mut after = before.clone();
    let done = edit(&mut after, operands)?;
    let changed = after != *before;
    let dry_run = flag(operands, "dry_run") == Some(true);
    let answer = answer(path, &after, &done, changed, dry_run);
    let edit = (changed && !dry_run).then(|| {
        Box::new(PinsEdit {
            index,
            symbol: after,
            pasted: done.pasted,
            removed: done.removed,
        })
    });
    Ok(SymbolPlan {
        symbol: path.to_path_buf(),
        edit: SymbolEdit::Pins(edit),
        answer,
    })
}

fn symbol_names(symbols: &[Symbol]) -> String {
    let names: Vec<&str> = symbols.iter().map(|s| s.name.as_str()).collect();
    names.join(", ")
}

/// The symbol `wanted` names in the file, or the file's only symbol.
fn symbol_index(symbols: &[Symbol], wanted: Option<&str>) -> Result<usize, String> {
    match wanted.map(str::trim) {
        Some(name) => symbols.iter().position(|s| s.name == name).ok_or_else(|| {
            format!(
                "the file has no symbol named `{name}` (it holds {})",
                symbol_names(symbols)
            )
        }),
        None if symbols.len() == 1 => Ok(0),
        None => Err(format!(
            "the file holds {} symbols; name one with `symbol` ({})",
            symbols.len(),
            symbol_names(symbols)
        )),
    }
}

/// Apply the operands to `sym`; on a refusal `sym` may be part-edited, so
/// the caller edits a copy.
fn edit(sym: &mut Symbol, operands: &OperandValues) -> Result<PinsDone, String> {
    match (text(operands, "pins"), text(operands, "paste")) {
        (Some(_), Some(_)) => Err("give `pins` or `paste`, not both".into()),
        (None, None) => {
            Err("needs `pins` (the fields to set by pin number) or `paste` (pin rows)".into())
        }
        (Some(pins), None) => {
            if text(operands, "fields").is_some() || text(operands, "mode").is_some() {
                return Err("`fields` and `mode` go with `paste`, not `pins`".into());
            }
            let rows = parse_pin_rows(pins, pin_length_ok)?;
            let applied = apply_rows(sym, &rows)?;
            Ok(PinsDone {
                updated: applied.updated,
                removed: applied.removed,
                ..PinsDone::default()
            })
        }
        (None, Some(paste)) => edit_by_paste(sym, operands, &unescape_paste(paste)),
    }
}

/// Apply pasted rows as Apply paste does: new pins on the normal body of
/// part 1, a length a pin cannot have kept as the pin's own.
fn edit_by_paste(
    sym: &mut Symbol,
    operands: &OperandValues,
    pasted: &str,
) -> Result<PinsDone, String> {
    let columns = match text(operands, "fields") {
        Some(fields) => parse_paste_fields(fields)?,
        None => Vec::new(),
    };
    let mode = match text(operands, "mode") {
        Some(mode) => parse_paste_mode(mode)?,
        None => PasteMode::default(),
    };
    let rows = read_mapped(pasted, &columns);
    if rows.is_empty() {
        return Err("`paste` holds no row".into());
    }
    let numbers: Vec<&str> = sym.pins.iter().map(|p| p.number.as_str()).collect();
    let preview = paste_preview(&rows, mode, &numbers);
    let lengths_refused = rows
        .iter()
        .filter(|row| row.length.is_some_and(|l| !pin_length_ok(l)))
        .count();
    apply_paste(sym, &rows, mode, PartView::normal(1), pin_length_ok);
    Ok(PinsDone {
        updated: preview.updated,
        added: preview.added,
        replaced: preview.replaced,
        pasted: true,
        lengths_refused,
        lengths_comma: comma_lengths(pasted, &columns),
        ..PinsDone::default()
    })
}

fn pin_answer(pin: &SymbolPin) -> Value {
    json!({
        "number": pin.number,
        "name": pin.name,
        "electrical": electrical_id(pin.electrical),
        "part": pin.part_number,
        "length": pin.length,
        "orientation": orientation_id(pin.orientation),
        "hidden": pin.hidden,
        "description": pin.description,
    })
}

/// The numbers more than one pin of `sym` has, sorted.
fn duplicate_numbers(sym: &Symbol) -> Vec<&str> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for pin in &sym.pins {
        *counts.entry(pin.number.as_str()).or_default() += 1;
    }
    counts
        .into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(number, _)| number)
        .collect()
}

fn answer(path: &Path, sym: &Symbol, done: &PinsDone, changed: bool, dry_run: bool) -> Value {
    json!({
        "document": path.display().to_string(),
        "symbol": sym.name,
        "changed": changed,
        "dry_run": dry_run,
        "updated": done.updated,
        "added": done.added,
        "removed": done.removed.len(),
        "replaced": done.replaced,
        "lengths_refused": done.lengths_refused,
        // The paste's lengths a comma kept out, and why (#2182), as the
        // Pin table tab says it in Messages.
        "lengths_comma": done.lengths_comma,
        "lengths_comma_reason": (done.lengths_comma > 0)
            .then_some(signex_types::measure::COMMA_DECIMAL_REASON),
        "duplicate_numbers": duplicate_numbers(sym),
        "pins": sym.pins.iter().map(pin_answer).collect::<Vec<_>>(),
    })
}
