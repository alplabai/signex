//! The placement session: a library part attached to the cursor.
//!
//! Armed by `handle_library_component_resolved` (library_place.rs), turned
//! by Space / X / Y, edited from the Tab form, committed by a click and
//! dropped by Esc, right-click, a tool change, a sheet switch or a document
//! close. Everything here mutates app state only through `update`; the
//! commit is ONE engine batch, so a click is one undo step.
//!
//! The designator is recomputed from the engine's document at every click,
//! not carried forward, so the clicks give R1, R2, R3 and an undone part
//! frees its number. A designator typed in the Tab form is used by the next
//! click, then stepped with `increment_designator`.

use std::path::Path;

use crate::app::command::{Planned, RunShown, run_click};
use crate::app::engine_ids::app_ids;
use iced::Task;
use signex_engine::{Command, MirrorAxis, PlacementPayload};
use signex_types::schematic::Point;

use crate::app::state::{PlacementKind, PlacementSession};
use crate::app::{Message, Signex, Tool};
use crate::canvas::PlacementGhost;

/// What the Tab form shows for the part on the cursor.
pub(crate) struct PlacementForm {
    pub value: String,
    pub designator: String,
    pub rotation: f64,
}

impl Signex {
    /// Arm a session for `payload` on `target_sheet`. Cancels every other
    /// armed tool first, so a leftover ghost or half-drawn wire cannot
    /// survive into the session.
    pub(crate) fn arm_placement_session(
        &mut self,
        payload: PlacementPayload,
        target_sheet: &Path,
        kind: PlacementKind,
    ) {
        arm_placement_session(self, payload, target_sheet, kind)
    }

    /// Drop the session, if any, and invalidate every library read still in
    /// flight. Returns whether a session was armed.
    pub(crate) fn drop_placement_session(&mut self) -> bool {
        drop_placement_session(self)
    }

    /// [`Self::drop_placement_session`] for the places that also own the
    /// tool: a session that ends leaves no placement tool behind.
    pub(crate) fn cancel_placement_session(&mut self) {
        cancel_placement_session(self)
    }

    /// End the session when the sheet it was armed for no longer has an
    /// engine (its tab closed clean, its project closed): there is nothing
    /// left to place into.
    pub(crate) fn cancel_placement_session_if_sheet_gone(&mut self) {
        cancel_placement_session_if_sheet_gone(self)
    }

    /// The ghost the window showing `window_id` draws: the session's, or the
    /// device sheet symbol's on the cursor (#3511), when that window shows
    /// the sheet it was armed for.
    pub fn placement_ghost_for_window(
        &self,
        window_id: iced::window::Id,
    ) -> Option<&PlacementGhost> {
        placement_ghost_for_window(self, window_id)
    }

    /// What the Tab form starts from: the part's value, the designator the
    /// next click would use, and its rotation.
    pub(crate) fn placement_form(&self) -> Option<PlacementForm> {
        placement_form(self)
    }

    /// The designator the next click gives the part; `None` for pasted
    /// content, which keeps its own.
    fn next_placement_reference(&self, session: &PlacementSession) -> Option<String> {
        next_placement_reference(self, session)
    }

    /// `typed`, or the first designator stepped from it that no symbol in
    /// `sheet`'s project uses, so a typed `R1` never makes a second `R1`.
    pub(crate) fn free_designator_from(&self, sheet: &Path, typed: &str) -> String {
        free_designator_from(self, sheet, typed)
    }

    /// Keep the designator the ghost shows equal to the one the next click
    /// would use: after a Tab override, a commit, or an undo that freed a
    /// number. Cheap, so it runs after every update.
    pub(crate) fn refresh_placement_reference(&mut self) {
        refresh_placement_reference(self)
    }

    /// Redraw a paste's ghost with the designators its next click gives, from
    /// the same numbering the click uses. Not per update: the numbering walks
    /// the sheet, so it runs when the ghost changes (armed, turned, placed).
    pub(crate) fn refresh_paste_ghost(&mut self) {
        refresh_paste_ghost(self)
    }

    /// The payload of a pasted `session` as its click numbers it: by its own
    /// rule when it carries one (a reuse block's Keep unless taken, #3512),
    /// else by the paste rule.
    fn numbered_paste(&self, session: &PlacementSession) -> PlacementPayload {
        numbered_paste(self, session)
    }

    /// A click at `(x, y)` (already snapped): place the payload there as one
    /// undo step and stay armed for the next copy.
    pub(crate) fn handle_placement_click(&mut self, x: f64, y: f64) -> Task<Message> {
        handle_placement_click(self, x, y)
    }

