use crate::app::command::{Planned, RunShown, run_click};
use crate::app::engine_ids::app_ids;
use crate::ignore::IgnoreResult as _;
use iced::Task;
use signex_i18n::RenderTranslatable;

use super::super::*;

/// Fixed offset of a Duplicate, and the fallback of Smart Paste.
pub(crate) const DEFAULT_PASTE_OFFSET_MM: f64 = 5.08;

fn smart_paste_offset(app: &Signex) -> (f64, f64) {
    let default_offset = DEFAULT_PASTE_OFFSET_MM;
    let Some(snapshot) = app.active_render_snapshot() else {
        return (default_offset, default_offset);
    };
    let Some(copied) = app.interaction_state.clipboard.as_ref() else {
        return (default_offset, default_offset);
    };
    let Some(clipboard_min_x) = copied.bounds.map(|b| b.min_x) else {
        return (default_offset, default_offset);
    };
    let Some(content_bounds) = snapshot.content_bounds() else {
        return (default_offset, default_offset);
    };

    let margin = crate::canvas::grid::pitch_mm_exact(app.ui_state.grid_size_mm.max(2.54));
    let offset_x = (content_bounds.max_x - clipboard_min_x) + margin;
    (offset_x, margin)
}

/// What a Copy did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CopyOutcome {
    /// The in-app copy now holds the selection.
    Carried,
    /// Nothing in the selection can be carried; the in-app copy was cleared.
    NothingToCarry,
    /// No copy was made (nothing selected, no sheet, or an error that was
    /// logged); the in-app copy is as it was.
    Failed,
}

impl Signex {
    /// Cut is copy + delete, but Copy (`collect_selection_clipboard`)
    /// silently drops kinds it can't carry — `ChildSheet`/`SheetPin`
    /// today. Deleting those anyway would destroy them with nothing in
    /// the clipboard to restore on paste, so only the clipboard-carriable
    /// subset of the selection is cut; anything else stays selected and
    /// untouched (#341 — sheet clipboard support itself stays out of
    /// scope; Cut just can't silently eat what Copy drops).
    pub(crate) fn handle_selection_cut_requested(&mut self) -> Task<Message> {
        handle_selection_cut_requested(self)
    }

    /// Duplicate copies the selection (the copy is the clipboard, as for any
    /// Copy) and places it at once, shifted by a fixed offset.
    pub(crate) fn handle_selection_duplicate_requested(&mut self) -> Task<Message> {
        handle_selection_duplicate_requested(self)
    }

    pub(crate) fn handle_clipboard_smart_paste_requested(&mut self) {
        handle_clipboard_smart_paste_requested(self)
    }

    /// Copy the selection to the in-app clipboard; see [`CopyOutcome`].
    pub(crate) fn handle_selection_copy_requested(&mut self) -> CopyOutcome {
        handle_selection_copy_requested(self)
    }

    /// Paste: the copied content attaches to the cursor, Space / X / Y turn
    /// it, and one click places it as one undo step. A paste is single-shot.
    pub(crate) fn handle_clipboard_paste_requested(&mut self) {
        handle_clipboard_paste_requested(self)
    }

    /// Attach the copy to the cursor as a `kind` session (a paste or a
    /// stamp). Designators are given at each click, not here.
    pub(crate) fn arm_paste_session(&mut self, kind: crate::app::state::PlacementKind) {
        arm_paste_session(self, kind)
    }

    /// Smart Paste and Duplicate: place the copy now, shifted by a fixed
    /// offset from where it was copied, as one undo step.
    pub(crate) fn paste_with_offset(&mut self, offset_x: f64, offset_y: f64) {
        paste_with_offset(self, offset_x, offset_y)
    }

