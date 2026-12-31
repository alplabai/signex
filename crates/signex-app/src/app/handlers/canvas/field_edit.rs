//! In-place editing of an object's text (#1255, #1670): double-click and the
//! `edit_*` commands open the one inline editor on a label, a text note or a
//! part's designator, value or footprint, and Enter commits it through the
//! same engine edit Properties uses.

use iced::Task;
use iced::widget::operation;
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::super::super::*;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::{refuse_early, row_batch};

/// The editor's placeholder, which names the field being edited; none for
/// a label or a text note.
pub(crate) fn editor_placeholder(kind: SelectedKind) -> Option<signex_i18n::MessageId> {
    use signex_i18n::ids;
    match kind {
        SelectedKind::SymbolRefField => Some(ids::PLACEHOLDER_TEXT_EDIT_DESIGNATOR),
        SelectedKind::SymbolValField => Some(ids::PLACEHOLDER_TEXT_EDIT_VALUE),
        SelectedKind::Symbol => Some(ids::PLACEHOLDER_TEXT_EDIT_FOOTPRINT),
        _ => None,
    }
}

/// The field Tab goes on to from `state` (mockup row 65): designator, value,
/// footprint, and no further. A power port's one text is its net name, so
/// it has no next field.
pub(crate) fn next_part_field(
    sheet: &signex_types::schematic::SchematicSheet,
    state: &TextEditState,
) -> Option<SelectedKind> {
    let next = match state.kind {
        SelectedKind::SymbolRefField => SelectedKind::SymbolValField,
        SelectedKind::SymbolValField => SelectedKind::Symbol,
        _ => return None,
    };
    let is_port = sheet
        .symbols
        .iter()
        .any(|s| s.uuid == state.uuid && s.is_power);
    (!is_port).then_some(next)
}

/// The item a `target` command edits when pointed at `item`, if it can.
fn item_for(target: TextEditTarget, item: SelectedItem) -> Option<SelectedItem> {
    use SelectedKind::*;
    let part = matches!(item.kind, Symbol | SymbolRefField | SymbolValField);
    let kind = match target {
        TextEditTarget::Value if part => SymbolValField,
        TextEditTarget::Designator if part => SymbolRefField,
        TextEditTarget::FootprintField if part => Symbol,
        TextEditTarget::Text => match item.kind {
            Label | TextNote | SymbolRefField | SymbolValField => item.kind,
            Symbol => SymbolRefField,
            _ => return None,
        },
        _ => return None,
    };
    Some(SelectedItem::new(item.uuid, kind))
}

/// What the user is told when `target` finds nothing to edit.
fn nothing_to_edit(target: TextEditTarget) -> &'static str {
    match target {
        TextEditTarget::Value => "Edit value: point at a part, or select one part, first",
        TextEditTarget::Designator => {
            "Edit reference designator: point at a part, or select one part, first"
        }
        TextEditTarget::FootprintField => {
            "Edit footprint field: point at a part, or select one part, first"
        }
        TextEditTarget::Text => {
            "Edit text in place: point at a label, a text note or a part, or select one, first"
        }
    }
}

impl Signex {
    /// Focus the editor that just opened and select its text.
    fn focus_text_edit() -> Task<Message> {
        focus_text_edit()
    }

    /// Open the editor on `item`. `false` when the item has no text to edit
    /// on the active sheet.
    pub(crate) fn begin_text_edit(&mut self, item: SelectedItem) -> bool {
        begin_text_edit(self, item)
    }

    /// Drop the symbol card and the net card: the pointer is no longer on
    /// the canvas.
    pub(crate) fn clear_canvas_hover(&mut self) {
        clear_canvas_hover(self)
    }

    /// The part the selection is, when it is one part (its body, its
    /// designator or its value, alone or together, as a box select takes
    /// them), else the one selected object.
    fn single_selected_item(&self) -> Option<SelectedItem> {
        single_selected_item(self)
    }

