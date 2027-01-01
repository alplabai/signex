//! Change Component (#1260) in two steps (mockup row 129, #3018): the part
//! list with the picked row's preview tiles, then Next to the comparison of
//! the placed part with the picked one, the Keep now boxes and Apply to.
//! The read of a picked row is a `Task`; nothing touches the sheet until
//! Change, which is one engine batch and so one undo step.

use iced::Task;
use signex_engine::{
    Command, ComponentChangePreview, ComponentReplacement, change_component_preview, pin_choices,
    pin_table, placed_unit_ids,
};
use signex_types::schematic::{PinMapping, Symbol, normalized_lib_id};
use uuid::Uuid;

use super::change_session::compare_rows;
use super::{PlacedPart, part_name};
use crate::app::command::RunShown;
use crate::app::contracts::Message;
use crate::app::handlers::dock::row_edit::row_batch;
use crate::app::project_sheets::{project_pages, resolve_child_reference_quiet};
use crate::app::state::Signex;
use crate::app::state::scope::path_key_with;
use crate::library::PickerState;
use crate::library::messages::{
    LibraryMessage, PlacedPartMsg, PlacedPartTarget, ResolvedPlacement,
};
use crate::library::place::resolve_placement;
use crate::library::state::{ChangePreview, ChangeScope, ChangeSession, ChangeStep, PickerMode};

impl Signex {
    pub(super) fn start_change_component(&mut self, part: PlacedPart) -> Task<Message> {
        start_change_component(self, part)
    }

    /// The picked row's read, off the update thread. A comparison already
    /// shown is put away until the new read lands, so Change never applies
    /// a part other than the one picked.
    pub(super) fn resolve_change_part(&mut self) -> Task<Message> {
        resolve_change_part(self)
    }

    /// The read finished: judge the replacement against the sheet and show
    /// the pin preview. A read the user has since dismissed is dropped.
    pub(super) fn show_change_preview(
        &mut self,
        target: PlacedPartTarget,
        row_id: Uuid,
        result: Result<Box<ResolvedPlacement>, String>,
    ) -> Task<Message> {
        show_change_preview(self, target, row_id, result)
    }

    pub(super) fn back_out_of_change_preview(&mut self) -> Task<Message> {
        back_out_of_change_preview(self)
    }

    /// Next or Back (mockup row 129). Next shows the comparison only once
    /// the row the list shows picked is read; Back keeps the pick and its
    /// read, so Next is enabled again at once.
    pub(super) fn step_change(&mut self, step: ChangeStep) -> Task<Message> {
        step_change(self, step)
    }

    /// Apply the reviewed change to every part of the Apply to choice as one
    /// engine batch (one undo step), if the sheet still gives the preview
    /// the user saw; otherwise show the fresh preview instead of committing
    /// something unreviewed. A user parameter whose Keep now box is cleared
    /// is cleared by the swap; a pin mapping given by hand is followed, and
    /// one the sheet cannot follow is refused with the dialog left open. The
    /// dialog draws Change on the compare step only; the message itself
    /// applies a read preview on either step.
    pub(super) fn confirm_change_component(&mut self) -> Task<Message> {
        confirm_change_component(self)
    }

    /// One `ChangeComponent` per part of `parts` (first units), each with
    /// its name and pin preview, or the advice that refuses the whole
    /// change: a part that is locked, spread over sheets, or lacks a unit.
    fn change_plan(
        &self,
        target: &PlacedPartTarget,
        parts: &[Uuid],
        replacement: &ComponentReplacement,
        dropped: &[String],
    ) -> Result<Vec<(Command, String, ComponentChangePreview)>, String> {
        change_plan(self, target, parts, replacement, dropped)
    }