    /// The clipboard as it will land on the active sheet: the payload with
    /// the sheet's own copy of any body it already holds (so a ghost shows
    /// what lands), the sheet, and where the copy came from. `None` when
    /// there is nothing to paste or no sheet is active (silent: there is
    /// nothing to say), or when the sheet is read-only (reported in the
    /// Messages panel and as a notice).
    pub(crate) fn prepared_paste(
        &mut self,
    ) -> Option<(
        signex_engine::PlacementPayload,
        std::path::PathBuf,
        signex_types::schematic::Point,
    )> {
        prepared_paste(self)
    }
}

fn handle_selection_cut_requested(app: &mut Signex) -> Task<Message> {
    // A typed timing source lands first, so the copy carries it and the
    // undo of the cut brings it back (#3522).
    app.commit_active_timing_drafts();
    let selected = app.interaction_state.active_canvas().selected.clone();
    let (carriable, mut kept) = signex_engine::partition_cuttable(&selected);
    // Delete skips locked symbols; Cut must too, or Copy would overwrite
    // the clipboard with a symbol that then stays on the sheet (#1250).
    let (cuttable, skipped) = match app.document_state.active_engine() {
        Some(engine) => {
            let (command, skipped) =
                engine.without_locked(signex_engine::Command::DeleteSelection {
                    items: carriable.clone(),
                });
            match command {
                Some(signex_engine::Command::DeleteSelection { items }) => (items, skipped),
                _ => (Vec::new(), skipped),
            }
        }
        None => (carriable.clone(), Vec::new()),
    };
    crate::diagnostics::log_locked_skips(&skipped);
    kept.extend(carriable.into_iter().filter(|i| !cuttable.contains(i)));
    if cuttable.is_empty() {
        return Task::none();
    }

    app.interaction_state.active_canvas_mut().selected = cuttable;
    let previous_copy = app.interaction_state.clipboard.clone();
    let previous_text = app.interaction_state.clipboard_text.clone();
    let previous_board_copy = app.interaction_state.pcb_clipboard.clone();
    // Cut deletes only what the copy now holds: if the copy failed (the
    // reason is in the Messages panel), nothing is deleted.
    if app.handle_selection_copy_requested() != CopyOutcome::Carried {
        crate::diagnostics::log_warning(
            "Cut cancelled: the selection could not be copied, so nothing was deleted.",
        );
        app.interaction_state.clipboard = previous_copy;
        app.interaction_state.clipboard_text = previous_text;
        app.interaction_state.pcb_clipboard = previous_board_copy;
        app.interaction_state.active_canvas_mut().selected = selected;
        return Task::none();
    }
    // The system clipboard is written only once the delete went through;
    // a failed delete leaves the earlier copy in charge.
    if !app.handle_selection_delete_requested() {
        crate::diagnostics::log_warning(
            "Cut cancelled: the selection could not be deleted, so nothing was copied.",
        );
        app.interaction_state.clipboard = previous_copy;
        app.interaction_state.clipboard_text = previous_text;
        app.interaction_state.pcb_clipboard = previous_board_copy;
        app.interaction_state.active_canvas_mut().selected = selected;
        return Task::none();
    }
    app.interaction_state
        .active_canvas_mut()
        .selected
        .extend(kept);
    app.clipboard_write_task()
}

fn handle_selection_duplicate_requested(app: &mut Signex) -> Task<Message> {
    if app.interaction_state.active_canvas().selected.is_empty() || !app.has_active_schematic() {
        return app.finish_update();
    }

    // A failed copy must not paste whatever was on the clipboard before.
    let outcome = app.handle_selection_copy_requested();
    let write = app.mirror_copy_on_clipboard_task(outcome);
    if outcome != CopyOutcome::Carried {
        return Task::batch([write, app.finish_update()]);
    }
    // The offset paste itself happens once Next free numbering is ready.
    Task::batch([write, app.begin_paste(crate::app::PasteIntent::Duplicate)])
}

fn handle_clipboard_smart_paste_requested(app: &mut Signex) {
    let (offset_x, offset_y) = smart_paste_offset(app);
    app.paste_with_offset(offset_x, offset_y);
}

