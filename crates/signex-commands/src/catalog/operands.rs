//! A command's operands besides its id (#1934), for a CLI or an agent, in one
//! naming convention (`OPERAND_CONVENTION`); the notebook's are in `notebook`,
//! a rich text note's in `rich_note`, the queries on one document in
//! `document_queries`.
mod document_queries;
pub use document_queries::*;
mod notebook;
pub use notebook::*;
mod rich_note;
pub use rich_note::*;
mod timing_place;
pub use timing_place::*;

/// The shape of one operand's value, as written in text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperandKind {
    /// `x,y` in mm.
    Point,
    /// A multiple of 90 degrees within ±360, stored as 0, 90, 180 or 270:
    /// the pre-placement form's choices.
    Angle,
    /// Any angle within ±360 degrees, clockwise positive: a turn of the
    /// view, not the pre-placement form's right angles (#2316).
    Turn,
    /// Free text (a label text, a net name, a library id).
    Text,
    /// An absolute path on the host running the command (a GUI file dialog's
    /// answer).
    Path,
    /// `true` or `false`.
    Bool,
    /// An opaque colour, `#rrggbb` (the leading `#` is optional).
    Color,
    /// A document: its id (a hyphenated uuid) or an absolute path (#2172).
    Document,
    /// A length in mm, above zero: a grid step (#2408).
    Length,
    /// The items a command acts on, by uuid, comma separated (#2326): at
    /// least one and at most [`MAX_TARGETS`]; a repeated uuid counts once.
    Targets,
}

/// The most uuids one [`OperandKind::Targets`] operand names. A handler finds
/// each by a scan of the document's items, so this bounds one call's work
/// (and its text, about 370 kB); a person's selection is far smaller.
pub const MAX_TARGETS: usize = 10_000;

impl OperandKind {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Point => "point",
            Self::Angle => "angle",
            Self::Turn => "turn",
            Self::Text => "text",
            Self::Path => "path",
            Self::Bool => "bool",
            Self::Color => "color",
            Self::Document => "document",
            Self::Length => "length",
            Self::Targets => "targets",
        }
    }

    /// The unit the value is written in; `None` for a kind without one.
    pub const fn unit(self) -> Option<&'static str> {
        match self {
            Self::Point | Self::Length => Some("mm"),
            Self::Angle | Self::Turn => Some("deg"),
            Self::Text | Self::Path | Self::Bool | Self::Color | Self::Document | Self::Targets => {
                None
            }
        }
    }
}

/// One named operand of a command. A command's operands are the inputs it
/// needs; everything else (line width, fill, wire mode, label shape, font and
/// justification) comes from the pre-placement form and the project defaults,
/// as for a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operand {
    /// snake_case, one of the convention's names.
    pub name: &'static str,
    pub kind: OperandKind,
    pub required: bool,
}

pub(super) const fn required(name: &'static str, kind: OperandKind) -> Operand {
    Operand {
        name,
        kind,
        required: true,
    }
}

pub(super) const fn optional(name: &'static str, kind: OperandKind) -> Operand {
    Operand {
        name,
        kind,
        required: false,
    }
}

// The operand tables by domain: schematic sheets, documents, the board view,
// reports, checks and rules, board edits, and the project.
mod board_edits;
mod checks;
mod documents;
mod reports;
mod schematic;
mod view;
pub use board_edits::*;
pub use checks::*;
pub use documents::*;
pub use reports::*;
pub use schematic::*;
pub use view::*;

// #1178: the Project tab's Fonts commands.
mod fonts;
pub use fonts::{PROJECT_ADD_FONT, PROJECT_FONT, PROJECT_FONT_LICENSE};

mod block_diagram;
mod board;
mod pad_shapes;
pub mod part_text;
mod pcb_sync;
mod project;
mod rooms;
pub use block_diagram::{GENERATE_BLOCK_DIAGRAM, REGENERATE_BLOCK_DIAGRAM};
pub use board::*;
pub use pad_shapes::{REMOVE_PAD_SHAPES, RESTORE_PAD_SHAPES};
pub use pcb_sync::*;
pub use project::*;
pub use rooms::{ARRANGE_ROOM, AUTO_PLACE, CREATE_ROOMS, PLACE_ROOM, SET_BOARD_ROOM};