    /// Show the comparison of the placed part with `resolved`: the Now /
    /// After table, the user parameters' Keep now boxes (`dropped` cleared),
    /// the Apply to choice and the pin mapping (`pin_map` when given by hand),
    /// on `step`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn show_preview(
        &mut self,
        session: ChangeSession,
        resolved: ResolvedPlacement,
        preview: ComponentChangePreview,
        dropped: Vec<String>,
        scope: ChangeScope,
        pin_map: Option<PinMapping>,
        step: ChangeStep,
    ) {
        show_preview(
            self, session, resolved, preview, dropped, scope, pin_map, step,
        )
    }

    /// Why the part cannot be changed as a whole right now, as an advice
    /// line: a unit of it is locked, units of it are on other sheets, or a
    /// sheet that could hold units is not open so that cannot be told.
    ///
    /// Nothing here reads a file. A part that can have several units (its
    /// drawing has a unit above 1, or the placed unit is) needs the whole
    /// reachable hierarchy open: the target sheet, the owning project's
    /// declared pages and, repeating over every open sheet, the child sheets
    /// they reference. A single-unit part cannot have siblings (a duplicate
    /// designator is another part, as in `group_into_parts`), and an
    /// unannotated one is a part of its own.
    pub(crate) fn change_blocker(
        &self,
        target: &PlacedPartTarget,
        symbol: &Symbol,
    ) -> Option<String> {
        change_blocker(self, target, symbol)
    }

    /// [`Self::change_blocker`] for the part `symbol_id` of `doc`, the sheet
    /// at `sheet`, whether or not it is the active one (`change_component`
    /// from operands, #1297).
    pub(crate) fn change_blocker_on(
        &self,
        sheet: &std::path::Path,
        doc: &signex_types::schematic::SchematicSheet,
        symbol_id: Uuid,
        symbol: &Symbol,
    ) -> Option<String> {
        change_blocker_on(self, sheet, doc, symbol_id, symbol)
    }

    /// The undocked window showing the sheet a Change Component started on,
    /// when the main window's active sheet is another one: the dialog paints
    /// in the main window, so its follow-ups come back untagged (#1910).
    pub(super) fn undocked_window_of_change(
        &self,
        target: &PlacedPartTarget,
    ) -> Option<iced::window::Id> {
        undocked_window_of_change(self, target)
    }

    /// The sheet of `target`, if it is still the active one on the engine
    /// the change started on and still holds the symbol.
    pub(super) fn target_document(
        &self,
        target: &PlacedPartTarget,
    ) -> Option<&signex_types::schematic::SchematicSheet> {
        target_document(self, target)
    }

    /// The sheet of `target` while the engine the change started on holds
    /// it and the symbol, active or not (a CLI edit names its sheet).
    fn held_document(
        &self,
        target: &PlacedPartTarget,
    ) -> Option<&signex_types::schematic::SchematicSheet> {
        held_document(self, target)
    }

    fn target_reference(&self, target: &PlacedPartTarget) -> String {
        target_reference(self, target)
    }

    pub(super) fn drop_change(&mut self, name: &str, why: &str) {
        drop_change(self, name, why)
    }
}

fn start_change_component(app: &mut Signex, part: PlacedPart) -> Task<Message> {
    let name = part_name(&part.symbol);
    if let Some(advice) = app.change_blocker(&part.target, &part.symbol) {
        crate::diagnostics::log_warning(advice);
        return Task::none();
    }
    if app.library.open_libraries.is_empty() {
        crate::diagnostics::log_warning(format!(
            "Open a library to change the component of {name}: none is open."
        ));
        return Task::none();
    }
    let (session, read_pins) = match app.target_document(&part.target) {
        Some(doc) => app.change_session(part.target.clone(), name, doc, &part.symbol),
        None => (ChangeSession::new(part.target, name), Task::none()),
    };
    app.library.picker = Some(PickerState {
        mode: PickerMode::ChangeComponent(Box::new(session)),
        ..PickerState::default()
    });
    app.library.sync_view_caches_in(&app.ui_state.i18n);
    read_pins
}

