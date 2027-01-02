//! The Object List's inline edit of a placed object's text (#2953) and the
//! Properties Style row (#4394), each one engine edit and one undo step. The
//! texts are planned by the functions `set_object_text` runs by
//! (`state/commands/object_texts.rs`), so the surfaces agree. Rules:
//! `docs/CLI.md`, "Editing placed objects".

use signex_engine::TextTarget;
use signex_types::schematic::{SelectedItem, TextStyle};

use super::{Placed, PlacedRefusal, run_placed_edits};
use crate::app::Signex;
use crate::app::runtime::designators::log_designator_refusal;
use crate::app::state::commands::object_texts::{DesignatorRefusal, text_answer};
use crate::app::state::commands::rename_nets;

impl Signex {
    /// Set the text `target` of `item` on the sheet an edit acts on to
    /// `value`: one engine edit, one undo step that no typing run of the
    /// same field joins. A designator is written as the Designator row
    /// writes it, for the placement the sheet in view shows (#1151), so it
    /// is set on the sheet in view only.
    pub(crate) fn set_object_text(
        &mut self,
        item: SelectedItem,
        target: TextTarget,
        value: &str,
    ) -> Placed {
        set_object_text(self, item, target, value)
    }

    /// The text `target` holds on the sheet an edit acts on, a designator
    /// as the sheet in view shows it (its placement, #1151).
    pub(crate) fn stored_object_text(&self, target: TextTarget) -> Option<String> {
        stored_object_text(self, target)
    }

    /// [`Signex::apply_placed_edit`] for edits that go together: refused,
    /// with nothing sent, when a lock holds what any of them touches.
    fn apply_placed_edits(
        &mut self,
        commands: Vec<signex_engine::Command>,
    ) -> Result<(), PlacedRefusal> {
        apply_placed_edits(self, commands)
    }
}

/// The Messages warning a person's rename (the Object List) gets when it
/// joins or splits nets, worked out before the edit; `None` when it
/// regroups nothing.
pub(crate) fn rename_regroup_warning(
    app: &Signex,
    target: TextTarget,
    value: &str,
) -> Option<String> {
    let sheet = app.document_state.edit_engine()?.document();
    rename_nets::object_list_warning(sheet, target, value)
}

fn set_object_text(
    app: &mut Signex,
    item: SelectedItem,
    target: TextTarget,
    value: &str,
) -> Placed {
    let commands = text_commands(app, target, value).map_err(|refusal| {
        if let DesignatorRefusal::PlacementUnknown(why) = refusal {
            log_designator_refusal(why);
        }
        PlacedRefusal {
            reason: refusal.reason(),
            logged: refusal != DesignatorRefusal::NotInView,
        }
    })?;
    app.end_parameter_typing_run();
    let applied = app.apply_placed_edits(commands);
    app.end_parameter_typing_run();
    applied?;
    let mut answer = app.placed_answer(item)?;
    let stored = app.stored_object_text(target);
    answer["text"] = text_answer(target, stored);
    Ok(answer)
}

/// The commands that set `target` on the sheet an edit acts on.
fn text_commands(
    app: &Signex,
    target: TextTarget,
    value: &str,
) -> Result<Vec<signex_engine::Command>, DesignatorRefusal> {
    let ds = &app.document_state;
    // No sheet, nothing to run.
    let Some(sheet) = ds.edit_path() else {
        return Ok(Vec::new());
    };
    let shown = (matches!(target, TextTarget::SymbolReference(_))
        && ds.active_path.as_deref() == Some(sheet))
    .then(|| app.shown_designators(sheet));
    ds.text_commands(sheet, target, value, shown.as_ref())
}

/// Set only the style of the text `target`: one engine edit, one undo step,
/// refused for a text that is not stored (#4394). The Properties Style row
/// sets it here.
pub(crate) fn set_text_style(
    app: &mut Signex,
    target: TextTarget,
    style: TextStyle,
) -> Result<(), PlacedRefusal> {
    app.end_parameter_typing_run();
    let applied =
        app.apply_placed_edits(vec![signex_engine::Command::SetTextStyle { target, style }]);
    app.end_parameter_typing_run();
    applied?;
    // A bold the family has no face for is said now, as a family pick is.
    app.report_missing_fonts_for_active_document();
    Ok(())
}

fn stored_object_text(app: &Signex, target: TextTarget) -> Option<String> {
    let ds = &app.document_state;
    let path = ds.edit_path()?;
    let placement = (ds.active_path.as_deref() == Some(path))
        .then(|| app.shown_placement(path))
        .flatten();
    let engine = ds.edit_engine()?;
    signex_engine::stored_text(engine.document(), target, placement.as_ref())
}

pub(super) fn apply_placed_edits(
    app: &mut Signex,
    commands: Vec<signex_engine::Command>,
) -> Result<(), PlacedRefusal> {
    let engine = app
        .document_state
        .edit_engine()
        .ok_or_else(|| PlacedRefusal::new("no schematic is open"))?;
    if let Some(reason) = commands.iter().find_map(|c| engine.lock_refusal(c)) {
        return Err(PlacedRefusal::new(reason));
    }
    run_placed_edits(app, commands)
}

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;