fn handle_selection_copy_requested(app: &mut Signex) -> CopyOutcome {
    let Some(engine) = app.document_state.active_engine() else {
        return CopyOutcome::Failed;
    };
    let selected = &app.interaction_state.active_canvas().selected;
    if selected.is_empty() {
        return CopyOutcome::Failed;
    }
    let grid = crate::canvas::grid::pitch_mm_exact(app.ui_state.grid_size_mm);
    match engine.copy_selection(selected, grid, &mut app_ids()) {
        Ok(Some(copied)) => {
            if let Some(line) = left_out_line(selected) {
                crate::diagnostics::log_info(line);
            }
            app.interaction_state.clipboard = Some(copied);
            app.interaction_state.pcb_clipboard = None;
            CopyOutcome::Carried
        }
        Ok(None) => {
            crate::diagnostics::log_info(
                "Copy: nothing in the selection can be copied (sheet symbols and sheet pins are not carried); the clipboard was emptied.",
            );
            app.interaction_state.clipboard = None;
            app.interaction_state.clipboard_text = None;
            app.interaction_state.pcb_clipboard = None;
            CopyOutcome::NothingToCarry
        }
        Err(error) => {
            crate::diagnostics::log_warning(format!("Copy failed: {error}."));
            CopyOutcome::Failed
        }
    }
}

/// The Messages line for what a Copy that carried part of `selected` left
/// out, by kind (#4359), or `None` when it left nothing out. A symbol field
/// and a harness entry travel with their symbol and connector, so they are
/// not named.
fn left_out_line(selected: &[signex_types::schematic::SelectedItem]) -> Option<String> {
    use signex_types::schematic::SelectedKind;

    let (_, left_out) = signex_engine::partition_cuttable(selected);
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for item in &left_out {
        if matches!(
            item.kind,
            SelectedKind::SymbolRefField
                | SelectedKind::SymbolValField
                | SelectedKind::SymbolParamField
                | SelectedKind::HarnessEntry
        ) {
            continue;
        }
        let kind = signex_engine::kind_label(item.kind);
        match counts.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, n)) => *n += 1,
            None => counts.push((kind, 1)),
        }
    }
    if counts.is_empty() {
        return None;
    }
    let listed: Vec<String> = counts
        .iter()
        .map(|(kind, n)| format!("{kind} ({n})"))
        .collect();
    Some(format!(
        "Copy: left out what the clipboard does not carry: {}. Bus entries, sheet symbols, sheet pins and drawings are not copied.",
        listed.join(", ")
    ))
}

fn handle_clipboard_paste_requested(app: &mut Signex) {
    app.arm_paste_session(crate::app::state::PlacementKind::Paste);
}

fn arm_paste_session(app: &mut Signex, kind: crate::app::state::PlacementKind) {
    let Some((payload, target, _origin)) = app.prepared_paste() else {
        return;
    };
    // A library read still in flight must not replace the paste on the
    // cursor when it finishes: a paste is the newest gesture.
    app.interaction_state.placement_epoch += 1;
    app.arm_placement_session(payload, &target, kind);
    app.refresh_paste_ghost();
}

fn paste_with_offset(app: &mut Signex, offset_x: f64, offset_y: f64) {
    let Some((payload, target, origin)) = app.prepared_paste() else {
        return;
    };
    let payload = app.paste_numbering(&target).apply(&payload);
    let at = signex_types::schematic::Point::new(origin.x + offset_x, origin.y + offset_y);
    match payload.place_commands(at, &mut app_ids()) {
        Ok(commands) if !commands.is_empty() => {
            let planned = Planned {
                commands,
                kept: (),
                step: None,
            };
            run_click(app, RunShown::COMMAND, planned).ignore("a refusal is already in Messages");
        }
        Ok(_) => {}
        Err(error) => crate::diagnostics::log_warning(format!(
            "Paste failed: the copy could not be placed ({error})."
        )),
    }
}