    /// The item `target` edits: the object under the cursor, else the single
    /// selection.
    fn text_edit_item(&self, target: TextEditTarget) -> Option<SelectedItem> {
        text_edit_item(self, target)
    }

    /// A field-edit command (F2, V, U, F): open the editor, or say in the
    /// Messages panel why not.
    pub(crate) fn request_text_edit(&mut self, target: TextEditTarget) -> Task<Message> {
        request_text_edit(self, target)
    }

    /// Tab in the editor: commit the field as Enter does and open the
    /// part's next one. On a field with no next one the editor stays as it
    /// is. A move is not a new use, so the key hint's count stays.
    pub(crate) fn advance_text_edit(&mut self) -> Task<Message> {
        advance_text_edit(self)
    }

    /// Double-click on a field: open its editor. `None` when `item` has no
    /// text to edit. A power port's net name is part of the port, so a
    /// double-click anywhere on the port edits it.
    pub(super) fn open_text_edit_on_double_click(
        &mut self,
        item: SelectedItem,
    ) -> Option<Task<Message>> {
        open_text_edit_on_double_click(self, item)
    }

    /// Whether `item` is a power port on the active sheet.
    fn is_active_power_port(&self, item: SelectedItem) -> bool {
        is_active_power_port(self, item)
    }

    /// Commit the editor's text through the engine edit Properties uses; one
    /// undo step. An unchanged text records nothing.
    pub(crate) fn commit_text_edit(&mut self, state: TextEditState) {
        commit_text_edit(self, state)
    }

    /// Why `state` can no longer be committed, if it cannot: its sheet or
    /// placement is not the one in view, or its object is gone.
    fn stale_text_edit(&self, state: &TextEditState) -> Option<&'static str> {
        stale_text_edit(self, state)
    }

    /// Close the editor when the document under it changed (undo, redo, a
    /// placement switch), saying so when typed text is dropped.
    pub(crate) fn close_text_edit(&mut self, why: &str) {
        close_text_edit(self, why)
    }
}

fn focus_text_edit() -> Task<Message> {
    Task::batch([
        operation::focus(crate::app::contracts::TEXT_EDIT_INPUT_ID.clone()),
        operation::text_input::select_all(crate::app::contracts::TEXT_EDIT_INPUT_ID.clone()),
    ])
}

fn begin_text_edit(app: &mut Signex, item: SelectedItem) -> bool {
    let Some(engine) = app.document_state.active_engine() else {
        return false;
    };
    let sheet = engine.document();
    // A power port's designator is never drawn; its text is the net name,
    // so a designator edit becomes the Value edit Properties uses (#1799).
    let item = match item.kind {
        SelectedKind::SymbolRefField
            if sheet
                .symbols
                .iter()
                .any(|s| s.uuid == item.uuid && s.is_power) =>
        {
            SelectedItem::new(item.uuid, SelectedKind::SymbolValField)
        }
        _ => item,
    };
    let sheet_path = app.sheet_in_view().map(std::path::Path::to_path_buf);
    let state = |text: String, at: signex_types::schematic::Point| TextEditState {
        uuid: item.uuid,
        kind: item.kind,
        original_text: text.clone(),
        text,
        world_x: at.x,
        world_y: at.y,
        sheet: sheet_path.clone(),
        placement: sheet_path
            .as_deref()
            .filter(|_| item.kind == SelectedKind::SymbolRefField)
            .and_then(|p| app.shown_placement(p)),
    };
    let opened = match item.kind {
        SelectedKind::Label => sheet
            .labels
            .iter()
            .find(|l| l.uuid == item.uuid)
            .map(|l| state(l.text.clone(), l.position)),
        SelectedKind::TextNote => sheet
            .text_notes
            .iter()
            .find(|t| t.uuid == item.uuid)
            .map(|t| state(t.text.clone(), t.position)),
        SelectedKind::SymbolRefField | SelectedKind::SymbolValField | SelectedKind::Symbol => {
            sheet.symbols.iter().find(|s| s.uuid == item.uuid).map(|s| {
                let (text, field) = match item.kind {
                    SelectedKind::SymbolRefField => (
                        app.shown_designator(s).to_owned(),
                        s.ref_text.as_ref().map(std::borrow::Cow::Borrowed),
                    ),
                    SelectedKind::SymbolValField => (s.value.clone(), sheet.drawn_value_text(s)),
                    _ => (s.footprint.clone(), None),
                };
                let at = field
                    .filter(|f| !f.hidden)
                    .map_or(s.position, |f| f.position);
                state(text, at)
            })
        }
        _ => None,
    };
    let Some(opened) = opened else {
        return false;
    };
    app.interaction_state.editing_text = Some(opened);
    // The editor's key hint counts its first uses.
    app.ui_state.text_edit_opens = app.ui_state.text_edit_opens.saturating_add(1);
    // A hover card left on screen would cover the editor (#1770).
    app.clear_canvas_hover();
    true
}

