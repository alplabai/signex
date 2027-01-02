//! Text typed in the in-place editor and not entered yet (#4571). It goes to
//! the sheet it was typed on before another document comes into view, and
//! before a close or a quit asks what is unsaved, as one undo step like
//! Enter. Text its sheet refuses stays in the editor, and Messages says so.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::{Command, TextTarget};
use signex_i18n::{RenderTranslatable, Translatable, ids};
use signex_types::schematic::SelectedKind;

use super::field_edit::drop_text_edit;
use crate::app::command::RunShown;
use crate::app::core::origin::Origin;
use crate::app::handlers::dock::row_edit::row_batch_reporting;
use crate::app::rail_rename::RailRename;
use crate::app::runtime::designators::log_designator_refusal;
use crate::app::state::ErrorNotice;
use crate::app::{Message, Signex, TextEditState, WindowKind};

impl Signex {
    /// The sheet with text typed in place and not entered yet.
    pub(crate) fn sheet_of_typed_text(&self) -> Option<PathBuf> {
        sheet_of_typed_text(self)
    }

    /// Whether that sheet is not the one in view: behind another tab, or in
    /// another window.
    pub(crate) fn has_text_typed_elsewhere(&self) -> bool {
        has_text_typed_elsewhere(self)
    }

    /// Whether the in-place editor is open on `shown`, the sheet a caller
    /// draws or hits. Text that waits behind another tab is not (#4571).
    pub(crate) fn is_text_edited_on(&self, shown: Option<&Path>) -> bool {
        is_text_edited_on(self, shown)
    }

    /// Every sheet a close or a quit holds for: the one with typed text, and
    /// those a power rail was renamed on in place and is still to be renamed.
    pub(crate) fn sheets_awaiting_typed_text(&self) -> Vec<PathBuf> {
        sheets_awaiting_typed_text(self)
    }

    /// Esc in `window` (`None`: the main one) ends its tool through `reset`:
    /// the editor that window shows goes with it, and text typed on a sheet
    /// it does not show stays.
    pub(crate) fn reset_tool_of_window(
        &mut self,
        window: Option<iced::window::Id>,
        reset: impl FnOnce(&mut Self) -> Task<Message>,
    ) -> Task<Message> {
        reset_tool_of_window(self, window, reset)
    }

    /// Another document is about to come into view: the text typed on the
    /// sheet still in view is applied to it. An editor in an undocked window
    /// stays open.
    pub(crate) fn leave_text_edit(&mut self) {
        leave_text_edit(self)
    }

    /// Another tab is active: close an editor nothing was typed into. Typed
    /// text that is still held waits for its sheet.
    pub(crate) fn end_untyped_text_edit(&mut self) {
        end_untyped_text_edit(self)
    }

    /// Apply the text typed in place, on whichever sheet it is, and close its
    /// editor, as a click outside it does.
    pub(crate) fn apply_text_edit(&mut self) {
        apply_text_edit(self)
    }

    /// [`Self::apply_text_edit`] on `sheet`, before a close or a quit reads
    /// what is unsaved. `false`: the text is not on the sheet, the notice
    /// says why and the caller holds.
    pub(crate) fn settle_text_edit_on(&mut self, sheet: &Path) -> bool {
        settle_text_edit_on(self, sheet)
    }

    /// Why [`Self::settle_text_edit_on`] held at `sheet`, in en-US: a
    /// caller's refusal.
    pub(crate) fn typed_text_held_reason(&self, sheet: &Path) -> String {
        typed_text_held_reason(self, sheet)
    }

    /// Drop the editor of a sheet that is no longer held, saying so.
    pub(crate) fn drop_text_edit_of_closed_sheet(&mut self) {
        drop_text_edit_of_closed_sheet(self)
    }
}

