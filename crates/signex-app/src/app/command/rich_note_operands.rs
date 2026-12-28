//! A rich text note's Frame and Size sections as Properties sets them, and
//! `apply_rich_note_edit` from operands (#1114, mockup row 203). The core
//! plans a typed length as it plans `set_text_note_frame` and
//! `set_text_note_size` (`state/commands/text_notes.rs`), so each is one
//! engine command and one undo step. Rules: `docs/CLI.md`, "Rich text notes".

use iced::Task;
use serde_json::{Value, json};
use signex_types::schematic::{RichNoteLayout, SelectedItem, TextNoteFormat};

use super::placed_operands::PlacedRefusal;
use super::placement_operands::run_edit;
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::handlers::dock::row_edit::row_edit_reporting;

use super::Ran;

/// `apply_rich_note_edit id=.. source=.. [document=..]`: the note's text
/// becomes `source`, one undo step. A call without `source` is refused and
/// reads nothing from the editor: only the editor's own Apply (its button
/// and key) applies the person's typing (Caner, 2026-11-27).
pub(super) fn apply_rich_note_edit(app: &mut Signex, args: &CommandArgs) -> Ran {
    let Some(OperandValue::Text(source)) = args.operand("source") else {
        let reason =
            signex_i18n::Translatable::new(signex_i18n::ids::OVERLAY_RICH_NOTE_NEEDS_SOURCE);
        return (CommandOutcome::Disabled { reason }, Task::none());
    };
    let source = source.clone();
    run_edit(app, args, |app| {
        let item = app.placed_item_operand(args)?;
        answered(app.set_rich_note_source(item, &source))
    })
}

fn answered(placed: Result<Value, PlacedRefusal>) -> Result<CommandOutcome, String> {
    placed
        .map(CommandOutcome::Answered)
        .map_err(|refusal| refusal.reason)
}

impl Signex {
    /// The Frame and Size sections of the rich note `item` on the sheet an
    /// edit acts on.
    pub(crate) fn text_note_layout(&self, item: SelectedItem) -> Result<RichNoteLayout, String> {
        text_note_layout(self, item)
    }

    /// Set the Frame and Size sections of the text note `item`: one undo
    /// step. The answer adds the sections as written.
    pub(crate) fn set_text_note_layout(
        &mut self,
        item: SelectedItem,
        layout: RichNoteLayout,
    ) -> Result<Value, PlacedRefusal> {
        set_text_note_layout(self, item, layout)
    }

    /// The rich note `item`'s text becomes `source`: one undo step. An editor
    /// open on the note closes, since its text is no longer the note's.
    pub(crate) fn set_rich_note_source(
        &mut self,
        item: SelectedItem,
        source: &str,
    ) -> Result<Value, PlacedRefusal> {
        set_rich_note_source(self, item, source)
    }
}

fn text_note_layout(app: &Signex, item: SelectedItem) -> Result<RichNoteLayout, String> {
    let state = &app.document_state;
    let sheet = state.edit_path().ok_or("no schematic is open")?;
    state.text_note_layout(sheet, item.uuid)
}

fn set_text_note_layout(
    app: &mut Signex,
    item: SelectedItem,
    layout: RichNoteLayout,
) -> Result<Value, PlacedRefusal> {
    let state = &app.document_state;
    let plan = (state.edit_path())
        .ok_or_else(|| "no schematic is open".to_string())
        .and_then(|sheet| state.plan_text_note_layout(sheet, item.uuid, layout))
        .map_err(PlacedRefusal::new)?;
    match row_edit_reporting(app, plan.shown, plan.commands) {
        Ok(_) => Ok(plan.answer),
        // The run said it in Messages.
        Err(reason) => Err(PlacedRefusal {
            reason,
            logged: true,
        }),
    }
}

fn set_rich_note_source(
    app: &mut Signex,
    item: SelectedItem,
    source: &str,
) -> Result<Value, PlacedRefusal> {
    let rich = (app.document_state.edit_engine())
        .and_then(|engine| {
            engine
                .document()
                .text_notes
                .iter()
                .find(|note| note.uuid == item.uuid)
        })
        .is_some_and(|note| note.format == TextNoteFormat::Typst);
    if !rich {
        return Err(PlacedRefusal::new(
            "only a rich text note has a Typst source; set its format to `typst` first",
        ));
    }
    app.apply_placed_edit(signex_engine::Command::UpdateText {
        target: signex_engine::TextTarget::TextNote(item.uuid),
        value: source.to_string(),
    })?;
    let rich_notes = &mut app.ui_state.rich_notes;
    if rich_notes
        .editor
        .as_ref()
        .is_some_and(|e| e.note == item.uuid)
    {
        rich_notes.editor = None;
    }
    let mut answer = app.placed_answer(item)?;
    answer["text"] = json!(source);
    answer["applied"] = json!(true);
    Ok(answer)
}