fn clear_canvas_hover(app: &mut Signex) {
    app.document_view.net_nav.hover.card = None;
    app.document_view.net_nav.hover.candidate = None;
    app.interaction_state.hover_symbol_uuid = None;
    app.interaction_state.hover_started_at = None;
    app.interaction_state.hover_screen_pos = None;
    app.interaction_state.hover_font_family = None;
    app.ui_state.annotations.hovered_badge = None;
    app.clear_timing_lane_hover();
}

fn single_selected_item(app: &Signex) -> Option<SelectedItem> {
    let selected = &app.interaction_state.active_canvas().selected;
    let first = selected.first()?;
    let is_part = |i: &SelectedItem| {
        matches!(
            i.kind,
            SelectedKind::Symbol | SelectedKind::SymbolRefField | SelectedKind::SymbolValField
        )
    };
    if selected.iter().all(|i| is_part(i) && i.uuid == first.uuid) {
        return Some(SelectedItem::new(first.uuid, SelectedKind::Symbol));
    }
    (selected.len() == 1).then_some(*first)
}

fn text_edit_item(app: &Signex, target: TextEditTarget) -> Option<SelectedItem> {
    let under_cursor = app
        .cursor_world_now()
        .and_then(|(x, y)| app.item_hit_at(x, y));
    under_cursor
        .and_then(|item| item_for(target, item))
        .or_else(|| app.single_selected_item().and_then(|i| item_for(target, i)))
}

fn request_text_edit(app: &mut Signex, target: TextEditTarget) -> Task<Message> {
    if !app.has_active_schematic() {
        crate::diagnostics::log_warning("Edit in place works on a schematic sheet");
        return Task::none();
    }
    if let Some(reason) = refuse_early(app) {
        crate::diagnostics::log_warning(reason);
        return Task::none();
    }
    // Text already typed in an open editor is kept, as a canvas click does.
    if let Some(open) = app.interaction_state.editing_text.take() {
        app.commit_text_edit(open);
    }
    // A rich text note opens its own editor (#1114, mockup row 203).
    if let Some(item) = app.text_edit_item(target)
        && let Some(task) = app.open_rich_note_editor_on(item)
    {
        return task;
    }
    let opened = app
        .text_edit_item(target)
        .is_some_and(|item| app.begin_text_edit(item));
    if !opened {
        crate::diagnostics::log_warning(nothing_to_edit(target));
        return Task::none();
    }
    Signex::focus_text_edit()
}

fn advance_text_edit(app: &mut Signex) -> Task<Message> {
    let next = app
        .interaction_state
        .editing_text
        .as_ref()
        .zip(app.document_state.active_engine())
        .and_then(|(state, engine)| next_part_field(engine.document(), state));
    let Some(next) = next else {
        return Task::none();
    };
    let Some(state) = app.interaction_state.editing_text.take() else {
        return Task::none();
    };
    let item = SelectedItem::new(state.uuid, next);
    let is_stale = app.stale_text_edit(&state).is_some();
    app.commit_text_edit(state);
    let opens = app.ui_state.text_edit_opens;
    if is_stale || !app.begin_text_edit(item) {
        return Task::none();
    }
    app.ui_state.text_edit_opens = opens;
    Signex::focus_text_edit()
}