    /// `payload` with each part's designator and value in the font the Tab
    /// form picked, as a label click does (#3482). Pasted content, and a
    /// part copied with its own fonts while the form is still on the sheet's
    /// default, keep their fonts.
    fn in_form_font(&self, payload: PlacementPayload, is_paste: bool) -> PlacementPayload {
        in_form_font(self, payload, is_paste)
    }

    /// Commit `payload` with its origin at `at` on the sheet an edit acts on,
    /// as ONE undo step, by a click; `place_component` from operands runs the
    /// same commands (#2199). Returns the placed symbols' uuids, or why
    /// nothing was placed.
    fn place_part_at(
        &mut self,
        payload: &PlacementPayload,
        at: Point,
    ) -> Result<std::collections::HashSet<uuid::Uuid>, String> {
        place_part_at(self, payload, at)
    }

    /// Step a typed designator and redraw the ghost with the next one; a
    /// one-shot session (paste) ends here. `used` is the designator the
    /// click placed, which differs from the typed one when that was taken.
    fn after_placement_commit(&mut self, used: Option<&str>) {
        after_placement_commit(self, used)
    }

    /// Space: turn the part on the cursor. `false` when none is armed, so
    /// the caller turns the selection instead.
    pub(crate) fn rotate_placement(&mut self, clockwise: bool) -> bool {
        rotate_placement(self, clockwise)
    }

    /// X / Y: mirror the part on the cursor.
    pub(crate) fn mirror_placement(&mut self, axis: MirrorAxis) -> bool {
        mirror_placement(self, axis)
    }

    fn turn_placement(
        &mut self,
        turn: impl FnOnce(&PlacementPayload) -> Result<PlacementPayload, signex_engine::EngineError>,
    ) -> bool {
        turn_placement(self, turn)
    }

    /// Tab form: the value typed for the next part.
    pub(crate) fn set_placement_value(&mut self, text: &str) {
        set_placement_value(self, text)
    }

    /// Tab form: the designator typed for the next part (blank = automatic).
    pub(crate) fn set_placement_designator(&mut self, text: &str) {
        set_placement_designator(self, text)
    }

    /// Tab form: the rotation picked for the next part.
    pub(crate) fn set_placement_rotation(&mut self, degrees: f64) {
        set_placement_rotation(self, degrees)
    }
}

fn arm_placement_session(
    app: &mut Signex,
    payload: PlacementPayload,
    target_sheet: &Path,
    kind: PlacementKind,
) {
    // Arming is not a cancel: reads still in flight keep the token they
    // were issued, so the latest pick can still arm (see
    // `InteractionState::placement_epoch`).
    // Nor does it end the command row waiting for this part's result
    // line (#3290): the clear below drops the previous session as a
    // cancel, so the row is kept across it.
    let token = app.interaction_state.placement_epoch;
    let waiting = app.ui_state.command_log.log.take_placement();
    app.clear_transient_schematic_tool_state();
    app.interaction_state.placement_epoch = token;
    if let Some(seq) = waiting {
        app.ui_state.command_log.log.await_placement(seq);
    }
    app.clear_ghost_previews();
    app.interaction_state.current_tool = Tool::Component;
    app.interaction_state.placement = Some(PlacementSession::new(
        payload,
        target_sheet.to_path_buf(),
        kind,
    ));
}

fn drop_placement_session(app: &mut Signex) -> bool {
    app.interaction_state.placement_epoch += 1;
    app.note_placement_cancelled();
    app.interaction_state.placement.take().is_some()
}

fn cancel_placement_session(app: &mut Signex) {
    if app.drop_placement_session() {
        app.interaction_state.current_tool = Tool::Select;
        app.interaction_state.active_canvas_mut().tool_preview = None;
    }
}

fn cancel_placement_session_if_sheet_gone(app: &mut Signex) {
    let gone = app
        .interaction_state
        .placement
        .as_ref()
        .is_some_and(|s| !app.document_state.engines.contains_key(&s.target_sheet));
    if gone {
        app.cancel_placement_session();
    }
}

fn placement_ghost_for_window(
    app: &Signex,
    window_id: iced::window::Id,
) -> Option<&PlacementGhost> {
    use crate::app::state::WindowKind;
    let (target, ghost) = match app.interaction_state.placement.as_ref() {
        Some(session) => (&session.target_sheet, &session.ghost),
        None => {
            let placing = app.ui_state.device_sheet.placing.as_deref()?;
            (&placing.target, &placing.ghost)
        }
    };
    let shown = if app.ui_state.main_window_id == Some(window_id) {
        app.document_state.active_path.as_deref()?
    } else {
        match app.ui_state.windows.get(&window_id)? {
            WindowKind::UndockedTab { path, .. } => path.as_path(),
            _ => return None,
        }
    };
    (shown == target.as_path()).then_some(ghost)
}

