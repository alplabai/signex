//! `restore_revisions document=.. revisions={"<document>": <revision>, ..}
//! [allow_dirty=true]` (#3894): put documents back to the state each held at
//! a revision, as one undo step that Undo reverses whole. The sheets of a
//! call land under one group (`land.rs`); a board (#3915,
//! `restore_board.rs`), a symbol or footprint file, a block diagram or a
//! component row is put back on its own. A document with
//! unsaved changes is refused unless the call says `allow_dirty`, and one
//! that moved past the revision `expect_revisions` gives for it is refused
//! always (#3931). See `docs/AGENT_EDITS.md`, "Restoring revisions".

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::{Map, Value, json};
use signex_commands::agent::{parse_expect_revisions, parse_revisions};
use signex_engine::Engine;
use signex_engine::pcb::BoardEngine;
use signex_types::schematic::SchematicSheet;

use super::apply::file_name;
use super::land::land_sheets;
use super::restore_board::{BoardRestoreRefusal, board_busy, restore_board};
use crate::app::Signex;
use crate::app::document::DocumentKey;
use crate::app::document_ids::DocumentTarget;
use crate::extension::EditKind;

use super::super::operand_handlers::refused;
use super::super::{CommandArgs, CommandOutcome, OperandValue, Ran};

/// One document of `revisions`: as the call named it, the key it is held
/// under, its name and the revision it goes back to.
struct Named {
    text: String,
    key: DocumentKey,
    name: String,
    revision: u64,
    read_only: bool,
}

/// The documents `text` names, each open and named once.
fn named_documents(app: &Signex, text: &str) -> Result<Vec<Named>, String> {
    let mut named: Vec<Named> = Vec::new();
    for (document, revision) in parse_revisions(text)? {
        let entry = DocumentTarget::parse(&document)
            .map_err(|e| e.to_string())
            .and_then(|target| app.resolve_document_target(&target))
            .map_err(|why| format!("`revisions` entry `{document}`: {why}"))?;
        let Some(key) = entry.key else {
            return Err(format!(
                "{} is referenced by a project but not loaded; open it first",
                entry.name
            ));
        };
        if named.iter().any(|other| other.key == key) {
            return Err(format!("`revisions` names {} twice", entry.name));
        }
        named.push(Named {
            text: document,
            key,
            name: entry.name,
            revision,
            read_only: entry.read_only,
        });
    }
    if named.is_empty() {
        return Err("`revisions` names no document".to_string());
    }
    Ok(named)
}

/// The revision each document of `expect_revisions` was last seen at, by its
/// place in `named`. A key that is not a document of `revisions`, or one
/// named twice, is a usage error.
fn expected_revisions(
    app: &Signex,
    named: &[Named],
    text: &str,
) -> Result<Vec<(usize, u64)>, String> {
    let mut expected: Vec<(usize, u64)> = Vec::new();
    for (document, revision) in parse_expect_revisions(text)? {
        let entry = DocumentTarget::parse(&document)
            .map_err(|e| e.to_string())
            .and_then(|target| app.resolve_document_target(&target))
            .map_err(|why| format!("`expect_revisions` key `{document}`: {why}"))?;
        let at = entry
            .key
            .and_then(|key| named.iter().position(|n| n.key == key));
        let Some(at) = at else {
            return Err(format!(
                "`expect_revisions` names {}, which is not in `revisions`; nothing was changed",
                entry.name
            ));
        };
        if expected.iter().any(|(other, _)| *other == at) {
            return Err(format!(
                "`expect_revisions` names {} twice; nothing was changed",
                entry.name
            ));
        }
        expected.push((at, revision));
    }
    Ok(expected)
}