fn resolve_change_part(app: &mut Signex) -> Task<Message> {
    let Some(picker) = app.library.picker.as_mut() else {
        return Task::none();
    };
    let Some((path, summary)) = picker.shown_selection().cloned() else {
        return Task::none();
    };
    let target = match &picker.mode {
        PickerMode::ChangeComponent(session) => session.target.clone(),
        PickerMode::ChangePreview(change) => {
            let target = change.session.target.clone();
            picker.mode = PickerMode::ChangeComponent(Box::new(change.session.clone()));
            target
        }
        PickerMode::Place | PickerMode::Datasheets(_) => return Task::none(),
    };
    let Some(table) = app.library.table_of_row(&path, summary.row_id) else {
        crate::diagnostics::log_warning(format!(
            "Refresh the library and pick again: {} is no longer in it.",
            summary.internal_pn.as_str()
        ));
        return Task::none();
    };
    let open_libraries: Vec<(Uuid, std::path::PathBuf)> = app
        .library
        .open_libraries
        .iter()
        .map(|l| (l.library_id, l.root.clone()))
        .collect();
    let picked_row = summary.row_id;
    let row_id = signex_library::RowId::from_uuid(picked_row);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                resolve_placement(&path, &table, row_id, &open_libraries)
            })
            .await
            .unwrap_or_else(|e| Err(format!("part read worker failed: {e}")))
        },
        move |result| {
            Message::Library(LibraryMessage::PlacedPart(
                PlacedPartMsg::ChangePartResolved {
                    target: target.clone(),
                    row_id: picked_row,
                    result: result.map(Box::new),
                },
            ))
        },
    )
}

fn show_change_preview(
    app: &mut Signex,
    target: PlacedPartTarget,
    row_id: Uuid,
    result: Result<Box<ResolvedPlacement>, String>,
) -> Task<Message> {
    if let Some(window) = app.undocked_window_of_change(&target) {
        return app.run_in_window_document(window, |app| {
            app.show_change_preview(target, row_id, result)
        });
    }
    let session = match app.library.picker.as_ref().map(|p| &p.mode) {
        Some(PickerMode::ChangeComponent(session)) if session.target == target => {
            Some((**session).clone())
        }
        _ => None,
    };
    let Some(session) = session else {
        return Task::none();
    };
    let still_picked = app
        .library
        .picker
        .as_ref()
        .and_then(|p| p.selected.as_ref())
        .is_some_and(|(_, summary)| summary.row_id == row_id);
    if !still_picked {
        return Task::none();
    }
    let name = app.target_reference(&target);
    let resolved = match result {
        Ok(resolved) => *resolved,
        Err(detail) => {
            crate::diagnostics::log_warning(format!(
                "Pick another part to change {name}: {detail}"
            ));
            return Task::none();
        }
    };
    if resolved.is_power {
        crate::diagnostics::log_warning(format!(
            "Pick a component, not a power port, for {name}: {} is a power symbol.",
            resolved.internal_pn
        ));
        return Task::none();
    }
    let Some(doc) = app.target_document(&target) else {
        app.drop_change(&name, "the sheet or part changed");
        return Task::none();
    };
    let preview = change_component_preview(doc, target.symbol_id, &replacement_of(&resolved));
    if let Some(unit) = preview.missing_unit {
        crate::diagnostics::log_warning(format!(
            "Pick a part that has unit {unit}: the new part has no drawing for it, so {name} was not changed."
        ));
        return Task::none();
    }
    app.show_preview(
        session,
        resolved,
        preview,
        Vec::new(),
        ChangeScope::default(),
        None,
        ChangeStep::Pick,
    );
    Task::none()
}

fn back_out_of_change_preview(app: &mut Signex) -> Task<Message> {
    if let Some(picker) = app.library.picker.as_mut()
        && let PickerMode::ChangePreview(preview) = &picker.mode
    {
        picker.mode = PickerMode::ChangeComponent(Box::new(preview.session.clone()));
    }
    Task::none()
}

fn step_change(app: &mut Signex, step: ChangeStep) -> Task<Message> {
    let Some(picker) = app.library.picker.as_mut() else {
        return Task::none();
    };
    let shown = picker.shown_selection().map(|(_, summary)| summary.row_id);
    if let PickerMode::ChangePreview(change) = &mut picker.mode
        && (step == ChangeStep::Pick || change.compares_shown(shown))
    {
        change.step = step;
    }
    Task::none()
}

