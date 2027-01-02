//! #2937: a part's footprint set, and a board footprint swapped, from the
//! command line or a running Signex, and the footprint of every part read
//! back.
//!
//! `footprint=<library>:<footprint>` names a footprint of an open library:
//! the library by id, path or name, the footprint by id or name. Its pads
//! are read off the UI thread first (`edit_reads`), then the edit runs on
//! them through its GUI path: `assign_footprint` through Assign Footprints'
//! Apply (the part's own library row must offer the footprint), and
//! `change_footprint` through the footprint picker's swap, which keeps each
//! footprint's position, rotation, side and pad nets. A footprint with no
//! pad for some pin is refused with the pins, and nothing changes. Each
//! edit is one undo step and answers with the parts it changed.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Value, json};
use signex_i18n::{ids, t};
use signex_library::PrimitiveRef;
use signex_types::pcb::{Footprint, PadType};
use signex_types::schematic::{SchematicSheet, Symbol};
use uuid::Uuid;

use super::document_operands::{editable_named_board, named_sheet};
use super::footprint_place_operands::{footprint_answer, footprint_refused, named_footprints};
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::assign_footprints::{PinMap, pin_map};
use crate::app::document::DocumentKey;
use crate::app::document_ids::{DocumentEntry, DocumentKind};
use crate::app::handlers::pcb_component::SwapRefusal;
use crate::library::place::lib_id_of;

use super::Ran;

fn refused(reason: impl Into<String>) -> Ran {
    (footprint_refused(reason), Task::none())
}

use super::operand_str as text;

/// The copper pad numbers of `footprint`, each once.
fn pad_numbers(footprint: &Footprint) -> Vec<String> {
    let mut numbers: Vec<String> = Vec::new();
    for pad in &footprint.pads {
        let number = pad.number.trim();
        if pad.pad_type == PadType::NpThru {
            continue;
        }
        if !number.is_empty() && !numbers.iter().any(|n| n == number) {
            numbers.push(number.to_string());
        }
    }
    numbers
}

/// The pin ids of every unit of the part `symbol` places on `sheet`.
fn pin_numbers(sheet: &SchematicSheet, symbol: &Symbol) -> Vec<String> {
    sheet
        .resolve_lib_symbol(symbol)
        .map(|lib| {
            lib.pins
                .iter()
                // One id per listed pad of a pin like `1,10` (#4424).
                .flat_map(|lp| lp.pin.terminal_ids())
                .map(|id| id.trim().to_string())
                .collect()
        })
        .unwrap_or_default()
}

impl Signex {
    /// The footprint `footprint=<library>:<footprint>` names in an open
    /// library: the library by id, path or name, the footprint by id or
    /// name, found in the library's own listing.
    pub(super) fn footprint_operand(&self, args: &CommandArgs) -> Result<PrimitiveRef, String> {
        footprint_operand(self, args)
    }

    /// The parts on `sheet` an assignment names: `ids` (placed parts by
    /// uuid), `id` or `designator`, exactly one of them.
    fn named_parts(&self, sheet: &Path, args: &CommandArgs) -> Result<Vec<Uuid>, String> {
        named_parts(self, sheet, args)
    }

    /// `query_footprint_assignments document=<project or sheet>`: every
    /// part of the open sheets, with its designator, value, footprint, the
    /// library footprint it is built with and whether that footprint is in
    /// an open library. A project's sheets that are not open are listed.
    pub(super) fn query_footprint_assignments(&self, args: &CommandArgs) -> Result<Value, String> {
        query_footprint_assignments(self, args)
    }

    /// One part as the assignment query answers it.
    fn assignment_answer(&self, sheet: &Path, symbol: &Symbol, args: &CommandArgs) -> Value {
        assignment_answer(self, sheet, symbol, args)
    }
}