fn placement_form(app: &Signex) -> Option<PlacementForm> {
    let session = app.interaction_state.placement.as_ref()?;
    let symbol = session.payload.lone_symbol()?;
    Some(PlacementForm {
        value: symbol.value.clone(),
        designator: app.next_placement_reference(session)?,
        rotation: symbol.rotation,
    })
}

fn next_placement_reference(app: &Signex, session: &PlacementSession) -> Option<String> {
    let prefix = session.kind.prefix()?;
    Some(match session.reference_override.as_deref() {
        Some(typed) => app.free_designator_from(&session.target_sheet, typed),
        None => app.next_designator_in_sheet(&session.target_sheet, prefix),
    })
}

fn free_designator_from(app: &Signex, sheet: &Path, typed: &str) -> String {
    let used: std::collections::HashSet<&str> = app.used_designators(sheet).into_iter().collect();
    let mut candidate = typed.to_owned();
    while used.contains(candidate.as_str()) {
        match Signex::increment_designator(&candidate) {
            Some(next) => candidate = next,
            None => break,
        }
    }
    candidate
}

fn refresh_placement_reference(app: &mut Signex) {
    let Some(session) = app.interaction_state.placement.as_ref() else {
        return;
    };
    let Some(next) = app.next_placement_reference(session) else {
        return;
    };
    let stale = session
        .payload
        .lone_symbol()
        .is_some_and(|s| s.reference != next);
    if stale && let Some(session) = app.interaction_state.placement.as_mut() {
        let payload = session.payload.map_symbols(|s| s.reference = next.clone());
        session.set_payload(payload);
    }
}

fn refresh_paste_ghost(app: &mut Signex) {
    let Some(session) = app.interaction_state.placement.as_ref() else {
        return;
    };
    if !session.kind.is_paste() {
        return;
    }
    let numbered = app.numbered_paste(session);
    if let Some(session) = app.interaction_state.placement.as_mut() {
        session.ghost = PlacementGhost::new(&numbered);
    }
}

fn numbered_paste(app: &Signex, session: &PlacementSession) -> PlacementPayload {
    let mut numbering = match session.designators {
        Some(mode) => app.paste_numbering_with(&session.target_sheet, mode),
        None => app.paste_numbering(&session.target_sheet),
    };
    numbering.apply(&session.payload)
}

fn handle_placement_click(app: &mut Signex, x: f64, y: f64) -> Task<Message> {
    app.cancel_placement_session_if_sheet_gone();
    if let Some(refused) = crate::app::handlers::paste::refuse_click(app) {
        return refused;
    }
    let Some(session) = app.interaction_state.placement.as_ref() else {
        return Task::none();
    };
    if app.document_state.active_path.as_deref() != Some(session.target_sheet.as_path()) {
        // A click in another window: the part belongs to the sheet it
        // was armed for, so nothing lands here and the session stays.
        let message = format!(
            "The part on the cursor belongs to {}; click on that sheet to place it.",
            session.target_sheet.display()
        );
        crate::diagnostics::log_warning(message);
        return Task::none();
    }
    let reference = app.next_placement_reference(session);
    let renumbered = match (session.reference_override.as_deref(), &reference) {
        (Some(typed), Some(used)) if typed != used => Some(format!(
            "Designator {typed} is already used on this sheet; the part is placed as {used}."
        )),
        _ => None,
    };
    let target = session.target_sheet.clone();
    let is_paste = session.kind.is_paste();
    let payload = match &reference {
        Some(reference) => session
            .payload
            .map_symbols(|s| s.reference = reference.clone()),
        None => app.numbered_paste(session),
    };
    let payload = app.in_form_font(payload, session.kind.is_paste());
    let placed = match app.place_part_at(&payload, Point::new(x, y)) {
        Ok(placed) => placed,
        Err(detail) => {
            app.report_place_failure(crate::app::state::untranslated(detail));
            return Task::none();
        }
    };
    if is_paste {
        // A part from another project brings its picture (#4367).
        app.note_pasted_pictures(payload.fragment(), &target);
    }
    // Said once the part is down, on a row whose Show selects one of the
    // units placed (#2897).
    if let Some(line) = renumbered {
        match placed.iter().min() {
            Some(part) => crate::diagnostics::log_part_warning(line, &target, *part),
            None => crate::diagnostics::log_warning(line),
        }
    }
    if let Some(designator) = reference.as_deref() {
        app.note_placement_committed(designator, [x, y]);
    }
    app.after_placement_commit(reference.as_deref());
    // A body text of the part may name a font this machine lacks (#4435).
    app.report_missing_fonts(&target);
    Task::none()
}

