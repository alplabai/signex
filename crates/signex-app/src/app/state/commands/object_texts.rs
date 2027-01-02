//! `set_object_text` (#2953): a placed part's designator or value, a label's
//! name, a text note's text, or the font of a sheet symbol's texts
//! (`sheet_text_fonts.rs`), as one engine edit and one undo step. The Object
//! List's inline edit, the Properties Designator row and the in-place editor
//! plan their texts here too. Rules: `docs/CLI.md`, "Editing placed objects".

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::{Command, TextTarget};
use signex_types::schematic::{
    SchematicSheet, SelectedItem, SelectedKind, TextNoteFormat, TextStyle,
};

use super::edit_sheet::plan_on_edit_sheet;
use super::properties::{named_object, unless_locked};
use super::rename_nets::{
    project_regroup_json, project_regroup_refusal, project_rename_regroup, regroup_json,
    regroup_refusal, rename_regroup,
};
use super::sheet_text_fonts::font_edit;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, ReadObject, RunShown, SheetAnswer, SheetPlan,
    text,
};
use crate::app::core::call_context::ShownDesignators;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

/// The `field` operand's words, in the order the docs list them.
const TEXT_FIELDS: [&str; 5] = ["designator", "value", "text", "name", "file_name"];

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

/// What one call sets on a text, and what its answer has besides the
/// object's own fields.
pub(super) struct TextEdit {
    pub(super) commands: Vec<Command>,
    /// Whether the edit names a family, bold or italic: a family, or its
    /// bold, that nothing holds is then said in Messages at once.
    pub(super) names_face: bool,
    pub(super) adds: Box<AddToAnswer>,
}

/// Adds to the object's answer from the sheet as the run left it.
type AddToAnswer = dyn FnOnce(&SchematicSheet, &mut Value);

/// Why a designator is not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DesignatorRefusal {
    /// The sheet is not the one in view, so no placement is shown for it.
    NotInView,
    /// It is not known which placement the sheet in view shows. The shell
    /// says this reason in Messages as well.
    PlacementUnknown(&'static str),
    /// There is nothing to run.
    NoCommand,
}

impl DesignatorRefusal {
    pub(crate) fn reason(self) -> String {
        match self {
            Self::NotInView => {
                "a designator is set on the sheet in view, whose placement it names".to_string()
            }
            Self::PlacementUnknown(why) => {
                format!("the designator cannot be written on this sheet: {why}")
            }
            Self::NoCommand => "the designator cannot be written on this sheet".to_string(),
        }
    }
}

