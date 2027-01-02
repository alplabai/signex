//! The Repeat rows of a sheet symbol: the switch, Channel name and From /
//! To. Each writes the symbol's designator (`Repeat(CH, 1, 4)`) through the
//! child-sheet Name edit, one undo step per write, so typing the designator
//! and using the rows give one result.

use std::path::Path;

use signex_types::schematic::{ChannelRepeat, ChildSheet};
use uuid::Uuid;

use super::state::RepeatDraft;
use crate::app::Signex;
use crate::panels::compiled_design::RepeatField;

/// The repeat the switch writes when a plain sheet symbol is first repeated.
pub(super) fn default_repeat() -> ChannelRepeat {
    ChannelRepeat {
        channel: "CH".to_string(),
        from: 1,
        to: 4,
    }
}

impl Signex {
    /// The sheet symbol `id` on the sheet in view, which the Repeat rows
    /// show and edit.
    pub(super) fn edited_sheet_symbol(&self, id: Uuid) -> Option<&ChildSheet> {
        edited_sheet_symbol(self, id)
    }

    /// Write `designator` to sheet symbol `id` of `sheet`, the one being
    /// edited, through the Name edit. `true` when the symbol holds it
    /// afterwards, `false` when the edit was refused.
    fn write_designator(&mut self, sheet: &Path, id: Uuid, designator: String) -> bool {
        write_designator(self, sheet, id, designator)
    }

    /// The Repeat switch: on writes `Repeat(CH, 1, 4)`, off restores the
    /// plain designator the symbol last had.
    pub(super) fn toggle_repeat(&mut self, id: Uuid, on: bool) {
        toggle_repeat(self, id, on)
    }

    /// The plain designator in the sheet's undo history, so typing a repeat
    /// and undoing an off both keep it. With none there (the file already
    /// held the repeat), the file's stem, numbered (`stem_2`, ...) when
    /// another sheet symbol holds it, in any case, on this sheet or another
    /// open one of the project (#2790, #2963), as a symbol made from a sheet
    /// is named; a file with no stem takes the channel name.
    fn plain_designator_for(&self, sheet: &Path, id: Uuid) -> String {
        plain_designator_for(self, sheet, id)
    }

    pub(super) fn type_repeat_field(&mut self, id: Uuid, field: RepeatField, text: String) {
        type_repeat_field(self, id, field, text)
    }

    /// Enter in a Repeat field: the typed fields over the current repeat
    /// make the new designator. A result that is not a valid repeat (an
    /// empty name, From after To, more than 64 channels) or that another
    /// sheet symbol holds is not written; the typed text stays, marked, so
    /// it can be fixed.
    pub(super) fn submit_repeat_fields(&mut self, id: Uuid) {
        submit_repeat_fields(self, id)
    }
}

fn edited_sheet_symbol(app: &Signex, id: Uuid) -> Option<&ChildSheet> {
    sheet_symbol_on(app, app.sheet_in_view()?, id)
}

/// The sheet symbol `id` on the open sheet at `sheet`.
pub(super) fn sheet_symbol_on<'a>(
    app: &'a Signex,
    sheet: &Path,
    id: Uuid,
) -> Option<&'a ChildSheet> {
    let document = app.document_state.engines.get(sheet)?.document();
    document.child_sheets.iter().find(|cs| cs.uuid == id)
}

fn write_designator(app: &mut Signex, sheet: &Path, id: Uuid, designator: String) -> bool {
    let holds_it =
        |app: &Signex| sheet_symbol_on(app, sheet, id).is_some_and(|cs| cs.name == designator);
    if holds_it(&*app) {
        return true;
    }
    app.document_view.panel_ctx.child_sheet_name_buf = Some((id, designator.clone()));
    app.commit_child_sheet_name(id);
    holds_it(&*app)
}

fn toggle_repeat(app: &mut Signex, id: Uuid, on: bool) {
    let Some(sheet) = app.sheet_in_view().map(Path::to_path_buf) else {
        return;
    };
    let Some(is_repeated) = app
        .edited_sheet_symbol(id)
        .map(|cs| ChannelRepeat::parse(&cs.name).is_some())
    else {
        return;
    };
    app.ui_state.compiled_design.repeat_draft = None;
    if on && !is_repeated {
        app.write_designator(&sheet, id, default_repeat().to_designator());
    } else if !on && is_repeated {
        let plain = app.plain_designator_for(&sheet, id);
        app.write_designator(&sheet, id, plain);
    }
}

fn plain_designator_for(app: &Signex, sheet: &Path, id: Uuid) -> String {
    let Some(engine) = app.document_state.engines.get(sheet) else {
        return String::new();
    };
    if let Some(name) = engine.earlier_plain_sheet_name(id) {
        return name.to_string();
    }
    let Some(cs) = sheet_symbol_on(app, sheet, id) else {
        return String::new();
    };
    let stem = std::path::Path::new(&cs.filename)
        .file_stem()
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|stem| !stem.is_empty())
        .or_else(|| ChannelRepeat::parse(&cs.name).map(|repeat| repeat.channel))
        .unwrap_or_default();
    // Free by the Name edit's own rule (any case, every open sheet of
    // the project), or the edit would refuse it.
    signex_engine::free_sheet_symbol_name(&stem, |name| {
        app.name_used_by_another_open_sheet(sheet, id, name)
            .is_some()
    })
}

fn type_repeat_field(app: &mut Signex, id: Uuid, field: RepeatField, text: String) {
    let store = &mut app.ui_state.compiled_design;
    let draft = store.repeat_draft.get_or_insert_with(|| RepeatDraft {
        sheet_symbol: id,
        ..RepeatDraft::default()
    });
    if draft.sheet_symbol != id {
        *draft = RepeatDraft {
            sheet_symbol: id,
            ..RepeatDraft::default()
        };
    }
    draft.fields.insert(field, text);
    draft.refused = false;
}

fn submit_repeat_fields(app: &mut Signex, id: Uuid) {
    let Some(sheet) = app.sheet_in_view().map(Path::to_path_buf) else {
        return;
    };
    let Some(current) =
        sheet_symbol_on(app, &sheet, id).and_then(|cs| ChannelRepeat::parse(&cs.name))
    else {
        return;
    };
    let Some(draft) = app
        .ui_state
        .compiled_design
        .repeat_draft
        .clone()
        .filter(|d| d.sheet_symbol == id)
    else {
        return;
    };
    let field = |f: RepeatField, now: String| draft.fields.get(&f).cloned().unwrap_or(now);
    let text = format!(
        "Repeat({}, {}, {})",
        field(RepeatField::Channel, current.channel.clone()),
        field(RepeatField::From, current.from.to_string()),
        field(RepeatField::To, current.to.to_string()),
    );
    let is_written = ChannelRepeat::parse(&text)
        .is_some_and(|repeat| app.write_designator(&sheet, id, repeat.to_designator()));
    let store = &mut app.ui_state.compiled_design;
    if is_written {
        store.repeat_draft = None;
    } else if let Some(draft) = store.repeat_draft.as_mut() {
        draft.refused = true;
    }
}