fn prepared_paste(
    app: &mut Signex,
) -> Option<(
    signex_engine::PlacementPayload,
    std::path::PathBuf,
    signex_types::schematic::Point,
)> {
    if app.interaction_state.clipboard.is_none() && app.interaction_state.pcb_clipboard.is_some() {
        crate::diagnostics::log_warning(
            "Paste: the clipboard holds board objects, which cannot be pasted on a schematic; nothing was pasted.",
        );
        return None;
    }
    let copied = app.interaction_state.clipboard.clone()?;
    let target = app.document_state.active_path.clone()?;
    let sheet = app.document_state.engines.get(&target)?.document();
    if sheet.unknown.newer_minor_source.is_some() {
        let detail = signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_PASTE_READ_ONLY)
            .arg("path", target.display().to_string());
        crate::diagnostics::log_worded_warning(format!("Paste failed: {}", detail.render_en_us()));
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::new(
            signex_i18n::ids::NOTICE_PASTE_FAILED,
            detail,
        ));
        return None;
    }
    let payload = copied.payload.clone();
    Some((payload, target, copied.origin))
}

/// The paste-numbering rule of a Smart Paste choice.
pub(crate) fn designator_rule(
    choice: crate::smart_paste::DesignatorChoice,
) -> crate::paste_prefs::PasteDesignators {
    match choice {
        crate::smart_paste::DesignatorChoice::NextFree => {
            crate::paste_prefs::PasteDesignators::NextFree
        }
        crate::smart_paste::DesignatorChoice::KeepIfFree => {
            crate::paste_prefs::PasteDesignators::KeepIfFree
        }
    }
}

/// A drawing's box in mm: its minimum and maximum corners.
type PreviewBox = ((f64, f64), (f64, f64));

/// The drawables of a copied fragment for the Smart Paste drawing, and
/// their box. `target_power` is the power nets of the sheet it lands on.
fn preview_shapes(
    fragment: &signex_types::schematic::SchematicSheet,
    target_power: &std::collections::HashSet<String>,
) -> (Vec<crate::smart_paste::PreviewShape>, PreviewBox) {
    use crate::smart_paste::PreviewShape;
    use signex_types::schematic::{SelectedItem, SelectedKind};
    let mut shapes = Vec::new();
    for w in &fragment.wires {
        shapes.push(PreviewShape::Line {
            from: (w.start.x, w.start.y),
            to: (w.end.x, w.end.y),
        });
    }
    let parts: Vec<SelectedItem> = fragment
        .symbols
        .iter()
        .map(|s| SelectedItem::new(s.uuid, SelectedKind::Symbol))
        .collect();
    let boxes = crate::schematic_runtime::selection::selection_boxes(
        fragment,
        &parts,
        &crate::schematic_runtime::Designators::new(),
        crate::schematic_runtime::WireWidths::default(),
    );
    for (symbol, b) in fragment.symbols.iter().zip(boxes) {
        let Some(b) = b else { continue };
        let reference = if symbol.is_power {
            symbol.value.clone()
        } else {
            symbol.reference.clone()
        };
        shapes.push(PreviewShape::Part {
            min: (b.min_x, b.min_y),
            max: (b.max_x, b.max_y),
            reference,
        });
    }
    let power = crate::smart_paste::plan::power_net_keys(fragment, target_power);
    for l in &fragment.labels {
        shapes.push(PreviewShape::Label {
            at: (l.position.x, l.position.y),
            net: l.text.clone(),
            power: crate::smart_paste::plan::keeps_name(l, &power),
        });
    }
    let mut lo = (f64::MAX, f64::MAX);
    let mut hi = (f64::MIN, f64::MIN);
    let mut grow = |x: f64, y: f64| {
        lo = (lo.0.min(x), lo.1.min(y));
        hi = (hi.0.max(x), hi.1.max(y));
    };
    for shape in &shapes {
        match shape {
            PreviewShape::Line { from, to } => {
                grow(from.0, from.1);
                grow(to.0, to.1);
            }
            PreviewShape::Part { min, max, .. } => {
                grow(min.0, min.1);
                grow(max.0, max.1);
            }
            PreviewShape::Label { at, .. } => grow(at.0, at.1),
        }
    }
    if shapes.is_empty() {
        return (shapes, ((0.0, 0.0), (0.0, 0.0)));
    }
    (shapes, (lo, hi))
}