/// The revision the document `key` names is at, when it is not the one the
/// caller last saw (`seen`). A sheet or a board has a revision of its own; a
/// symbol or footprint file, a block diagram or a component row dates its
/// steps from the revision source, so it moved when a step it holds is newer
/// than `seen`, or when it changed in a way no step shows (opened again, a
/// history restarted) after `seen` (docs/PROVENANCE.md, "Revisions").
fn moved_since(app: &Signex, key: &DocumentKey, seen: u64) -> Option<u64> {
    match key {
        DocumentKey::Schematic(_) | DocumentKey::Pcb(_) => {
            // A board whose strings' glyphs alone moved since did not (#4383).
            let held = app.document_state.key_holds_content_of(Some(key), seen);
            (app.held_document_revision(key)).filter(|now| *now != seen && !held)
        }
        DocumentKey::Project(_) => None,
        DocumentKey::Symbol(_)
        | DocumentKey::Footprint(_)
        | DocumentKey::BlockDiagram(_)
        | DocumentKey::Row(_) => {
            let docs = &app.document_state;
            let changed = docs.history_changed_at(key).filter(|at| *at > seen);
            app.newest_step_since(key, seen).max(changed)
        }
    }
}

/// The refusal for the first document of `expected` that moved past the
/// revision the caller last saw, in the shape of a stale `expect_revision`.
fn stale(app: &Signex, named: &[Named], expected: &[(usize, u64)]) -> Option<String> {
    let (n, seen, now) = expected.iter().find_map(|&(at, seen)| {
        let n = &named[at];
        moved_since(app, &n.key, seen).map(|now| (n, seen, now))
    })?;
    Some(format!(
        "{}: the document changed since revision {seen} (it is at {now}); read it again and retry. Nothing was changed",
        n.name
    ))
}

/// The file a lease on which holds `key`: a row lives in its library, so
/// the library's lease holds it, as for the row's own Undo (#3076).
fn path_of(key: &DocumentKey) -> Option<&PathBuf> {
    match key {
        DocumentKey::Schematic(path)
        | DocumentKey::Pcb(path)
        | DocumentKey::Symbol(path)
        | DocumentKey::Footprint(path)
        | DocumentKey::BlockDiagram(path) => Some(path),
        DocumentKey::Row(address) => Some(&address.library_path),
        DocumentKey::Project(_) => None,
    }
}

/// Whether the document has a step the person undid and can redo.
fn can_redo(app: &Signex, key: &DocumentKey) -> bool {
    let docs = &app.document_state;
    match key {
        DocumentKey::Schematic(path) => docs.engines.get(path).is_some_and(Engine::can_redo),
        DocumentKey::Pcb(path) => (docs.board_engine(path)).is_some_and(BoardEngine::can_redo),
        DocumentKey::Symbol(path) => {
            (docs.symbol_editors.get(path)).is_some_and(|editor| editor.draft.history.can_redo())
        }
        DocumentKey::Footprint(path) => {
            (docs.footprint_editors.get(path)).is_some_and(|editor| editor.draft.history.can_redo())
        }
        DocumentKey::BlockDiagram(path) => {
            (docs.block_diagrams.editors.get(path)).is_some_and(|editor| editor.can_step(false))
        }
        DocumentKey::Row(address) => {
            (app.row_editor(address)).is_some_and(|editor| editor.draft.history.can_redo())
        }
        DocumentKey::Project(_) => false,
    }
}