fn in_form_font(app: &Signex, payload: PlacementPayload, is_paste: bool) -> PlacementPayload {
    let form = app.document_view.panel_ctx.pre_placement.as_ref();
    let Some(pp) = form.filter(|_| !is_paste) else {
        return payload;
    };
    let family = app.document_state.placed_font_family_from_form(&pp.font);
    if family == app.document_state.placed_font_family() {
        return payload;
    }
    payload.map_symbols(|s| {
        for text in [s.ref_text.as_mut(), s.val_text.as_mut()]
            .into_iter()
            .flatten()
        {
            text.font_family = family.clone();
        }
    })
}

fn place_part_at(
    app: &mut Signex,
    payload: &PlacementPayload,
    at: Point,
) -> Result<std::collections::HashSet<uuid::Uuid>, String> {
    let commands = payload_commands(payload, at)?;
    let kept = placed_symbols(&commands);
    match run_click(
        app,
        RunShown::PLACED_BATCH,
        Planned {
            commands,
            kept,
            step: None,
        },
    ) {
        Ok(landed) if landed.changed => {
            if let Some(sheet) = app.document_state.edit_path() {
                warn_of_placed_versions(app, sheet, &landed.kept);
            }
            Ok(landed.kept)
        }
        // A refusal is in Messages; an unchanged sheet has no part either.
        Ok(_) | Err(_) => Err(NO_PART_PLACED.to_string()),
    }
}

/// The answer of a part, a paste or a file's content that did not land.
pub(crate) const NO_PART_PLACED: &str = "Nothing was placed; see the log for details.";

/// The commands that place `payload` with its origin at `at`.
pub(crate) fn payload_commands(
    payload: &PlacementPayload,
    at: Point,
) -> Result<Vec<Command>, String> {
    payload
        .place_commands(at, &mut app_ids())
        .map_err(|error| format!("It could not be placed: {error}"))
}

/// The symbols `commands` place.
pub(crate) fn placed_symbols(commands: &[Command]) -> std::collections::HashSet<uuid::Uuid> {
    commands
        .iter()
        .filter_map(|c| match c {
            Command::PlaceSymbol { symbol } => Some(symbol.uuid),
            _ => None,
        })
        .collect()
}

/// Say which of the symbols `placed` on `sheet` have another version of their
/// part there.
pub(crate) fn warn_of_placed_versions(
    app: &Signex,
    sheet: &Path,
    placed: &std::collections::HashSet<uuid::Uuid>,
) {
    app.warn_mixed_version_parts(&[(sheet.to_path_buf(), placed.clone())].into());
}

fn after_placement_commit(app: &mut Signex, used: Option<&str>) {
    let Some(session) = app.interaction_state.placement.as_mut() else {
        return;
    };
    if session.kind.ends_after_click() {
        app.cancel_placement_session();
        return;
    }
    session.reference_override = session
        .reference_override
        .as_ref()
        .and(used)
        .and_then(Signex::increment_designator);
    app.refresh_placement_reference();
    app.refresh_paste_ghost();
}

fn rotate_placement(app: &mut Signex, clockwise: bool) -> bool {
    app.turn_placement(|payload| payload.rotate(clockwise))
}

fn mirror_placement(app: &mut Signex, axis: MirrorAxis) -> bool {
    app.turn_placement(|payload| payload.mirror(axis))
}

fn turn_placement(
    app: &mut Signex,
    turn: impl FnOnce(&PlacementPayload) -> Result<PlacementPayload, signex_engine::EngineError>,
) -> bool {
    let Some(session) = app.interaction_state.placement.as_mut() else {
        return false;
    };
    match turn(&session.payload) {
        Ok(payload) => session.set_payload(payload),
        Err(error) => crate::diagnostics::log_warning(format!(
            "The part on the cursor could not be turned: {error}"
        )),
    }
    app.refresh_paste_ghost();
    true
}

fn set_placement_value(app: &mut Signex, text: &str) {
    let value = text.trim();
    if value.is_empty() {
        return;
    }
    if let Some(session) = app.interaction_state.placement.as_mut()
        && !session.kind.is_paste()
    {
        let payload = session.payload.map_symbols(|s| s.value = value.to_owned());
        session.set_payload(payload);
    }
}

fn set_placement_designator(app: &mut Signex, text: &str) {
    if let Some(session) = app.interaction_state.placement.as_mut() {
        let text = text.trim();
        session.reference_override = (!text.is_empty()).then(|| text.to_owned());
    }
    app.refresh_placement_reference();
}

fn set_placement_rotation(app: &mut Signex, degrees: f64) {
    let Some(session) = app.interaction_state.placement.as_mut() else {
        return;
    };
    if session.kind.is_paste() {
        return;
    }
    match session.payload.with_rotation(degrees) {
        Ok(payload) => session.set_payload(payload),
        Err(error) => crate::diagnostics::log_warning(format!(
            "The part on the cursor could not be rotated: {error}"
        )),
    }
}
