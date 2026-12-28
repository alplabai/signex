//! `set_part_text` (#4070): a placed part's designator, value or parameter
//! text on the sheet, for command clients. One call shows or hides it, shows
//! a parameter's name in front, and sets its position, rotation, font size, font
//! and justification, as one engine edit and one undo step. A parameter text
//! is `Command::SetSymbolFieldText` (a first one placed under the part's
//! lowest text, as the Properties eye places it), the designator and value
//! `Command::SetSymbolTextProp`. Rules: `docs/CLI.md`, "Part texts".

use serde_json::{Value, json};
use signex_engine::{Command, SymbolTextField};
use signex_types::schematic::{
    HAlign, Point, SCHEMATIC_TEXT_MM, SchematicSheet, SelectedItem, SelectedKind, Symbol, TextProp,
    VAlign,
};
use uuid::Uuid;

use super::super::{CommandCall, CommandPlan, PlanRefusal, text};
use super::{ObjectEdit, coordinate, object_after};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::engine_ids::next_app_id;
use crate::app::state::DocumentState;

/// Which text of a part the `text` operand names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PartText {
    Designator,
    Value,
    /// A parameter by its name, as the part's fields name it.
    Parameter(String),
}

impl PartText {
    /// `designator`, `value`, or else a parameter's name.
    pub(crate) fn from_word(word: &str) -> Self {
        match word.trim() {
            "designator" => Self::Designator,
            "value" => Self::Value,
            name => Self::Parameter(name.to_string()),
        }
    }
}

/// What one call changes: each `Some` is set, the rest kept as stored.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PartTextChange {
    pub shown: Option<bool>,
    pub show_name: Option<bool>,
    pub at: Option<Point>,
    pub rotation: Option<f64>,
    pub font_size: Option<f64>,
    /// `Some(None)` clears the font, so the text takes the sheet's.
    pub font: Option<Option<String>>,
    pub justify_h: Option<HAlign>,
    pub justify_v: Option<VAlign>,
}

impl PartTextChange {
    /// `prop` with this change made.
    fn apply_to(&self, prop: &mut TextProp) {
        if let Some(shown) = self.shown {
            prop.hidden = !shown;
        }
        if let Some(at) = self.at {
            prop.position = at;
        }
        if let Some(rotation) = self.rotation {
            prop.rotation = rotation;
        }
        if let Some(font_size) = self.font_size {
            prop.font_size = font_size;
        }
        if let Some(font) = &self.font {
            prop.font_family.clone_from(font);
        }
        if let Some(h) = self.justify_h {
            prop.justify_h = h;
        }
        if let Some(v) = self.justify_v {
            prop.justify_v = v;
        }
    }
}

/// Whether `symbol` has the parameter `name` of its own: a field or a custom
/// property, by its exact name, never the designator, value or footprint.
fn has_parameter(symbol: &Symbol, name: &str) -> bool {
    !signex_engine::is_reserved_symbol_key(name)
        && (symbol.fields.contains_key(name)
            || symbol.custom_properties.iter().any(|p| p.key == name))
}

/// The designator or value text a part with none starts from: at the part,
/// in the sheet's text size.
fn unplaced_text(symbol: &Symbol) -> TextProp {
    TextProp {
        position: symbol.position,
        rotation: 0.0,
        font_size: SCHEMATIC_TEXT_MM,
        font_family: None,
        justify_h: HAlign::Left,
        justify_v: VAlign::Center,
        hidden: false,
    }
}

/// The engine command that makes `change` to the text `which` of `symbol`;
/// a parameter's first text takes the id `id`. Refused with the reason for
/// a power port (its text stays fixed to the port), a parameter the part
/// does not have, `show_name` on the designator or value, and no change.
pub(crate) fn part_text_command(
    symbol: &Symbol,
    which: &PartText,
    change: &PartTextChange,
    id: Uuid,
) -> Result<Command, String> {
    if *change == PartTextChange::default() {
        return Err(
            "name what to set: shown, show_name, at, rotation, font_size, font, \
             justify_h or justify_v"
                .into(),
        );
    }
    if symbol.is_power {
        return Err("a power port's text stays fixed to the port".into());
    }
    let (field, stored) = match which {
        PartText::Parameter(name) => return parameter_command(symbol, name, change, id),
        PartText::Designator => (SymbolTextField::Reference, &symbol.ref_text),
        PartText::Value => (SymbolTextField::Value, &symbol.val_text),
    };
    if change.show_name.is_some() {
        return Err("`show_name` is for a parameter's text".into());
    }
    let mut text = stored.clone().unwrap_or_else(|| unplaced_text(symbol));
    change.apply_to(&mut text);
    Ok(Command::SetSymbolTextProp {
        symbol_id: symbol.uuid,
        field,
        text,
    })
}

fn parameter_command(
    symbol: &Symbol,
    name: &str,
    change: &PartTextChange,
    id: Uuid,
) -> Result<Command, String> {
    if !has_parameter(symbol, name) {
        return Err(format!(
            "the part has no parameter `{name}`; `text` is `designator`, `value` \
             or one of its parameters"
        ));
    }
    let mut text = symbol
        .field_text(name)
        .cloned()
        .unwrap_or_else(|| symbol.new_field_text(name, id));
    if let Some(show_name) = change.show_name {
        text.show_name = show_name;
    }
    change.apply_to(&mut text.text);
    Ok(Command::SetSymbolFieldText {
        symbol_id: symbol.uuid,
        name: name.to_string(),
        text: Some(text),
    })
}