fn confirm_change_component(app: &mut Signex) -> Task<Message> {
    let Some(PickerState {
        mode: PickerMode::ChangePreview(change),
        ..
    }) = app.library.picker.as_ref().cloned()
    else {
        return Task::none();
    };
    if let Some(window) = app.undocked_window_of_change(&change.session.target) {
        return app.run_in_window_document(window, |app| app.confirm_change_component());
    }
    let ChangePreview {
        session,
        resolved,
        preview: shown,
        dropped,
        scope,
        pin_map,
        ..
    } = *change;
    let (target, reference) = (session.target.clone(), session.reference.clone());
    let mut replacement = replacement_of(&resolved);
    replacement.pin_map.clone_from(&pin_map);
    let Some(doc) = app.target_document(&target) else {
        app.drop_change(&reference, "the sheet or part changed meanwhile");
        return Task::none();
    };
    let blocker = doc
        .symbols
        .iter()
        .find(|s| s.uuid == target.symbol_id)
        .and_then(|symbol| app.change_blocker(&target, symbol));
    if let Some(advice) = blocker {
        app.library.picker = None;
        crate::diagnostics::log_warning(advice);
        return Task::none();
    }
    let fresh = change_component_preview(doc, target.symbol_id, &replacement);
    if fresh != shown {
        crate::diagnostics::log_warning(format!(
            "Review the changed pins and confirm again: the sheet changed since the preview of {reference}."
        ));
        app.show_preview(
            session,
            resolved,
            fresh,
            dropped,
            scope,
            pin_map,
            ChangeStep::Compare,
        );
        return Task::none();
    }
    if let Some(why) = &shown.refused {
        crate::diagnostics::log_warning(format!("Change the pin mapping of {reference}: {why}"));
        return Task::none();
    }
    let parts = match scope {
        ChangeScope::ThisPart => [target.symbol_id],
    };
    let plan = match app.change_plan(&target, &parts, &replacement, &dropped) {
        Ok(plan) => plan,
        Err(advice) => {
            app.library.picker = None;
            crate::diagnostics::log_warning(advice);
            return Task::none();
        }
    };
    app.library.picker = None;
    let (commands, checks): (Vec<Command>, Vec<(String, ComponentChangePreview)>) = plan
        .into_iter()
        .map(|(command, name, preview)| (command, (name, preview)))
        .unzip();
    // A part a locked union holds is skipped and named by the run.
    if !row_batch(app, RunShown::COMMAND, commands) {
        return Task::none();
    }
    // The new symbol's pictures wait to be copied into the project (#4367).
    app.note_library_pictures(&target.sheet, &resolved.internal_pn, &resolved.pictures);
    crate::diagnostics::log_info(format!(
        "{reference} now uses {}.",
        resolved.internal_pn.as_str()
    ));
    for (name, preview) in &checks {
        if let Some(line) = lost_connections_line(name, preview) {
            crate::diagnostics::log_warning(line);
        }
    }
    Task::none()
}

fn change_plan(
    app: &Signex,
    target: &PlacedPartTarget,
    parts: &[Uuid],
    replacement: &ComponentReplacement,
    dropped: &[String],
) -> Result<Vec<(Command, String, ComponentChangePreview)>, String> {
    let Some(doc) = app.target_document(target) else {
        return Ok(Vec::new());
    };
    let mut plan = Vec::new();
    for &symbol_id in parts {
        let Some(symbol) = doc.symbols.iter().find(|s| s.uuid == symbol_id) else {
            continue;
        };
        let one = PlacedPartTarget {
            symbol_id,
            ..target.clone()
        };
        if let Some(advice) = app.change_blocker(&one, symbol) {
            return Err(advice);
        }
        let name = part_name(symbol);
        let preview = change_component_preview(doc, symbol_id, replacement);
        if let Some(unit) = preview.missing_unit {
            return Err(format!(
                "Pick a part that has unit {unit}: the new part has no drawing for it, so {name} was not changed."
            ));
        }
        let kept: Vec<String> = replacement
            .user_parameters(doc, symbol_id)
            .into_iter()
            .filter(|p| !dropped.contains(p))
            .collect();
        let command = Command::ChangeComponent {
            symbol_id,
            replacement: replacement
                .clone()
                .keeping_parameters(doc, symbol_id, &kept),
        };
        plan.push((command, name, preview));
    }
    Ok(plan)
}

