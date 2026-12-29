//! `set_object_text` (#2953): a placed part's designator or value, a label's
//! name or a text note's text, as one engine edit and one undo step. The
//! Object List's inline edit and an operand run call
//! [`Signex::set_object_text`]; it sends the engine commands the Properties
//! rows send for the same field (`handlers/dock/property_editor.rs`), so the
//! three agree. Rules: `docs/CLI.md`, "Editing placed objects".

use serde_json::json;
use signex_engine::TextTarget;
use signex_types::schematic::{
    SchematicSheet, SelectedItem, SelectedKind, TextNoteFormat, TextStyle,
};

use super::super::placement_operands::{run_edit, text};
use super::super::{CommandArgs, CommandOutcome, OperandValue};
use super::sheet_text::set_sheet_text;
use super::text_nets::{regroup_json, regroup_refusal};
use super::{Placed, PlacedRefusal, Ran, run_placed_edits};
use crate::app::Signex;

/// The `field` operand's words, in the order the docs list them.
pub(crate) const TEXT_FIELDS: [&str; 5] = ["designator", "value", "text", "name", "file_name"];

/// The text `field` of `item` names on `sheet`: `designator` or `value` of a
/// part (a power port's value is its name), `text` of a label, a note or a
/// sheet entry, `name` or `file_name` of a sheet symbol (#4400).
pub(crate) fn text_target(
    sheet: &SchematicSheet,
    item: SelectedItem,
    field: &str,
) -> Result<TextTarget, String> {
    let power = || {
        sheet
            .symbols
            .iter()
            .any(|s| s.uuid == item.uuid && s.is_power)
    };
    match (item.kind, field.trim()) {
        (SelectedKind::Symbol, "designator") if power() => {
            Err("a power port has no designator; its name is its `value`".into())
        }
        (SelectedKind::Symbol, "designator") => Ok(TextTarget::SymbolReference(item.uuid)),
        (SelectedKind::Symbol, "value") => Ok(TextTarget::SymbolValue(item.uuid)),
        (SelectedKind::Label, "text") => Ok(TextTarget::Label(item.uuid)),
        (SelectedKind::TextNote, "text") => Ok(TextTarget::TextNote(item.uuid)),
        (SelectedKind::SheetPin, "text") => Ok(TextTarget::SheetEntry(item.uuid)),
        (SelectedKind::ChildSheet, "name") => Ok(TextTarget::SheetName(item.uuid)),
        (SelectedKind::ChildSheet, "file_name") => Ok(TextTarget::SheetFileName(item.uuid)),
        (_, word) if !TEXT_FIELDS.contains(&word) => Err(format!(
            "`field` is one of {}, got `{word}`",
            TEXT_FIELDS.join(", ")
        )),
        (_, word) => Err(format!("this object has no `{word}` to set")),
    }
}

/// The field word of `target`, as the answer names it.
pub(super) fn field_word(target: TextTarget) -> &'static str {
    match target {
        TextTarget::SymbolReference(_) => "designator",
        TextTarget::SymbolValue(_) => "value",
        TextTarget::Label(_) | TextTarget::TextNote(_) | TextTarget::SheetEntry(_) => "text",
        TextTarget::SheetName(_) => "name",
        TextTarget::SheetFileName(_) => "file_name",
    }
}

/// `set_object_text id=.. field=.. [value=..] [bold=..] [italic=..] [font=..]
/// [font_size=..] [document=..]`. With `bold` or `italic` and no `value`, only
/// the style is set (#4394); without any of them `value` is the empty text,
/// as before. A sheet text takes its font alone (#4400).
pub(in crate::app::command) fn set_object_text(app: &mut Signex, args: &CommandArgs) -> Ran {
    run_edit(app, args, |app| {
        let item = app.placed_item_operand(args)?;
        let field = text(args, "field")?;
        let (target, style) = {
            let engine = app
                .document_state
                .edit_engine()
                .ok_or("no schematic is open")?;
            let target = text_target(engine.document(), item, &field)?;
            (target, style_change(args, engine.document(), target)?)
        };
        if target.is_sheet_text() {
            return set_sheet_text(app, args, item, target, style);
        }
        if args.operand("font").is_some() || args.operand("font_size").is_some() {
            return Err("`font` and `font_size` are for a sheet symbol's texts".into());
        }
        if args.operand("value").is_none()
            && let Some(style) = style
        {
            return set_text_style_only(app, item, target, style);
        }
        let value = text(args, "value").unwrap_or_default();
        // A rename that joins or splits nets needs `allow_merge`, as a
        // placement that does (#4068).
        let regroup = app.rename_regroup(target, &value);
        if let Some(regroup) = &regroup
            && !matches!(args.operand("allow_merge"), Some(OperandValue::Bool(true)))
        {
            return Err(regroup_refusal(target, &value, regroup));
        }
        let mut answer = set_object_text_body(app, item, target, &value, style)
            .map_err(|refusal| refusal.reason)?;
        if let Some(regroup) = &regroup {
            answer["regrouped"] = regroup_json(regroup);
        }
        Ok(CommandOutcome::Answered(answer))
    })
}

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
        set_object_text_body(self, item, target, value, None)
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