fn open_text_edit_on_double_click(app: &mut Signex, item: SelectedItem) -> Option<Task<Message>> {
    // A rich text note opens its own editor (#1114, mockup row 203).
    if let Some(task) = app.open_rich_note_editor_on(item) {
        return Some(task);
    }
    let item = if item.kind == SelectedKind::Symbol && app.is_active_power_port(item) {
        SelectedItem::new(item.uuid, SelectedKind::SymbolValField)
    } else {
        item
    };
    let editable = matches!(
        item.kind,
        SelectedKind::Label
            | SelectedKind::TextNote
            | SelectedKind::SymbolRefField
            | SelectedKind::SymbolValField
    );
    (editable && app.begin_text_edit(item)).then(Signex::focus_text_edit)
}

fn is_active_power_port(app: &Signex, item: SelectedItem) -> bool {
    app.document_state.active_engine().is_some_and(|engine| {
        engine
            .document()
            .symbols
            .iter()
            .any(|s| s.uuid == item.uuid && s.is_power)
    })
}

fn commit_text_edit(app: &mut Signex, state: TextEditState) {
    if state.text == state.original_text {
        return;
    }
    if let Some(why) = app.stale_text_edit(&state) {
        crate::diagnostics::log_warning(format!("In-place edit discarded: {why}"));
        return;
    }
    let uuid = state.uuid;
    let text_command = |target| signex_engine::Command::UpdateText {
        target,
        value: state.text.clone(),
    };
    let commands = match state.kind {
        SelectedKind::Label => vec![text_command(signex_engine::TextTarget::Label(uuid))],
        SelectedKind::TextNote => vec![text_command(signex_engine::TextTarget::TextNote(uuid))],
        // A refusal is already in Messages; nothing to apply.
        SelectedKind::SymbolRefField => app
            .designator_edit_commands(uuid, state.text.clone())
            .unwrap_or_default(),
        SelectedKind::SymbolValField => {
            // A power port's value is its rail's name (mockup row 45).
            let sheet = app.sheet_in_view().map(std::path::Path::to_path_buf);
            let rail = sheet.and_then(|path| app.rail_rename_on(&path, uuid, &state.text));
            if let Some(rename) = rail {
                app.rename_rail(rename);
                return;
            }
            vec![text_command(signex_engine::TextTarget::SymbolValue(uuid))]
        }
        SelectedKind::Symbol => vec![signex_engine::Command::UpdateSymbolFootprint {
            symbol_id: uuid,
            footprint: state.text.clone(),
        }],
        _ => return,
    };
    row_batch(app, RunShown::COMMAND, commands);
}

fn stale_text_edit(app: &Signex, state: &TextEditState) -> Option<&'static str> {
    let active = app.sheet_in_view();
    if state.sheet.as_deref() != active {
        return Some("another sheet is in view now");
    }
    if state.kind == SelectedKind::SymbolRefField
        && active.and_then(|p| app.shown_placement(p)) != state.placement
    {
        return Some("the sheet is shown through another placement now");
    }
    let sheet = app.document_state.active_engine()?.document();
    let exists = match state.kind {
        SelectedKind::Label => sheet.labels.iter().any(|l| l.uuid == state.uuid),
        SelectedKind::TextNote => sheet.text_notes.iter().any(|t| t.uuid == state.uuid),
        _ => sheet.symbols.iter().any(|s| s.uuid == state.uuid),
    };
    (!exists).then_some("the object no longer exists")
}

fn close_text_edit(app: &mut Signex, why: &str) {
    if let Some(state) = app.interaction_state.editing_text.take()
        && state.text != state.original_text
    {
        crate::diagnostics::log_warning(format!("In-place edit discarded: {why}"));
    }
}