fn footprint_operand(app: &Signex, args: &CommandArgs) -> Result<PrimitiveRef, String> {
    let named = text(args, "footprint")
        .ok_or("needs the operand `footprint`, written <library>:<footprint>")?;
    let (library, footprint) = named
        .rsplit_once(':')
        .ok_or_else(|| format!("`footprint` {named} is not <library>:<footprint>"))?;
    // The id, path or name finds the library, by the rule every `library`
    // operand follows (#4077); on the agent channel it must also be one of
    // the document's project (#3571), and the refusal is the same whether
    // the library exists or not.
    let found = app.open_library_named(library, args);
    let library = match found {
        Ok(lib) if app.library_in_scope(lib, args) => lib,
        Err(why) if !app.agent.serving => return Err(why),
        _ => return Err(super::library_scope::outside_project(library)),
    };
    let footprint = footprint.trim();
    let id = Uuid::parse_str(footprint).ok();
    let mut found = library
        .cached_footprints
        .iter()
        .filter(|s| Some(s.uuid) == id || s.name == footprint);
    match (found.next(), found.next()) {
        (Some(one), None) => Ok(PrimitiveRef::new(library.library_id, one.uuid)),
        (None, _) => Err(format!(
            "library {} has no footprint {footprint}",
            library.display_name
        )),
        (Some(_), Some(_)) => Err(format!(
            "library {} has several footprints named {footprint}; name it by its id",
            library.display_name
        )),
    }
}

fn named_parts(app: &Signex, sheet: &Path, args: &CommandArgs) -> Result<Vec<Uuid>, String> {
    let given = ["ids", "id", "designator"]
        .into_iter()
        .filter(|name| args.operand(name).is_some())
        .count();
    if given != 1 {
        return Err("name the parts once: `id`, `designator` or `ids`".into());
    }
    let doc = (app.document_state.engines.get(sheet))
        .map(|engine| engine.document())
        .ok_or("the sheet is not open")?;
    let wanted: Vec<Uuid> = if let Some(list) = args.targets("ids") {
        list.to_vec()
    } else if let Some(id) = text(args, "id") {
        vec![Uuid::parse_str(id.trim()).map_err(|_| format!("`id` {id} is not a uuid"))?]
    } else {
        let typed = text(args, "designator").unwrap_or_default().trim();
        let named = |s: &&Symbol| s.reference == typed && !s.is_power;
        let unit = (doc.symbols.iter().find(named))
            .ok_or_else(|| format!("no part on the sheet is named {typed}"))?;
        vec![unit.uuid]
    };
    for id in &wanted {
        if !doc.symbols.iter().any(|s| s.uuid == *id && !s.is_power) {
            return Err(format!("{id} is not a part on the sheet"));
        }
    }
    Ok(wanted)
}

fn query_footprint_assignments(app: &Signex, args: &CommandArgs) -> Result<Value, String> {
    let entry = match args.operand("document") {
        Some(OperandValue::Document(target)) => app.resolve_document_target(target)?,
        _ => return Err("`document` is needed".to_string()),
    };
    let docs = &app.document_state;
    let (sheets, closed): (Vec<PathBuf>, Vec<PathBuf>) = match &entry.key {
        Some(DocumentKey::Schematic(path)) => (vec![path.clone()], Vec::new()),
        Some(DocumentKey::Project(id)) => {
            let project = docs.projects.iter().find(|p| p.id == *id);
            let pages = crate::app::project_sheets::project_pages(project);
            let mut open: Vec<PathBuf> = (docs.engines.keys())
                .filter(|path| docs.document_project(path).map(|p| p.id) == Some(*id))
                .cloned()
                .collect();
            open.sort();
            let closed = pages.into_iter().filter(|p| !open.contains(p)).collect();
            (open, closed)
        }
        None if matches!(entry.kind, DocumentKind::Schematic) => {
            return Err(format!(
                "`query_footprint_assignments`: {} is referenced by a project but not \
                 loaded; open it first, or name the project to list its open sheets",
                entry.name
            ));
        }
        _ => return Err(not_a_sheet_or_project(&entry)),
    };
    let mut parts = Vec::new();
    let mut seen = BTreeSet::new();
    for path in &sheets {
        let Some(doc) = docs.engines.get(path).map(|engine| engine.document()) else {
            continue;
        };
        for symbol in doc.symbols.iter().filter(|s| !s.is_power) {
            if !seen.insert(symbol.reference.clone()) && !symbol.reference.ends_with('?') {
                continue;
            }
            parts.push(app.assignment_answer(path, symbol, args));
        }
    }
    Ok(json!({
        "document": entry.name,
        "parts": parts,
        "sheets_not_open": closed.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
    }))
}

