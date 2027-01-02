//! `set_image id=.. field=.. value=.. [document=..]` (#1116, mockup row 204):
//! one field of a placed image. The Properties ▸ Image rows and the resize
//! handles plan the same edit (`images/edit.rs`). The rules are
//! `SchImage::with_edit`'s; see docs/CLI.md, "Images".

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::Command;
use signex_types::schematic::{
    DrawingPlacement, ImageEdit, Point, SchDrawing, SchImage, SchematicSheet,
};
use uuid::Uuid;

use super::edit_sheet::plan_on_edit_sheet;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan, text,
};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

/// A field `set_image` sets.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ImageFieldEdit {
    Image(ImageEdit),
    Placement(DrawingPlacement),
}

/// The fields of `set_image`, in the order its refusal lists them.
const IMAGE_FIELDS: &[&str] = &[
    "width",
    "height",
    "scale",
    "keep_aspect",
    "opacity",
    "border",
    "border_width",
    "border_color",
    "placement",
    "bounds",
];

impl DocumentState {
    pub(super) fn plan_set_image(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let id = image_id(operands)?;
            let field = text(operands, "field")?;
            let value = text(operands, "value")?;
            let edit = parse_image_field(field.trim(), value)?;
            Ok(self.plan_image_edit(sheet, id, &edit)?)
        })
    }

    /// The command that makes `edit` to the image `id` on the sheet at
    /// `sheet`, none when it changes nothing. The answer is the image as it
    /// is after.
    pub(crate) fn plan_image_edit(
        &self,
        sheet: &Path,
        id: Uuid,
        edit: &ImageFieldEdit,
    ) -> Result<SheetPlan, String> {
        let engine = self.engines.get(sheet).ok_or("no schematic is open")?;
        let document = engine.document();
        let image = image_in(document, id).ok_or_else(|| format!("no image {id} on this sheet"))?;
        let placed = document.drawing_placement(id);
        let (command, answer) = match edit {
            ImageFieldEdit::Image(edit) => {
                let next = (image.with_edit(edit)).map_err(|refusal| refusal.to_string())?;
                let answer = image_json(next.as_ref().unwrap_or(image), placed);
                let command = next.map(|next| Command::UpdateSchDrawing {
                    drawing: SchDrawing::Image(next),
                });
                (command, answer)
            }
            ImageFieldEdit::Placement(placement) => {
                let command = (placed != *placement).then(|| Command::SetDrawingPlacement {
                    ids: vec![id],
                    placement: *placement,
                });
                (command, image_json(image, *placement))
            }
        };
        if let Some(reason) = (command.as_ref()).and_then(|command| engine.lock_refusal(command)) {
            return Err(reason);
        }
        Ok(SheetPlan {
            sheet: sheet.to_path_buf(),
            commands: command.into_iter().collect(),
            answer: SheetAnswer::Planned(answer),
            shown: RunShown::COMMAND,
            asked: AskedAs::Operands,
            notices: Vec::new(),
        })
    }
}

/// The `id` operand as an image id.
pub(super) fn image_id(operands: &OperandValues) -> Result<Uuid, String> {
    let id = text(operands, "id")?;
    Uuid::parse_str(id.trim()).map_err(|_| format!("`id` must be an image id (a uuid), got `{id}`"))
}

/// The image `id` on `sheet`.
pub(crate) fn image_in(sheet: &SchematicSheet, id: Uuid) -> Option<&SchImage> {
    sheet.drawings.iter().find_map(|d| match d {
        SchDrawing::Image(image) if image.uuid == id => Some(image),
        _ => None,
    })
}

/// An image as an answer names it.
fn image_json(image: &SchImage, placement: DrawingPlacement) -> Value {
    json!({
        "id": image.uuid.to_string(),
        "file": image.file,
        "hash": image.hash,
        "position": [image.position.x, image.position.y],
        "size": [image.width, image.height],
        "scale": image.scale_percent(),
        "source_px": image.source_px,
        "keep_aspect": image.keep_aspect,
        "opacity": image.opacity,
        "border": image.border,
        "border_width_mm": image.border_width_mm,
        "border_color": image.border_color.map(|c| c.to_hex()),
        "placement": match placement {
            DrawingPlacement::Behind => "behind",
            DrawingPlacement::Above => "above",
        },
        "locked": image.locked,
    })
}

fn number(field: &str, value: &str) -> Result<f64, String> {
    let trimmed = value.trim().trim_end_matches(['%']).trim_end_matches("mm");
    signex_types::numeric::parse_finite_f64(trimmed.trim())
        .map_err(|_| format!("`{field}` takes a number, got `{value}`"))
}

fn flag(field: &str, value: &str) -> Result<bool, String> {
    match value.trim() {
        "true" | "on" | "yes" => Ok(true),
        "false" | "off" | "no" => Ok(false),
        _ => Err(format!("`{field}` takes true or false, got `{value}`")),
    }
}

/// The edit `field=value` names, as `set_image` reads it. `scale=file`
/// resets the image to the file's own size, as Reset to file size does.
pub(crate) fn parse_image_field(field: &str, value: &str) -> Result<ImageFieldEdit, String> {
    let edit = match field {
        "width" => ImageEdit::Width(number(field, value)?),
        "height" => ImageEdit::Height(number(field, value)?),
        "scale" if value.trim() == "file" => ImageEdit::Scale(100.0),
        "scale" => ImageEdit::Scale(number(field, value)?),
        "keep_aspect" => ImageEdit::KeepAspect(flag(field, value)?),
        "opacity" => {
            let percent = number(field, value)?;
            if !(0.0..=100.0).contains(&percent) {
                return Err(format!("`opacity` is 0 to 100, got `{value}`"));
            }
            ImageEdit::Opacity(percent.round() as u8)
        }
        "border" => ImageEdit::Border(flag(field, value)?),
        // #4423: `default` (or nothing) sends the border back to the
        // sheet's line width and the theme's colour.
        "border_width" => ImageEdit::BorderWidth(match value.trim() {
            "" | "default" => None,
            _ => Some(number(field, value)?),
        }),
        "border_color" => ImageEdit::BorderColor(match value.trim() {
            "" | "default" => None,
            hex => Some(signex_types::theme::Color::parse_hex(hex).ok_or_else(|| {
                format!("`border_color` is #rrggbb, #rrggbbaa or default, got `{value}`")
            })?),
        }),
        "placement" => {
            return match value.trim() {
                "behind" => Ok(ImageFieldEdit::Placement(DrawingPlacement::Behind)),
                "above" => Ok(ImageFieldEdit::Placement(DrawingPlacement::Above)),
                _ => Err(format!("`placement` is behind or above, got `{value}`")),
            };
        }
        "bounds" => {
            let parts: Vec<&str> = value.split(',').collect();
            let [x, y, w, h] = parts.as_slice() else {
                return Err(format!("`bounds` is x,y,width,height in mm, got `{value}`"));
            };
            ImageEdit::Bounds {
                position: Point::new(number(field, x)?, number(field, y)?),
                size: (number(field, w)?, number(field, h)?),
            }
        }
        _ => {
            return Err(format!(
                "`field` is one of {}, got `{field}`",
                IMAGE_FIELDS.join(", ")
            ));
        }
    };
    Ok(ImageFieldEdit::Image(edit))
}