/// Why `named` cannot be put back now, or `None` when it can.
fn blocked(app: &Signex, named: &Named, allow_dirty: bool) -> Option<String> {
    let name = &named.name;
    let dirty = match &named.key {
        DocumentKey::Project(_) => {
            return Some(format!(
                "{name} is a project file; name the documents of the project to put back; nothing was changed"
            ));
        }
        DocumentKey::Row(address) => app.row_has_unsaved_edits(address),
        key => path_of(key).is_some_and(|path| app.document_state.is_document_dirty(path)),
    };
    if named.read_only {
        return Some(format!("{name} opens read-only; nothing was changed"));
    }
    if dirty && !allow_dirty {
        return Some(format!(
            "{name} has unsaved changes, which the restore would replace; nothing was changed. Ask the person first, then call again with allow_dirty=true (Undo brings the changes back)"
        ));
    }
    if can_redo(app, &named.key) {
        return Some(format!(
            "{name} has a step the person undid and can redo, which a new step would drop; nothing was changed"
        ));
    }
    match &named.key {
        DocumentKey::Schematic(path) => app.person_busy_on(path).map(str::to_string),
        DocumentKey::Pcb(path) => board_busy(app, path, name),
        // Typed text is in no undo step: putting the row back would drop it.
        DocumentKey::Row(address) => (app.row_editor(address))
            .filter(|editor| !editor.gui.params_edit_buf.is_empty())
            .map(|_| format!("{name} has text typed and not entered; nothing was changed")),
        key => unfinished(app, key, name),
    }
}

/// The refusal for work the person has under way in the open footprint,
/// symbol or block diagram `key` that no undo step holds, which the restore
/// would drop or leave naming what is gone (#3933). Each editor words it.
fn unfinished(app: &Signex, key: &DocumentKey, name: &str) -> Option<String> {
    let docs = &app.document_state;
    let what = match key {
        DocumentKey::Footprint(path) => {
            let editor = docs.footprint_editors.get(path)?;
            editor.gui.state.unfinished_work()
        }
        DocumentKey::Symbol(path) => docs.symbol_editors.get(path)?.unfinished_work(),
        DocumentKey::BlockDiagram(path) => app.open_diagram_view(path)?.unfinished_work(),
        DocumentKey::Schematic(_)
        | DocumentKey::Pcb(_)
        | DocumentKey::Project(_)
        | DocumentKey::Row(_) => None,
    }?;
    Some(format!("{name} has {what}; nothing was changed"))
}

/// The refusal for a revision older than the steps the history kept.
fn dropped(named: &Named) -> String {
    format!(
        "revision {} of {} is older than the undo steps it keeps; nothing was changed",
        named.revision, named.name
    )
}

pub(in crate::app::command) fn restore_revisions(app: &mut Signex, args: &CommandArgs) -> Ran {
    let anchor = match args.operand("document") {
        Some(OperandValue::Document(target)) => match app.resolve_document_target(target) {
            Ok(entry) => entry.key,
            Err(why) => return refused(why),
        },
        _ => return refused("the operand `document` is needed"),
    };
    let Some(OperandValue::Text(text)) = args.operand("revisions") else {
        return refused("the operand `revisions` is needed");
    };
    let named = match named_documents(app, text) {
        Ok(named) => named,
        Err(why) => return refused(why),
    };
    if !anchor.is_some_and(|key| named.iter().any(|n| n.key == key)) {
        return refused("`document` must be one of the documents in `revisions`");
    }
    let sheets_only = (named.iter()).all(|n| matches!(n.key, DocumentKey::Schematic(_)));
    if !sheets_only && named.len() > 1 {
        return refused(
            "one undo step spans sheets only: put back several sheets in one call, or one other document; nothing was changed",
        );
    }
    let expected = match args.operand("expect_revisions") {
        Some(OperandValue::Text(text)) => match expected_revisions(app, &named, text) {
            Ok(expected) => expected,
            Err(why) => return refused(why),
        },
        _ => Vec::new(),
    };
    // A document moved since the caller read it is refused, `allow_dirty`
    // or not: the person confirmed the restore against what it read.
    if let Some(reason) = stale(app, &named, &expected) {
        return refused(reason);
    }
    let allow_dirty = matches!(args.operand("allow_dirty"), Some(OperandValue::Bool(true)));
    // Every document is judged before any is touched: all of them or none.
    if let Some(reason) = (named.iter()).find_map(|n| blocked(app, n, allow_dirty)) {
        return refused(reason);
    }
    let paths: Vec<PathBuf> = named
        .iter()
        .filter_map(|n| path_of(&n.key))
        .cloned()
        .collect();
    if let Some(reason) = app.refuse_if_any_leased(&paths, EditKind::Edit) {
        return refused(reason);
    }
    match &named[0].key {
        _ if sheets_only => restore_sheets(app, &named),
        DocumentKey::Pcb(path) => restore_named_board(app, &named[0], path),
        _ => restore_one(app, &named[0]),
    }
}