/// Why `query_footprint_assignments` refuses a document of another kind:
/// the kind, the file, and what the operand takes (#4077).
fn not_a_sheet_or_project(entry: &DocumentEntry) -> String {
    let kind = match entry.kind {
        DocumentKind::Pcb => "a board",
        DocumentKind::Symbol => "a symbol",
        DocumentKind::Footprint => "a footprint",
        DocumentKind::Component => "a component",
        DocumentKind::BlockDiagram => "a block diagram",
        DocumentKind::Schematic => "a schematic sheet",
        DocumentKind::Project => "a project",
    };
    let file = (entry.path.as_deref())
        .and_then(Path::file_name)
        .map_or_else(|| entry.name.clone(), |n| n.to_string_lossy().into_owned());
    format!(
        "`query_footprint_assignments`: `document` names {kind} ({file}); \
         name a project or a schematic sheet"
    )
}

fn assignment_answer(app: &Signex, sheet: &Path, symbol: &Symbol, args: &CommandArgs) -> Value {
    // On the agent channel only the document's project's libraries
    // count (#3571): a part whose row is in another project's library has
    // no binding, and another project's footprint does not resolve.
    let in_scope = symbol
        .library_id
        .is_some_and(|library| app.library_id_in_scope(library, args));
    // The footprint the part is built with, not the Properties pick list's
    // selection: that list is empty for a row with one footprint (#4076).
    // Text typed over the footprint leaves no binding, as documented.
    let bound = in_scope
        .then(|| app.bound_footprint_of(symbol))
        .flatten()
        .filter(|address| !app.footprint_typed_over(symbol, address));
    let binding = bound.as_ref().map(lib_id_of);
    let resolves = bound.is_some_and(|address| {
        app.library_id_in_scope(address.library_id, args)
            && app.library.footprint_name(&address).is_some()
    });
    json!({
        "id": symbol.uuid,
        "sheet": sheet.display().to_string(),
        "designator": symbol.reference,
        "value": symbol.value,
        "footprint": symbol.footprint,
        "binding": binding,
        "resolves": resolves,
    })
}

/// `assign_footprint document=<sheet> id=<part> footprint=<library>:<fp>`
/// (or `designator=`, or `ids=`): the footprint every named part is built
/// with, through Assign Footprints' Apply, as one undo step.
pub(super) fn assign_footprint(app: &mut Signex, args: &CommandArgs) -> Ran {
    let sheet = match named_sheet(app, args, "`assign_footprint`") {
        Ok(sheet) => sheet,
        Err(reason) => return refused(reason),
    };
    let parts = match app.named_parts(&sheet, args) {
        Ok(parts) => parts,
        Err(reason) => return refused(reason),
    };
    let address = match app.footprint_operand(args) {
        Ok(address) => address,
        Err(reason) => return refused(reason),
    };
    let template = match app.document_state.prefetched_footprint(&address) {
        Ok(template) => template,
        Err(reason) => return refused(reason),
    };
    let Some(doc) = app.document_state.engines.get(&sheet).map(|e| e.document()) else {
        return refused("the sheet is not open");
    };
    let pads = pad_numbers(&template);
    let mut picks = Vec::with_capacity(parts.len());
    let mut mismatched = Vec::new();
    for id in &parts {
        let Some(symbol) = doc.symbols.iter().find(|s| s.uuid == *id) else {
            return refused(format!("{id} is not a part on the sheet"));
        };
        if let PinMap::Missing(pins) = pin_map(&pin_numbers(doc, symbol), &pads) {
            mismatched.push(format!("{} pins {}", symbol.reference, pins.join(", ")));
        }
        picks.push((*id, symbol.reference.clone()));
    }
    if !mismatched.is_empty() {
        return refused(format!(
            "the footprint has no pad for {}; nothing was changed",
            mismatched.join("; ")
        ));
    }
    let binding = lib_id_of(&address);
    let before = app.document_state.engines.get(&sheet).map(|e| e.revision());
    if let Err(problem) = app.assign_footprint_on_sheet(&sheet, &picks, &binding) {
        return refused(problem.english());
    }
    let Some(doc) = app.document_state.engines.get(&sheet).map(|e| e.document()) else {
        return refused("the sheet is not open");
    };
    let changed = app.document_state.engines.get(&sheet).map(|e| e.revision()) != before;
    let answered: Vec<Value> = (doc.symbols.iter())
        .filter(|s| parts.contains(&s.uuid))
        .map(|s| json!({"id": s.uuid, "designator": s.reference, "footprint": s.footprint}))
        .collect();
    let answer = json!({
        "document": sheet.display().to_string(),
        "footprint": binding,
        "changed": changed,
        "parts": answered,
    });
    (CommandOutcome::Answered(answer), Task::none())
}