fn set_object_text_body(
    app: &mut Signex,
    item: SelectedItem,
    target: TextTarget,
    value: &str,
    style: Option<TextStyle>,
) -> Placed {
    let mut commands = match target {
        TextTarget::SymbolReference(symbol) => {
            let ds = &app.document_state;
            if ds.edit_path() != ds.active_path.as_deref() {
                return Err(PlacedRefusal::new(
                    "a designator is set on the sheet in view, whose placement it names",
                ));
            }
            let commands = app
                .designator_edit_commands(symbol, value.to_string())
                .map_err(|why| PlacedRefusal {
                    reason: format!("the designator cannot be written on this sheet: {why}"),
                    logged: true,
                })?;
            if commands.is_empty() {
                return Err(PlacedRefusal {
                    reason: "the designator cannot be written on this sheet".into(),
                    logged: true,
                });
            }
            commands
        }
        _ => vec![signex_engine::Command::UpdateText {
            target,
            value: value.to_string(),
        }],
    };
    commands.extend(style.map(|style| signex_engine::Command::SetTextStyle { target, style }));
    app.end_parameter_typing_run();
    let applied = app.apply_placed_edits(commands);
    app.end_parameter_typing_run();
    applied?;
    if style.is_some() {
        app.report_missing_fonts_for_active_document();
    }
    let mut answer = app.placed_answer(item)?;
    let stored = app.stored_object_text(target);
    answer["text"] = json!({ "field": field_word(target), "value": stored });
    if style.is_some() {
        answer["text"]["style"] = stored_style_json(app, target);
        say_style_not_drawn(app, target, &mut answer);
    }
    Ok(answer)
}

/// A rich (Typst) note draws its own markup, so a bold or italic stored on
/// it shows only when it is drawn as plain text: the answer says so rather
/// than let a client think the note is drawn bold (#4403 review).
fn say_style_not_drawn(app: &Signex, target: TextTarget, answer: &mut serde_json::Value) {
    let TextTarget::TextNote(id) = target else {
        return;
    };
    let rich = (app.document_state.edit_engine()).is_some_and(|engine| {
        (engine.document().text_notes.iter())
            .any(|note| note.uuid == id && note.format == TextNoteFormat::Typst)
    });
    if rich {
        answer["text"]["style_drawn"] = json!(false);
        answer["text"]["style_why"] = json!(
            "a rich note is drawn from its own markup; its bold and italic show only \
             when it is drawn as plain text"
        );
    }
}

/// The style the `bold` / `italic` operands give the text `target` on
/// `sheet`: each named one set, the other kept; `None` when neither is named.
fn style_change(
    args: &CommandArgs,
    sheet: &SchematicSheet,
    target: TextTarget,
) -> Result<Option<TextStyle>, String> {
    let flag = |name: &str| match args.operand(name) {
        Some(OperandValue::Bool(on)) => Some(*on),
        _ => None,
    };
    let (bold, italic) = (flag("bold"), flag("italic"));
    if bold.is_none() && italic.is_none() {
        return Ok(None);
    }
    let mut style = signex_engine::stored_text_style(sheet, target).ok_or_else(|| {
        format!(
            "this object has no stored `{}` text to set bold or italic",
            field_word(target)
        )
    })?;
    style.bold = bold.unwrap_or(style.bold);
    style.italic = italic.unwrap_or(style.italic);
    Ok(Some(style))
}

/// Set only the style of the text `target`: one engine edit, one undo step,
/// refused for a text that is not stored (#4394). The `bold` / `italic`
/// operands and the Properties Style row both set it here.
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

/// Only the style of the text `target`, answered.
fn set_text_style_only(
    app: &mut Signex,
    item: SelectedItem,
    target: TextTarget,
    style: TextStyle,
) -> Result<CommandOutcome, String> {
    set_text_style(app, target, style).map_err(|refusal| refusal.reason)?;
    let mut answer = app.placed_answer(item).map_err(|refusal| refusal.reason)?;
    answer["text"] = json!({
        "field": field_word(target),
        "style": stored_style_json(app, target),
    });
    say_style_not_drawn(app, target, &mut answer);
    Ok(CommandOutcome::Answered(answer))
}

/// `{ "bold": .., "italic": .. }` of the text `target` as stored now.
fn stored_style_json(app: &Signex, target: TextTarget) -> serde_json::Value {
    let style = (app.document_state.edit_engine())
        .and_then(|engine| signex_engine::stored_text_style(engine.document(), target));
    match style {
        Some(style) => json!({ "bold": style.bold, "italic": style.italic }),
        None => serde_json::Value::Null,
    }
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