#[allow(
    clippy::too_many_arguments,
    reason = "the body of Signex::show_preview, which takes the same arguments"
)]
fn show_preview(
    app: &mut Signex,
    session: ChangeSession,
    resolved: ResolvedPlacement,
    preview: ComponentChangePreview,
    dropped: Vec<String>,
    scope: ChangeScope,
    pin_map: Option<PinMapping>,
    step: ChangeStep,
) {
    let symbol_id = session.target.symbol_id;
    let Some(doc) = app.target_document(&session.target) else {
        return;
    };
    let Some(symbol) = doc.symbols.iter().find(|s| s.uuid == symbol_id) else {
        return;
    };
    let mut replacement = replacement_of(&resolved);
    replacement.pin_map.clone_from(&pin_map);
    let user = replacement.user_parameters(doc, symbol_id);
    let rows = compare_rows(symbol, &replacement, &user);
    let dropped = dropped.into_iter().filter(|d| user.contains(d)).collect();
    let pins = pin_table(doc, symbol_id, &replacement);
    let pin_choices = pin_choices(doc, symbol_id, &replacement);
    if let Some(picker) = app.library.picker.as_mut() {
        picker.mode = PickerMode::ChangePreview(Box::new(ChangePreview {
            session,
            resolved,
            preview,
            rows,
            dropped,
            scope,
            pin_map,
            pins,
            pin_choices,
            step,
        }));
    }
}

fn change_blocker(app: &Signex, target: &PlacedPartTarget, symbol: &Symbol) -> Option<String> {
    let doc = app.held_document(target)?;
    app.change_blocker_on(&target.sheet, doc, target.symbol_id, symbol)
}

fn change_blocker_on(
    app: &Signex,
    sheet: &std::path::Path,
    doc: &signex_types::schematic::SchematicSheet,
    symbol_id: Uuid,
    symbol: &Symbol,
) -> Option<String> {
    let name = part_name(symbol);
    let docs = &app.document_state;
    let units = placed_unit_ids(doc, symbol_id);
    if units
        .iter()
        .any(|id| doc.symbols.iter().any(|s| s.uuid == *id && s.locked))
    {
        return Some(format!(
            "Unlock {name} in Properties to change its component: a unit of it is locked."
        ));
    }
    let reference = symbol.reference.trim();
    let may_have_units = symbol.unit > 1
        || doc.body_of(symbol).is_none_or(|lib| {
            lib.pins.iter().any(|p| p.unit > 1) || lib.graphics.iter().any(|g| g.unit > 1)
        });
    if reference.is_empty() || reference.ends_with('?') || !may_have_units {
        return None;
    }
    let placed_units: Vec<u32> = doc
        .symbols
        .iter()
        .filter(|s| units.contains(&s.uuid))
        .map(|s| s.unit)
        .collect();
    let project = docs.document_project(sheet);
    let fold = crate::app::state::project_case::fold_of(project);
    let key = |p: &std::path::Path| path_key_with(p, fold);
    let engines: std::collections::HashMap<String, (&std::path::PathBuf, &signex_engine::Engine)> =
        docs.engines.iter().map(|(p, e)| (key(p), (p, e))).collect();
    let owner = project.map(|p| p.path.clone());
    let mut reached = vec![sheet.to_path_buf()];
    reached.extend(project_pages(project));
    reached.extend(
        docs.engines
            .keys()
            .filter(|path| {
                owner.is_some() && docs.document_project(path).map(|p| p.path.clone()) == owner
            })
            .cloned(),
    );
    let mut seen: std::collections::HashSet<String> = reached.iter().map(|p| key(p)).collect();
    reached.retain({
        let mut first = std::collections::HashSet::new();
        move |p| first.insert(key(p))
    });
    let mut next = 0;
    while next < reached.len() {
        let path = reached[next].clone();
        next += 1;
        let Some((_, engine)) = engines.get(&key(&path)) else {
            continue;
        };
        let dir = path.parent().unwrap_or_else(|| std::path::Path::new(""));
        for child in &engine.document().child_sheets {
            // The stitcher's own resolution; a reference it would not
            // follow (blank, or escaping the sheet's folder) is not a
            // sheet of this hierarchy.
            let Ok(child_path) = resolve_child_reference_quiet(dir, &child.filename) else {
                continue;
            };
            if seen.insert(key(&child_path)) {
                reached.push(child_path);
            }
        }
    }
    let file = |path: &std::path::Path| {
        path.file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    };
    let (mut also_on, mut not_open) = (Vec::new(), Vec::new());
    for path in reached.iter().filter(|p| key(p) != key(sheet)) {
        match engines.get(&key(path)) {
            Some((_, engine)) => {
                let holds_a_unit = engine.document().symbols.iter().any(|s| {
                    s.reference.trim() == reference
                        && normalized_lib_id(&s.lib_id) == normalized_lib_id(&symbol.lib_id)
                        && !placed_units.contains(&s.unit)
                });
                if holds_a_unit {
                    also_on.push(file(path));
                }
            }
            None => not_open.push(file(path)),
        }
    }
    if !also_on.is_empty() {
        return Some(format!(
            "Change Component works on one sheet; units of {name} are also on: {}",
            also_on.join(", ")
        ));
    }
    (!not_open.is_empty()).then(|| {
        format!(
            "Open every sheet of the project to change {name}: not open: {}",
            not_open.join(", ")
        )
    })
}

