//! The font of a sheet symbol's name or file name, or of a sheet entry
//! (#4400): the `set_object_text` run for those texts and the Properties
//! Size row. Their words belong to the sheet symbol and are not set here.

use serde_json::{Value, json};
use signex_engine::{Command, TextTarget};
use signex_types::schematic::{SelectedItem, TextStyle};

use super::super::placement_operands::text;
use super::super::{CommandArgs, CommandOutcome, OperandValue};
use super::text::{apply_placed_edits, field_word};
use super::{PlacedRefusal, end_parameter_typing_run};
use crate::app::Signex;

/// What one run sets: each `Some` is set, the rest kept.
struct Change {
    /// `Some(None)` clears the family, so the text takes the default.
    family: Option<Option<String>>,
    size: Option<f64>,
    style: Option<TextStyle>,
}

fn change_of(args: &CommandArgs, style: Option<TextStyle>) -> Result<Change, String> {
    if args.operand("value").is_some() {
        return Err(
            "a sheet symbol's texts are written in Properties; set only their font here".into(),
        );
    }
    let family = match args.operand("font") {
        Some(_) => {
            let family = text(args, "font")?.trim().to_string();
            Some((!family.is_empty()).then_some(family))
        }
        None => None,
    };
    let size = match args.operand("font_size") {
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

/// `set_object_text` on a sheet text: one undo step, answered with the font
/// as stored.
pub(super) fn set_sheet_text(
    app: &mut Signex,
    args: &CommandArgs,
    item: SelectedItem,
    target: TextTarget,
    style: Option<TextStyle>,
) -> Result<CommandOutcome, String> {
    let Change {
        family,
        size,
        style,
    } = change_of(args, style)?;
    let face_changed = family.is_some() || style.is_some();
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
    apply(app, commands).map_err(|refusal| refusal.reason)?;
    if face_changed {
        // A missing family or a bold it has no face for is said now.
        app.report_missing_fonts_for_active_document();
    }
    let mut answer = app.placed_answer(item).map_err(|refusal| refusal.reason)?;
    answer["text"] = stored_font_json(app, target);
    say_font_not_drawn(app, target, &mut answer);
    Ok(CommandOutcome::Answered(answer))
}

/// The canvas draws no sheet symbol file name, so its font shows only in
/// SVG and PDF export; a harness-typed sheet entry draws its type, not its
/// name, on the canvas and in export, so its font is drawn nowhere. The
/// answer says which (#4436).
fn say_font_not_drawn(app: &Signex, target: TextTarget, answer: &mut Value) {
    let why = match target {
        TextTarget::SheetFileName(_) => Some(EXPORT_ONLY_WHY),
        TextTarget::SheetEntry(pin) => (app.document_state.edit_engine())
            .is_some_and(|engine| engine.document().harness.entry_type(pin).is_some())
            .then_some(HARNESS_ENTRY_WHY),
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

/// Set the size of the sheet text `target`, `None` back to the default: one
/// undo step. The Properties Size row sets it here.
pub(crate) fn set_sheet_text_size(
    app: &mut Signex,
    target: TextTarget,
    size: Option<f64>,
) -> Result<(), PlacedRefusal> {
    apply(app, vec![Command::SetSheetTextSize { target, size }])
}

fn apply(app: &mut Signex, commands: Vec<Command>) -> Result<(), PlacedRefusal> {
    end_parameter_typing_run(app);
    let applied = apply_placed_edits(app, commands);
    end_parameter_typing_run(app);
    applied
}

/// `{ "field", "font", "font_size", "bold", "italic" }` as stored now.
fn stored_font_json(app: &Signex, target: TextTarget) -> Value {
    let font = (app.document_state.edit_engine())
        .and_then(|engine| signex_engine::stored_sheet_font(engine.document(), target));
    match font {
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