/// What handing typed text to its sheet did.
pub(super) enum TextLanding {
    Landed,
    /// A power rail's new name: the project is read before its sheets change.
    Waits,
    /// Its object or its sheet is gone.
    Gone(&'static str),
    Refused,
}

/// Why typed text is not on its sheet yet.
enum TextHeld {
    Refused,
    Waits,
}

impl TextHeld {
    fn detail(&self, sheet: &Path) -> Translatable {
        let id = match self {
            Self::Refused => ids::NOTICE_TYPED_TEXT_REFUSED,
            Self::Waits => ids::NOTICE_TYPED_TEXT_WAITS,
        };
        Translatable::new(id).arg("sheet", sheet.display().to_string())
    }
}

fn sheet_of_typed_text(app: &Signex) -> Option<PathBuf> {
    (app.interaction_state.editing_text.as_ref())
        .filter(|state| is_typed(state))
        .and_then(|state| state.sheet.clone())
}

fn has_text_typed_elsewhere(app: &Signex) -> bool {
    sheet_of_typed_text(app).is_some_and(|sheet| app.sheet_in_view() != Some(sheet.as_path()))
}

fn is_typed(state: &TextEditState) -> bool {
    state.text != state.original_text
}

fn is_text_edited_on(app: &Signex, shown: Option<&Path>) -> bool {
    (app.interaction_state.editing_text.as_ref())
        .is_some_and(|state| state.sheet.is_none() || state.sheet.as_deref() == shown)
}

fn sheets_awaiting_typed_text(app: &Signex) -> Vec<PathBuf> {
    let rails = app.document_state.rail_rename.sheets_typed_in_place();
    let mut sheets: Vec<PathBuf> = (app.sheet_of_typed_text().into_iter())
        .chain(rails.map(Path::to_path_buf))
        .collect();
    sheets.sort();
    sheets.dedup();
    sheets
}

fn reset_tool_of_window(
    app: &mut Signex,
    window: Option<iced::window::Id>,
    reset: impl FnOnce(&mut Signex) -> Task<Message>,
) -> Task<Message> {
    let shown = match window.and_then(|id| app.ui_state.windows.get(&id)) {
        Some(WindowKind::UndockedTab { path, .. }) => Some(path.clone()),
        _ => app.sheet_in_view().map(Path::to_path_buf),
    };
    // Out of the reset's reach: the tool is one for every window, and its
    // reset ends the editor of the main window's sheet.
    let stays = (app.interaction_state.editing_text.take())
        .filter(|state| is_typed(state) && state.sheet.is_some() && state.sheet != shown);
    let task = reset(app);
    if stays.is_some() {
        app.interaction_state.editing_text = stays;
    }
    task
}

fn leave_text_edit(app: &mut Signex) {
    let edited =
        (app.interaction_state.editing_text.as_ref()).and_then(|state| state.sheet.as_deref());
    if edited.is_some() && edited == app.sheet_in_view() {
        app.apply_text_edit();
    }
}

fn end_untyped_text_edit(app: &mut Signex) {
    let Some(state) = app.interaction_state.editing_text.as_ref() else {
        return;
    };
    let stays = state.sheet.as_deref().is_some_and(|sheet| {
        is_typed(state) || app.undocked_window_of_other_sheet(sheet).is_some()
    });
    if !stays {
        app.close_text_edit("another document is in view now");
    }
}

fn apply_text_edit(app: &mut Signex) {
    if let Some((sheet, held @ TextHeld::Refused)) = end_text_edit(app) {
        crate::diagnostics::log_warning(held.detail(&sheet).render_en_us());
    }
}

fn settle_text_edit_on(app: &mut Signex, sheet: &Path) -> bool {
    let held = if app.sheet_of_typed_text().as_deref() == Some(sheet) {
        end_text_edit(app).map(|(_, held)| held)
    } else {
        None
    };
    // A rail's name that an earlier close or quit, or Enter, handed over.
    let is_waiting = || {
        let mut rails = app.document_state.rail_rename.sheets_typed_in_place();
        rails.any(|typed_on| typed_on == sheet)
    };
    let Some(held) = held.or_else(|| is_waiting().then_some(TextHeld::Waits)) else {
        return true;
    };
    let detail = held.detail(sheet);
    crate::diagnostics::log_warning(detail.render_en_us());
    app.document_view.error_notice =
        Some(ErrorNotice::new(ids::NOTICE_TYPED_TEXT_HELD_TITLE, detail));
    false
}

fn typed_text_held_reason(app: &Signex, sheet: &Path) -> String {
    // Refused text is back in its editor; a rail's name is not.
    let held = if app.sheet_of_typed_text().as_deref() == Some(sheet) {
        TextHeld::Refused
    } else {
        TextHeld::Waits
    };
    held.detail(sheet).render_en_us()
}

fn drop_text_edit_of_closed_sheet(app: &mut Signex) {
    let is_closed = (app.interaction_state.editing_text.as_ref())
        .and_then(|state| state.sheet.as_deref())
        .is_some_and(|sheet| !app.document_state.takes_typed_values(sheet));
    if is_closed {
        drop_text_edit(app, "its sheet is closed");
    }
}

/// Close the editor and hand its text to its own sheet. Text the sheet
/// refuses goes back into the editor.
fn end_text_edit(app: &mut Signex) -> Option<(PathBuf, TextHeld)> {
    let state = app.interaction_state.editing_text.take()?;
    if !is_typed(&state) {
        return None;
    }
    let landing = match &state.sheet {
        // The person's own edit, also when a command client's request ends it.
        Some(sheet) => app.as_asked(Origin::Person, false, |app| {
            land_on_its_sheet(app, &state, sheet)
        }),
        None => TextLanding::Gone("its sheet is not known"),
    };
    match (landing, state.sheet.clone()) {
        (TextLanding::Waits, Some(sheet)) => Some((sheet, TextHeld::Waits)),
        (TextLanding::Refused, Some(sheet)) => {
            app.interaction_state.editing_text = Some(state);
            Some((sheet, TextHeld::Refused))
        }
        (TextLanding::Gone(why), _) => {
            crate::diagnostics::log_warning(format!("In-place edit discarded: {why}"));
            None
        }
        _ => None,
    }
}

/// [`land_typed_text`] with `sheet` as the edit target: the sheet in view, one
/// in its own window, or one behind another tab.
fn land_on_its_sheet(app: &mut Signex, state: &TextEditState, sheet: &Path) -> TextLanding {
    if app.document_state.edit_path() == Some(sheet) {
        return land_typed_text(app, state, sheet);
    }
    let Some(window) = app.undocked_window_of_other_sheet(sheet) else {
        return app.on_edit_target(sheet, |app| land_typed_text(app, state, sheet));
    };
    // A window that is just closing runs nothing: the text stays.
    let mut landing = TextLanding::Refused;
    let _nothing = app.run_in_window_document(window, |app| {
        landing = land_typed_text(app, state, sheet);
        Task::none()
    });
    landing
}

/// Write `state`'s text to its object on `sheet`, the edit target, through
/// the engine edit Properties uses; one undo step. The reason of a refusal is
/// in Messages when this returns.
pub(super) fn land_typed_text(
    app: &mut Signex,
    state: &TextEditState,
    sheet: &Path,
) -> TextLanding {
    if let Some(why) = gone_from(app, state, sheet) {
        return TextLanding::Gone(why);
    }
    // The designator typed is the other placement's.
    if is_through_another_placement(app, state, sheet) {
        return TextLanding::Refused;
    }
    let uuid = state.uuid;
    let text_command = |target| Command::UpdateText {
        target,
        value: state.text.clone(),
    };
    let commands = match state.kind {
        SelectedKind::Label => vec![text_command(TextTarget::Label(uuid))],
        SelectedKind::TextNote => vec![text_command(TextTarget::TextNote(uuid))],
        SelectedKind::SymbolRefField => {
            let shown = app.shown_designators(sheet);
            let docs = &app.document_state;
            match docs.designator_commands(sheet, uuid, &state.text, &shown) {
                Ok(commands) => commands,
                Err(why) => {
                    log_designator_refusal(why);
                    return TextLanding::Refused;
                }
            }
        }
        SelectedKind::SymbolValField => {
            // A power port's value is its rail's name (mockup row 45).
            if let Some(rename) = app.rail_rename_on(sheet, uuid, &state.text) {
                return land_rail_name(app, rename);
            }
            vec![text_command(TextTarget::SymbolValue(uuid))]
        }
        SelectedKind::Symbol => vec![Command::UpdateSymbolFootprint {
            symbol_id: uuid,
            footprint: state.text.clone(),
        }],
        _ => return TextLanding::Gone("the object has no text to edit"),
    };
    let is_locked = (app.document_state.engines.get(sheet)).is_some_and(|engine| {
        (commands.iter()).any(|command| engine.lock_refusal(command).is_some())
    });
    match row_batch_reporting(app, RunShown::COMMAND, commands) {
        Err(_) => TextLanding::Refused,
        // A batch skips a locked object and names it.
        Ok(false) if is_locked => TextLanding::Refused,
        Ok(_) => TextLanding::Landed,
    }
}

fn land_rail_name(app: &mut Signex, rename: RailRename) -> TextLanding {
    let rename = RailRename {
        is_typed_in_place: true,
        ..rename
    };
    let (sheet, port, old) = (rename.sheet.clone(), rename.port, rename.old.clone());
    let is_same = rename.new == rename.old;
    let waiting = app.document_state.rail_rename.queue.len();
    app.rename_rail(rename);
    if app.document_state.rail_rename.queue.len() > waiting {
        return TextLanding::Waits;
    }
    let keeps_old = (app.document_state.engines.get(&sheet)).is_some_and(|engine| {
        let mut symbols = engine.document().symbols.iter();
        symbols.any(|symbol| symbol.uuid == port && symbol.value == old)
    });
    if keeps_old && !is_same {
        TextLanding::Refused
    } else {
        TextLanding::Landed
    }
}

/// Why `state` has nothing left to go to on `sheet`, if so.
pub(super) fn gone_from(app: &Signex, state: &TextEditState, sheet: &Path) -> Option<&'static str> {
    let Some(engine) = app.document_state.engines.get(sheet) else {
        return Some("its sheet is no longer open");
    };
    let sheet = engine.document();
    let exists = match state.kind {
        SelectedKind::Label => sheet.labels.iter().any(|l| l.uuid == state.uuid),
        SelectedKind::TextNote => sheet.text_notes.iter().any(|t| t.uuid == state.uuid),
        _ => sheet.symbols.iter().any(|s| s.uuid == state.uuid),
    };
    (!exists).then_some("the object no longer exists")
}

/// Whether `state` is a designator typed while `sheet` was shown through
/// another placement than now.
pub(super) fn is_through_another_placement(
    app: &Signex,
    state: &TextEditState,
    sheet: &Path,
) -> bool {
    state.kind == SelectedKind::SymbolRefField && app.shown_placement(sheet) != state.placement
}

#[cfg(test)]
#[path = "typed_text_tests.rs"]
mod tests;