fn undocked_window_of_change(app: &Signex, target: &PlacedPartTarget) -> Option<iced::window::Id> {
    if app.document_state.active_path.as_deref() == Some(target.sheet.as_path()) {
        return None;
    }
    app.undocked_canvas_window(&target.sheet)
}

fn target_document<'app>(
    app: &'app Signex,
    target: &PlacedPartTarget,
) -> Option<&'app signex_types::schematic::SchematicSheet> {
    if app.document_state.active_path.as_deref() != Some(target.sheet.as_path()) {
        return None;
    }
    app.held_document(target)
}

fn held_document<'app>(
    app: &'app Signex,
    target: &PlacedPartTarget,
) -> Option<&'app signex_types::schematic::SchematicSheet> {
    let engine = app.document_state.engines.get(&target.sheet)?;
    let doc = engine.document();
    (engine.instance_id() == target.engine_instance
        && doc.symbols.iter().any(|s| s.uuid == target.symbol_id))
    .then_some(doc)
}

fn target_reference(app: &Signex, target: &PlacedPartTarget) -> String {
    app.document_state
        .engines
        .get(&target.sheet)
        .and_then(|e| {
            e.document()
                .symbols
                .iter()
                .find(|s| s.uuid == target.symbol_id)
        })
        .map_or_else(|| "the part".to_string(), part_name)
}

fn drop_change(app: &mut Signex, name: &str, why: &str) {
    app.library.picker = None;
    crate::diagnostics::log_warning(format!(
        "Start Change Component again: {why}, so {name} was not changed."
    ));
}

/// The replacement the engine applies for a read part.
pub(crate) fn replacement_of(resolved: &ResolvedPlacement) -> ComponentReplacement {
    ComponentReplacement {
        lib_symbol: resolved.lib_symbol.clone(),
        library_id: Some(resolved.library_id),
        row_id: Some(resolved.row_id),
        library_version: resolved.library_version.clone(),
        stamp: Some(resolved.stamp.clone()),
        value: resolved.value.clone(),
        footprint: resolved.footprint.clone(),
        datasheet: resolved.datasheet.clone(),
        fields: resolved.fields.clone(),
        pin_map: None,
    }
}

/// One Messages line for a change that went ahead with lost, moved or
/// gained connections, within the panel's cut; `None` when it was clean.
fn lost_connections_line(reference: &str, preview: &ComponentChangePreview) -> Option<String> {
    if preview.is_clean() {
        return None;
    }
    let mut parts = Vec::new();
    for (what, pins) in [
        ("dangling", &preview.unmatched_connected),
        ("moved", &preview.moved_connected),
        ("gained", &preview.gained),
    ] {
        if !pins.is_empty() {
            parts.push(format!("{what} {}", pins.join(",")));
        }
    }
    let line = format!("Check the wires of {reference}: {}.", parts.join("; "));
    Some(crate::text_trunc::prefix_within_bytes(&line, 157).to_string())
}
