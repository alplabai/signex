//! A footprint's free text (#4582) given a face field or its own mirror, as
//! a board string takes them (`primitive_edit::TextEdit`, read by
//! `apply_text`): one [`BoardCommand::SetFootprintFreeText`]. Pure: the
//! caller runs the command as one undo step. A locked footprint refuses,
//! and so does one that locks its strings, as for its designator.

use signex_types::pcb::{BoardText, FpGraphic, PcbBoard, Point};
use signex_types::pcb_text_face::FreeTextStyle;
use uuid::Uuid;

use super::command::{Applied, BoardCommand, BoardPatch, BoardPatchKind};
use super::error::BoardCommandError;
use super::footprint_text_edit::{FootprintTextRefusal, text_movable};
use super::items::BoardItemId;
use super::primitive_edit::{PrimitiveEditRefusal, TextEdit, apply_text};

/// Why the free text was left as it is.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum FreeTextRefusal {
    #[error(transparent)]
    Footprint(#[from] FootprintTextRefusal),
    #[error(transparent)]
    Edit(#[from] PrimitiveEditRefusal),
    /// `number` counts the footprint's drawings from 1, as a note names
    /// the text.
    #[error("{designator} has no text {number}")]
    Missing { designator: String, number: usize },
    #[error("a footprint's own text takes its face fields and its mirror here")]
    NotAStyleField,
}

/// The command for `edit` on the free text at `index` of `footprint`'s
/// drawings; `None` when it changes nothing.
pub fn free_text_command(
    board: &PcbBoard,
    footprint: Uuid,
    index: usize,
    edit: &TextEdit,
) -> Result<Option<BoardCommand>, FreeTextRefusal> {
    if !is_style_edit(edit) {
        return Err(FreeTextRefusal::NotAStyleField);
    }
    let fp = text_movable(board, footprint)?;
    let graphic = (fp.graphics.get(index))
        .filter(|graphic| graphic.graphic_type == "text")
        .ok_or_else(|| FreeTextRefusal::Missing {
            designator: fp.reference.clone(),
            number: index + 1,
        })?;
    // The board string's own rules for each field, on a string that holds
    // the text's face and mirror.
    let mut scratch = scratch_string(graphic);
    apply_text(&mut scratch, edit)?;
    let style = FreeTextStyle {
        face: scratch.face,
        mirrored: scratch.mirrored,
        // Kept: the glyph pass redraws glyphs that no longer fit the face.
        drawn_glyphs: graphic.text_style.drawn_glyphs.clone(),
    };
    if style == graphic.text_style {
        return Ok(None);
    }
    Ok(Some(BoardCommand::SetFootprintFreeText {
        footprint,
        index,
        style,
    }))
}

/// Whether `edit` is a face field or the own mirror, the fields a free
/// text takes.
fn is_style_edit(edit: &TextEdit) -> bool {
    matches!(
        edit,
        TextEdit::Font(_)
            | TextEdit::Bold(_)
            | TextEdit::Italic(_)
            | TextEdit::Inverted(_)
            | TextEdit::InvertedMargin(_)
            | TextEdit::Mirrored(_)
    )
}

fn scratch_string(graphic: &FpGraphic) -> BoardText {
    BoardText {
        uuid: Uuid::nil(),
        text: graphic.text.clone(),
        position: Point::new(0.0, 0.0),
        layer: graphic.layer.clone(),
        font_size: graphic.font_size,
        rotation: 0.0,
        locked: false,
        face: graphic.text_style.face.clone(),
        mirrored: graphic.text_style.mirrored,
        drawn_glyphs: None,
    }
}

/// Set the style of the free text at `index`, see
/// [`BoardCommand::SetFootprintFreeText`].
pub(super) fn set(
    board: &mut PcbBoard,
    id: Uuid,
    index: usize,
    style: FreeTextStyle,
) -> Result<Applied, BoardCommandError> {
    let fp = (board.footprints.iter_mut())
        .find(|fp| fp.uuid == id)
        .ok_or(BoardCommandError::FootprintNotFound(id))?;
    let graphic = (fp.graphics.get_mut(index))
        .filter(|graphic| graphic.graphic_type == "text")
        .ok_or(BoardCommandError::FreeTextNotFound {
            footprint: id,
            index,
        })?;
    let previous = std::mem::replace(&mut graphic.text_style, style);
    Ok(Applied {
        inverse: BoardCommand::SetFootprintFreeText {
            footprint: id,
            index,
            style: previous,
        },
        patch: BoardPatch {
            kind: BoardPatchKind::FootprintReplaced,
            items: vec![BoardItemId::Footprint(id)],
        },
    })
}

#[cfg(test)]
#[path = "free_text_edit_tests.rs"]
mod tests;