/// Put back the board `named` (#3915), as one undo step of its own history.
fn restore_named_board(app: &mut Signex, named: &Named, path: &Path) -> Ran {
    let changed = match restore_board(app, path, &named.name, named.revision) {
        Ok(changed) => changed,
        Err(BoardRestoreRefusal::Dropped) => return refused(dropped(named)),
        Err(BoardRestoreRefusal::Other(why)) => return refused(why),
    };
    let mut now = Map::new();
    let revision = app.held_document_revision(&named.key).unwrap_or(0);
    now.insert(named.text.clone(), json!(revision));
    answer(changed, None, now)
}

/// The answer: whether anything changed, the group of the step (sheets
/// only) and each document's revision now, under the name the call gave.
fn answer(restored: bool, group: Option<u64>, revisions: Map<String, Value>) -> Ran {
    let answer = json!({"restored": restored, "group": group, "revisions": revisions});
    (CommandOutcome::Answered(answer), Task::none())
}

fn restore_sheets(app: &mut Signex, named: &[Named]) -> Ran {
    let mut sheets: Vec<(PathBuf, SchematicSheet)> = Vec::new();
    for n in named {
        let DocumentKey::Schematic(path) = &n.key else {
            continue;
        };
        let Some(engine) = app.document_state.engines.get(path) else {
            return refused(format!("{} is not loaded", n.name));
        };
        match engine.sheet_at_revision(n.revision) {
            Ok(Some(sheet)) => sheets.push((path.clone(), sheet)),
            Ok(None) => {}
            Err(_) => return refused(dropped(n)),
        }
    }
    let revision_of = |app: &Signex, n: &Named| {
        let DocumentKey::Schematic(path) = &n.key else {
            return 0;
        };
        app.document_state
            .engines
            .get(path)
            .map_or(0, Engine::revision)
    };
    if sheets.is_empty() {
        let now = named
            .iter()
            .map(|n| (n.text.clone(), json!(revision_of(app, n))));
        return answer(false, None, now.collect());
    }
    let files: Vec<String> = sheets.iter().map(|(path, _)| file_name(path)).collect();
    let label = super::step_label::command_on("restore_revisions", &files.join(", "));
    let (group, _) = match land_sheets(app, sheets, label) {
        Ok(landed) => landed,
        Err(why) => return refused(why),
    };
    let now = named
        .iter()
        .map(|n| (n.text.clone(), json!(revision_of(app, n))));
    answer(true, Some(group.get()), now.collect())
}

/// Put back the one document `named`, not a sheet.
fn restore_one(app: &mut Signex, named: &Named) -> Ran {
    let restored = app.document_state.restore_library_revision(
        &named.key,
        &mut app.library.editors,
        named.revision,
    );
    let changed = match restored {
        None => return refused(format!("{} is not open", named.name)),
        Some(Err(_)) => return refused(dropped(named)),
        Some(Ok(changed)) => changed,
    };
    if changed && let DocumentKey::BlockDiagram(path) = &named.key {
        let docs = &app.document_state;
        if let Some(editor) = docs.block_diagrams.editors.get(path) {
            let view =
                crate::app::block_diagram::view_of(&mut app.document_view.block_diagrams, path);
            view.prune(&editor.diagram);
        }
        app.document_state.sync_block_diagram_dirty(path);
    }
    // A library document dates its steps from the revision source.
    let mut now = Map::new();
    now.insert(named.text.clone(), json!(signex_engine::latest_revision()));
    answer(changed, None, now)
}