impl Signex {
    /// Whether Paste Special opens the Smart Paste dialog: for a person in a
    /// window yes; for an agent (even in a window) or a headless run no, it
    /// pastes at once, since nobody would answer the dialog.
    pub(crate) fn smart_paste_opens_dialog(&self, request: &crate::app::PasteRequest) -> bool {
        smart_paste_opens_dialog(self, request)
    }

    /// Open the Smart Paste dialog for the copy (mockup row 155).
    pub(crate) fn open_smart_paste(&mut self) {
        open_smart_paste(self)
    }

    /// The offset and step Smart Paste starts with for `fragment`: its width
    /// on the grid plus one grid step, so the copies do not touch.
    pub(crate) fn smart_paste_step_mm(
        &self,
        fragment: &signex_types::schematic::SchematicSheet,
    ) -> f64 {
        smart_paste_step_mm(self, fragment)
    }

    /// The net names a paste onto `target` could join: `read`, the project's
    /// as read, and the target sheet's as they are now.
    pub(crate) fn paste_names_in_use(
        &self,
        target: &std::path::Path,
        read: std::collections::HashSet<String>,
    ) -> std::collections::HashSet<String> {
        paste_names_in_use(self, target, read)
    }

    /// The dialog's derived text and drawing: the clipboard summary, the
    /// copied nets, what Next free calls each copy, the shapes.
    fn refresh_smart_paste(&mut self) {
        refresh_smart_paste(self)
    }

    pub(crate) fn handle_smart_paste_message(
        &mut self,
        msg: crate::smart_paste::SmartPasteMsg,
    ) -> Task<Message> {
        handle_smart_paste_message(self, msg)
    }

    /// Paste: the copies attach to the cursor; one click places them all as
    /// ONE undo step (the paste session's click), Esc cancels. Designators
    /// follow the dialog's choice at that click.
    fn put_smart_paste_on_cursor(&mut self) {
        put_smart_paste_on_cursor(self)
    }
}

fn smart_paste_opens_dialog(app: &Signex, request: &crate::app::PasteRequest) -> bool {
    !request.from_agent && app.headless_answers().is_none()
}

fn open_smart_paste(app: &mut Signex) {
    if !app.has_active_schematic() {
        return;
    }
    let Some(copied) = app.interaction_state.clipboard.as_ref() else {
        crate::diagnostics::log_info(
            signex_i18n::t!(
                app.ui_state.i18n,
                signex_i18n::ids::SMART_PASTE_NOTHING_COPIED
            )
            .into_string(),
        );
        return;
    };
    let Some(target) = app.document_state.active_path.clone() else {
        return;
    };
    let step = app.smart_paste_step_mm(copied.payload.fragment());
    app.ui_state.smart_paste = Some(Box::new(crate::smart_paste::SmartPasteState::new(
        target, step,
    )));
    app.refresh_smart_paste();
}

fn smart_paste_step_mm(app: &Signex, fragment: &signex_types::schematic::SchematicSheet) -> f64 {
    let grid = crate::canvas::grid::pitch_mm_exact(app.ui_state.grid_size_mm.max(1.27));
    // Only the box is read: the target's power nets do not change it.
    let (_, ((x0, _), (x1, _))) = preview_shapes(fragment, &Default::default());
    let step = ((x1 - x0) / grid).ceil() * grid + grid;
    if step.is_finite() && step > 0.0 {
        step
    } else {
        DEFAULT_PASTE_OFFSET_MM
    }
}