/// `change_footprint document=<board> id=<uuid> footprint=<library>:<fp>
/// [unmatched=refuse|keep]` (or `designator=`, or `ids=`): each named
/// footprint swapped for the library one, one undo step. An old pad no new
/// pad takes over refuses the swap, unless `unmatched=keep`: then the swap
/// is made and those pads, and the parts whose sheet could not follow, are
/// listed in Messages, as the footprint picker (which runs this) does.
pub(super) fn change_footprint(app: &mut Signex, args: &CommandArgs) -> Ran {
    // The picker's own refusal line ("Change Footprint: why; nothing
    // changed"), so the window says what it always said.
    let what = t!(app.ui_state.i18n, ids::PCB_COMPONENT_FOOTPRINT_SWAP).into_string();
    let refused = |why: String| -> Ran {
        let reason = signex_i18n::Translatable::new(ids::PCB_FOOTPRINT_REFUSED)
            .arg("what", what.clone())
            .arg("why", why);
        (CommandOutcome::Disabled { reason }, Task::none())
    };
    let board = match editable_named_board(app, args) {
        Ok(board) => board,
        Err(reason) => return refused(reason),
    };
    let keep_unmatched = match text(args, "unmatched").map(str::trim) {
        None | Some("refuse") => false,
        Some("keep") => true,
        Some(other) => {
            return refused(format!("`unmatched` is `refuse` or `keep`, not `{other}`"));
        }
    };
    let footprints = match named_footprints(app, &board, args) {
        Ok(footprints) => footprints,
        Err(reason) => return refused(reason),
    };
    let address = match app.footprint_operand(args) {
        Ok(address) => address,
        Err(reason) => return refused(reason),
    };
    let template = match app.document_state.prefetched_footprint(&address) {
        Ok(template) => template,
        Err(reason) => return refused(reason),
    };
    let refuse_unmatched = !keep_unmatched;
    let done = match app.run_footprint_swap(&board, &footprints, &template, &what, refuse_unmatched)
    {
        Ok(done) => done,
        Err(SwapRefusal::BoardGone) => return refused("the board is not open".into()),
        Err(SwapRefusal::Refused(why)) => return refused(why),
        Err(SwapRefusal::NotRun(why)) => {
            app.sync_pcb_board_summary();
            return refused(why);
        }
    };
    if let (true, Some(done)) = (keep_unmatched, &done) {
        app.report_swap_leftovers(done);
    }
    app.sync_pcb_board_summary();
    let Some(open) = app.document_state.pcb_board(&board) else {
        return refused("the board is not open".into());
    };
    let answered: Vec<Value> = (footprints.iter())
        .map(|id| footprint_answer(open, *id))
        .collect();
    let kept: Vec<&str> = done
        .as_ref()
        .map(|done| done.not_updated.iter().map(|(d, _)| d.as_str()).collect())
        .unwrap_or_default();
    let dropped: Vec<String> = done
        .as_ref()
        .map(|done| {
            (done.unmatched.iter())
                .map(|pad| format!("{}.{}", pad.reference, pad.number))
                .collect()
        })
        .unwrap_or_default();
    let answer = json!({
        "document": board.display().to_string(),
        "footprint": lib_id_of(&address),
        "changed": done.is_some(),
        "footprints": answered,
        "parts_not_updated": kept,
        "pads_dropped": dropped,
    });
    (CommandOutcome::Answered(answer), Task::none())
}