impl DocumentState {
    /// `set_part_text id=.. text=designator|value|<parameter> [shown=..]
    /// [show_name=..] [at=x,y] [rotation=..] [font_size=..] [font=..]
    /// [justify_h=..] [justify_v=..] [document=..]`.
    pub(in crate::app::state::commands) fn plan_set_part_text(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        self.plan_object_edit(call, operands, |sheet, item| {
            let which = PartText::from_word(text(operands, "text")?);
            let change = change_of(operands)?;
            part_text_edit(sheet, item, &which, &change)
        })
    }
}

/// The change the operands name.
fn change_of(operands: &OperandValues) -> Result<PartTextChange, String> {
    let flag = |name: &str| match operands.get(name) {
        Some(OperandValue::Bool(on)) => Some(*on),
        _ => None,
    };
    let at = match operands.get("at") {
        Some(_) => Some(coordinate(operands, "at")?),
        None => None,
    };
    let font = match operands.get("font") {
        Some(_) => {
            let family = text(operands, "font")?.trim().to_string();
            Some((!family.is_empty()).then_some(family))
        }
        None => None,
    };
    Ok(PartTextChange {
        shown: flag("shown"),
        show_name: flag("show_name"),
        at,
        rotation: match operands.get("rotation") {
            Some(OperandValue::Angle(degrees)) => Some(*degrees),
            _ => None,
        },
        font_size: match operands.get("font_size") {
            Some(OperandValue::Length(mm)) => Some(*mm),
            _ => None,
        },
        font,
        justify_h: word(operands, "justify_h", h_align)?,
        justify_v: word(operands, "justify_v", v_align)?,
    })
}

/// The word operand `name` read by `parse`; `None` when left out.
fn word<T>(
    operands: &OperandValues,
    name: &str,
    parse: fn(&str) -> Result<T, String>,
) -> Result<Option<T>, String> {
    match operands.get(name) {
        Some(_) => parse(text(operands, name)?.trim()).map(Some),
        None => Ok(None),
    }
}

fn h_align(word: &str) -> Result<HAlign, String> {
    match word {
        "left" => Ok(HAlign::Left),
        "center" => Ok(HAlign::Center),
        "right" => Ok(HAlign::Right),
        _ => Err(format!(
            "`justify_h` is `left`, `center` or `right`, got `{word}`"
        )),
    }
}

fn v_align(word: &str) -> Result<VAlign, String> {
    match word {
        "top" => Ok(VAlign::Top),
        "center" => Ok(VAlign::Center),
        "bottom" => Ok(VAlign::Bottom),
        _ => Err(format!(
            "`justify_v` is `top`, `center` or `bottom`, got `{word}`"
        )),
    }
}

fn part_text_edit(
    sheet: &SchematicSheet,
    item: SelectedItem,
    which: &PartText,
    change: &PartTextChange,
) -> Result<ObjectEdit, String> {
    if item.kind != SelectedKind::Symbol {
        return Err("only a placed part has these texts".to_string());
    }
    let symbol = (sheet.symbols.iter())
        .find(|s| s.uuid == item.uuid)
        .ok_or("the part is no longer on this sheet")?;
    let command = part_text_command(symbol, which, change, next_app_id())?;
    let stored = stored_part_text(&object_after(sheet, item, &command), item, which);
    Ok(ObjectEdit {
        command,
        adds: vec![("part_text", stored)],
    })
}

/// The text `which` of the part `item` on `sheet`, for the answer; `null`
/// when the part has none.
fn stored_part_text(sheet: &SchematicSheet, item: SelectedItem, which: &PartText) -> Value {
    let Some(symbol) = sheet.symbols.iter().find(|s| s.uuid == item.uuid) else {
        return Value::Null;
    };
    let (word, prop, show_name) = match which {
        PartText::Designator => ("designator", symbol.ref_text.as_ref(), None),
        PartText::Value => ("value", symbol.val_text.as_ref(), None),
        PartText::Parameter(name) => {
            let text = symbol.field_text(name);
            (
                name.as_str(),
                text.map(|t| &t.text),
                text.map(|t| t.show_name),
            )
        }
    };
    let Some(prop) = prop else {
        return Value::Null;
    };
    json!({
        "text": word,
        "shown": !prop.hidden,
        "show_name": show_name,
        "at": [prop.position.x, prop.position.y],
        "rotation": prop.rotation,
        "font_size": prop.font_size,
        "font": prop.font_family,
        "justify_h": h_word(prop.justify_h),
        "justify_v": v_word(prop.justify_v),
    })
}

fn h_word(align: HAlign) -> &'static str {
    match align {
        HAlign::Left => "left",
        HAlign::Center => "center",
        HAlign::Right => "right",
    }
}

fn v_word(align: VAlign) -> &'static str {
    match align {
        VAlign::Top => "top",
        VAlign::Center => "center",
        VAlign::Bottom => "bottom",
    }
}
