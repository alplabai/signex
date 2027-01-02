//! The font of a sheet symbol's name or file name, or of a sheet entry
//! (#4400), as `set_object_text` sets it. Their words belong to the sheet
//! symbol and are not set here.

use serde_json::{Value, json};
use signex_engine::{Command, TextTarget};
use signex_types::schematic::{SchematicSheet, TextStyle};

use super::object_texts::{TextEdit, field_word};
use super::text;
use crate::app::core::operand_value::{OperandValue, OperandValues};

/// What one run sets: each `Some` is set, the rest kept.
struct Change {
    /// `Some(None)` clears the family, so the text takes the default.
    family: Option<Option<String>>,
    size: Option<f64>,
    style: Option<TextStyle>,
}

fn change_of(operands: &OperandValues, style: Option<TextStyle>) -> Result<Change, String> {
    if operands.contains_key("value") {
        return Err(
            "a sheet symbol's texts are written in Properties; set only their font here".into(),
        );
    }
    let family = match operands.get("font") {
        Some(_) => {
            let family = text(operands, "font")?.trim().to_string();
            Some((!family.is_empty()).then_some(family))
        }
        None => None,
    };
    let size = match operands.get("font_size") {
        Some(OperandValue::Length(mm)) => Some(*mm),
        _ => None,
    };
    if family.is_none() && size.is_none() && style.is_none() {
        return Err("name what to set: font, font_size, bold or italic".into());
    }
    Ok(Change {
        family,
        size,
        style,
    })
}

/// The font the operands give the sheet text `target`, answered as stored.
pub(super) fn font_edit(
    operands: &OperandValues,
    target: TextTarget,
    style: Option<TextStyle>,
) -> Result<TextEdit, String> {
    let Change {
        family,
        size,
        style,
    } = change_of(operands, style)?;
    let names_face = family.is_some() || style.is_some();
    let mut commands = Vec::new();
    commands.extend(family.map(|font_family| Command::SetTextFontFamily {
        target,
        font_family,
    }));
    commands.extend(style.map(|style| Command::SetTextStyle { target, style }));
    commands.extend(size.map(|size| Command::SetSheetTextSize {
        target,
        size: Some(size),
    }));
    Ok(TextEdit {
        commands,
        names_face,
        adds: Box::new(move |sheet, answer| {
            answer["text"] = stored_font_json(sheet, target);
            say_font_not_drawn(sheet, target, answer);
        }),
    })
}

/// The canvas draws no sheet symbol file name, so its font shows only in
/// SVG and PDF export; a harness-typed sheet entry draws its type, not its
/// name, on the canvas and in export, so its font is drawn nowhere. The
/// answer says which (#4436).
fn say_font_not_drawn(sheet: &SchematicSheet, target: TextTarget, answer: &mut Value) {
    let why = match target {
        TextTarget::SheetFileName(_) => Some(EXPORT_ONLY_WHY),
        TextTarget::SheetEntry(pin) => {
            (sheet.harness.entry_type(pin).is_some()).then_some(HARNESS_ENTRY_WHY)
        }
        _ => None,
    };
    if let Some(why) = why.filter(|_| answer["text"].is_object()) {
        answer["text"]["font_drawn"] = json!(false);
        answer["text"]["font_why"] = json!(why);
    }
}

const EXPORT_ONLY_WHY: &str =
    "the canvas does not draw this text; its font shows in SVG and PDF export only";
const HARNESS_ENTRY_WHY: &str = "the font is stored but not drawn, on the canvas or in export, \
                                 while the entry has a harness type";

/// `{ "field", "font", "font_size", "bold", "italic" }` as stored now.
fn stored_font_json(sheet: &SchematicSheet, target: TextTarget) -> Value {
    match signex_engine::stored_sheet_font(sheet, target) {
        Some(font) => json!({
            "field": field_word(target),
            "font": font.family,
            "font_size": font.size,
            "bold": font.style.bold,
            "italic": font.style.italic,
        }),
        None => Value::Null,
    }
}