impl DocumentState {
    /// `set_object_text id=.. field=.. [value=..] [bold=..] [italic=..]
    /// [font=..] [font_size=..] [allow_merge=..] [document=..]`. With `bold`
    /// or `italic` and no `value`, only the style is set (#4394); without any
    /// of them `value` is the empty text. A sheet text takes its font alone
    /// (#4400).
    pub(super) fn plan_set_object_text(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let (engine, item) = named_object(self.engines.get(sheet), operands)?;
            let document = engine.document();
            let target = text_target(document, item, text(operands, "field")?)?;
            let style = style_change(operands, document, target)?;
            let edit = if target.is_sheet_text() {
                font_edit(operands, target, style)?
            } else {
                let shown = call.shown_designators.as_ref();
                self.text_edit(sheet, document, operands, target, style, shown)?
            };
            let TextEdit {
                commands,
                names_face,
                adds,
            } = edit;
            for command in &commands {
                unless_locked(engine, command)?;
            }
            Ok(SheetPlan {
                sheet: sheet.to_path_buf(),
                commands,
                answer: SheetAnswer::Object(ReadObject {
                    item,
                    adds: Box::new(move |sheet, _, _, answer| adds(sheet, answer)),
                }),
                shown: if names_face {
                    RunShown::COMMAND_FONTS_CHECKED
                } else {
                    RunShown::COMMAND
                },
                asked: AskedAs::Operands,
                notices: Vec::new(),
            })
        })
    }

    /// The edit of a text that is no sheet symbol's.
    fn text_edit(
        &self,
        sheet: &Path,
        document: &SchematicSheet,
        operands: &OperandValues,
        target: TextTarget,
        style: Option<TextStyle>,
        shown: Option<&ShownDesignators>,
    ) -> Result<TextEdit, PlanRefusal> {
        if operands.contains_key("font") || operands.contains_key("font_size") {
            return Err("`font` and `font_size` are for a sheet symbol's texts"
                .to_string()
                .into());
        }
        if !operands.contains_key("value")
            && let Some(style) = style
        {
            return Ok(style_edit(target, style));
        }
        let value = text(operands, "value").unwrap_or_default();
        // A rename that joins or splits nets, on its sheet or through the
        // project, needs `allow_merge`, as a placement that does (#4068).
        let allow_merge = matches!(operands.get("allow_merge"), Some(OperandValue::Bool(true)));
        let regroup = rename_regroup(document, target, value);
        if let Some(regroup) = &regroup
            && !allow_merge
        {
            return Err(regroup_refusal(target, value, regroup).into());
        }
        let project = if regroup.is_some() {
            None
        } else {
            project_rename_regroup(self, sheet, document, target, value, allow_merge)?
        };
        if let Some(project) = &project
            && !allow_merge
        {
            return Err(project_regroup_refusal(target, value, project).into());
        }
        let mut commands = self
            .text_commands(sheet, target, value, shown)
            .map_err(PlanRefusal::Designator)?;
        commands.extend(style.map(|style| Command::SetTextStyle { target, style }));
        let placement = shown.and_then(|shown| shown.placement.clone());
        let regrouped = (regroup.as_ref().map(regroup_json))
            .or_else(|| project.as_ref().map(project_regroup_json));
        Ok(TextEdit {
            commands,
            names_face: style.is_some(),
            adds: Box::new(move |sheet, answer| {
                let stored = signex_engine::stored_text(sheet, target, placement.as_ref());
                answer["text"] = text_answer(target, stored);
                if style.is_some() {
                    answer["text"]["style"] = stored_style_json(sheet, target);
                    say_style_not_drawn(sheet, target, answer);
                }
                if let Some(regrouped) = regrouped {
                    answer["regrouped"] = regrouped;
                }
            }),
        })
    }

    /// The commands that make the text `target` of `sheet` read `value`. A
    /// designator is set for the placement the sheet in view shows (#1151);
    /// `shown` is `None` for a sheet that is not in view.
    pub(crate) fn text_commands(
        &self,
        sheet: &Path,
        target: TextTarget,
        value: &str,
        shown: Option<&ShownDesignators>,
    ) -> Result<Vec<Command>, DesignatorRefusal> {
        let TextTarget::SymbolReference(symbol) = target else {
            return Ok(vec![Command::UpdateText {
                target,
                value: value.to_string(),
            }]);
        };
        let shown = shown.ok_or(DesignatorRefusal::NotInView)?;
        let commands = self
            .designator_commands(sheet, symbol, value, shown)
            .map_err(DesignatorRefusal::PlacementUnknown)?;
        if commands.is_empty() {
            return Err(DesignatorRefusal::NoCommand);
        }
        Ok(commands)
    }

    /// The commands that set the designator of `symbol` on `sheet` for the
    /// placement `shown` names; why not when it is not known which placement
    /// that is. None when the sheet is not open.
    pub(crate) fn designator_commands(
        &self,
        sheet: &Path,
        symbol: uuid::Uuid,
        value: &str,
        shown: &ShownDesignators,
    ) -> Result<Vec<Command>, &'static str> {
        let Some(engine) = self.engines.get(sheet) else {
            return Ok(Vec::new());
        };
        if let Some(why) = shown.write_refusal {
            return Err(why);
        }
        // A `-` typed as the reference is shown is not stored (#1416).
        let standard = self.designator_standard_for(sheet);
        let value = signex_types::designator::stored_reference(standard, value).to_owned();
        Ok(signex_engine::designator_commands(
            engine.document(),
            symbol,
            shown.placement.as_ref(),
            shown.known_single,
            value,
        ))
    }
}

/// The text `target`, which is `stored` now.
pub(crate) fn text_answer(target: TextTarget, stored: Option<String>) -> Value {
    json!({ "field": field_word(target), "value": stored })
}

/// Only the style of the text `target`.
fn style_edit(target: TextTarget, style: TextStyle) -> TextEdit {
    TextEdit {
        commands: vec![Command::SetTextStyle { target, style }],
        names_face: true,
        adds: Box::new(move |sheet, answer| {
            answer["text"] = json!({
                "field": field_word(target),
                "style": stored_style_json(sheet, target),
            });
            say_style_not_drawn(sheet, target, answer);
        }),
    }
}

/// The style the `bold` / `italic` operands give the text `target` on
/// `sheet`: each named one set, the other kept; `None` when neither is named.
fn style_change(
    operands: &OperandValues,
    sheet: &SchematicSheet,
    target: TextTarget,
) -> Result<Option<TextStyle>, String> {
    let flag = |name: &str| match operands.get(name) {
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

/// `{ "bold": .., "italic": .. }` of the text `target` as stored now.
fn stored_style_json(sheet: &SchematicSheet, target: TextTarget) -> Value {
    match signex_engine::stored_text_style(sheet, target) {
        Some(style) => json!({ "bold": style.bold, "italic": style.italic }),
        None => Value::Null,
    }
}

/// A rich (Typst) note draws its own markup, so a bold or italic stored on
/// it shows only when it is drawn as plain text: the answer says so rather
/// than let a client think the note is drawn bold (#4403 review).
fn say_style_not_drawn(sheet: &SchematicSheet, target: TextTarget, answer: &mut Value) {
    let TextTarget::TextNote(id) = target else {
        return;
    };
    let rich = (sheet.text_notes.iter())
        .any(|note| note.uuid == id && note.format == TextNoteFormat::Typst);
    if rich {
        answer["text"]["style_drawn"] = json!(false);
        answer["text"]["style_why"] = json!(
            "a rich note is drawn from its own markup; its bold and italic show only \
             when it is drawn as plain text"
        );
    }
}