fn paste_names_in_use(
    app: &Signex,
    target: &std::path::Path,
    mut read: std::collections::HashSet<String>,
) -> std::collections::HashSet<String> {
    if let Some(live) = app.document_state.engines.get(target) {
        read.extend(signex_net::sheet_net_names(live.document()).map(str::to_owned));
    }
    read
}

/// The power nets of the sheet `target` as it is now, by join key: a copied
/// label on one of them keeps its name (#4046).
pub(crate) fn paste_target_power(
    app: &Signex,
    target: &std::path::Path,
) -> std::collections::HashSet<String> {
    let engine = app.document_state.engines.get(target);
    engine
        .map(|live| crate::smart_paste::plan::sheet_power_keys(live.document()))
        .unwrap_or_default()
}

fn refresh_smart_paste(app: &mut Signex) {
    let Some(state) = app.ui_state.smart_paste.as_deref() else {
        return;
    };
    let Some(copied) = app.interaction_state.clipboard.as_ref() else {
        return;
    };
    let source = copied.payload.fragment().clone();
    let target_power = paste_target_power(app, &state.target);
    let mut input = state.input().ok();
    if let Some(input) = input.as_mut() {
        // The mapping always shows the Next free numbers.
        input.rewrite = None;
    }
    let mapping_under = |rule: crate::paste_prefs::PasteDesignators| {
        input.as_ref().map(|input| {
            let combined =
                crate::smart_paste::plan::copies_payload(&copied.payload, input, &target_power);
            let numbered = app
                .paste_numbering_with(&state.target, rule)
                .apply(&combined);
            crate::smart_paste::plan::designator_mapping(&source, numbered.fragment(), input.copies)
        })
    };
    let next_free = mapping_under(crate::paste_prefs::PasteDesignators::NextFree);
    let next_free_text = match (&next_free, input.as_ref()) {
        (Some(mapping), Some(input)) => {
            crate::smart_paste::plan::mapping_text(mapping, input.copies)
        }
        _ => String::new(),
    };
    // The preview labels each ghost with what the chosen rule calls it.
    let copy_references = match state.designators {
        crate::smart_paste::DesignatorChoice::NextFree => next_free,
        choice @ crate::smart_paste::DesignatorChoice::KeepIfFree => {
            mapping_under(designator_rule(choice))
        }
    }
    .unwrap_or_default();
    let summary = crate::smart_paste::ClipboardSummary {
        parts: source
            .symbols
            .iter()
            .filter(|s| !s.is_power && !s.reference.starts_with('#'))
            .map(|s| s.reference.clone())
            .collect(),
        wires: source.wires.len(),
        labels: source.labels.len(),
    };
    let copied_nets = crate::smart_paste::plan::copied_nets(&source, &target_power);
    // The project's names from the read made when the dialog opened, and
    // the target sheet's as they are now.
    let read = app
        .interaction_state
        .paste_counters
        .as_ref()
        .filter(|c| c.target == state.target)
        .map(|c| c.net_names.clone())
        .unwrap_or_default();
    let names_in_use = app.paste_names_in_use(&state.target, read);
    let unread_sheets = app
        .interaction_state
        .paste_unread_sheets
        .as_ref()
        .filter(|(target, _)| *target == state.target)
        .map(|(_, sheets)| sheets.clone())
        .unwrap_or_default();
    let (shapes, bounds) = preview_shapes(&source, &target_power);
    if let Some(state) = app.ui_state.smart_paste.as_deref_mut() {
        state.summary = summary;
        state.copied_nets = copied_nets;
        state.target_power = target_power;
        state.names_in_use = names_in_use;
        state.unread_sheets = unread_sheets;
        state.next_free_text = next_free_text;
        state.copy_references = copy_references;
        state.shapes = shapes;
        state.bounds = bounds;
    }
}

fn handle_smart_paste_message(
    app: &mut Signex,
    msg: crate::smart_paste::SmartPasteMsg,
) -> Task<Message> {
    use crate::smart_paste::SmartPasteMsg as M;
    let target = app.ui_state.smart_paste.as_ref().map(|s| s.target.clone());
    let moved = target
        .as_ref()
        .is_some_and(|t| Some(t) != app.document_state.active_path.as_ref());
    // The dialog paints in the main window; asked from an undocked
    // window, its events act on that window's sheet (#1910).
    if moved
        && let Some(window) = target
            .as_deref()
            .and_then(|t| app.undocked_canvas_window(t))
    {
        return app.run_in_window_document(window, |app| app.handle_smart_paste_message(msg));
    }
    if moved {
        app.ui_state.smart_paste = None;
        crate::diagnostics::log_info(
            signex_i18n::t!(
                app.ui_state.i18n,
                signex_i18n::ids::SMART_PASTE_SHEET_CHANGED
            )
            .into_string(),
        );
        return app.finish_update();
    }
    let Some(state) = app.ui_state.smart_paste.as_deref_mut() else {
        return app.finish_update();
    };
    match msg {
        M::ModePicked(mode) => state.mode = mode,
        M::OffsetXEdited(text) => state.offset_x = text,
        M::OffsetYEdited(text) => state.offset_y = text,
        M::CopiesEdited(text) => state.copies = text,
        M::StepXEdited(text) => state.step_x = text,
        M::StepYEdited(text) => state.step_y = text,
        M::DesignatorsPicked(choice) => state.designators = choice,
        M::NetsPicked(choice) => state.nets = choice,
        M::PatternEdited(text) => state.pattern = text,
        M::StartEdited(text) => state.start = text,
        M::FirstCopyDragged { dx, dy } => state.set_first_offset(dx, dy),
        M::Cancelled => {
            app.ui_state.smart_paste = None;
            return app.finish_update();
        }
        M::PasteConfirmed => {
            app.put_smart_paste_on_cursor();
            return app.finish_update();
        }
    }
    app.refresh_smart_paste();
    app.finish_update()
}

fn put_smart_paste_on_cursor(app: &mut Signex) {
    // The sheet may have changed since the last edit of the dialog.
    app.refresh_smart_paste();
    let Some(state) = app.ui_state.smart_paste.as_deref() else {
        return;
    };
    let input = match state.input() {
        Ok(input) => input,
        Err(_) => return,
    };
    let target_power = state.target_power.clone();
    let taken = state.taken_names();
    if !taken.is_empty() {
        crate::diagnostics::log_warning(
            signex_i18n::t!(
                app.ui_state.i18n,
                signex_i18n::ids::SMART_PASTE_NAMES_TAKEN,
                "names" => taken.join(", ")
            )
            .into_string(),
        );
        return;
    }
    let unread = state.unread_sheets_text();
    if !unread.is_empty() {
        crate::diagnostics::log_warning(
            signex_i18n::t!(
                app.ui_state.i18n,
                signex_i18n::ids::SMART_PASTE_SHEET_UNREAD,
                "sheets" => unread
            )
            .into_string(),
        );
        return;
    }
    let Some((payload, target, _origin)) = app.prepared_paste() else {
        return;
    };
    let copies = crate::smart_paste::plan::copies_payload(&payload, &input, &target_power);
    app.ui_state.smart_paste = None;
    // A library read still in flight must not replace the paste on the
    // cursor when it finishes: a paste is the newest gesture.
    app.interaction_state.placement_epoch += 1;
    app.arm_placement_session(copies, &target, crate::app::state::PlacementKind::Paste);
    app.interaction_state.paste_designators_override = Some(designator_rule(input.designators));
    app.refresh_paste_ghost();
}
