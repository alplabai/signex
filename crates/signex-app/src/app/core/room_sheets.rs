//! What the read of a project's sheets found for Create Rooms from Sheets
//! (#2457). Whether rooms may be made from it is said by
//! `state/commands/rooms_from_sheets.rs`.

use signex_engine::pcb::rooms::SheetMembers;

use crate::app::core::unread_reason::UnreadReason;

/// What the read of a project's sheets found.
#[derive(Debug, Clone, PartialEq)]
pub struct RoomSheets {
    /// The sheets that get a room, each with its placements.
    pub(crate) placed: Vec<SheetMembers>,
    /// The sheets, at any level, that could not be read.
    pub(crate) unread: Vec<UnreadSheet>,
}

/// A sheet of the project that could not be read, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadSheet {
    /// Its path, or the reference as written when that is not followed.
    pub(crate) sheet: String,
    pub(crate) why: UnreadWhy,
    /// Whether it can change which rooms are made or how they are laid out.
    pub(crate) needed: bool,
}

/// Why a sheet was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UnreadWhy {
    /// The project or a parent sheet names it and nothing is there.
    Missing,
    /// It is there. `detail` is why in full, e.g. "could not be parsed (..)",
    /// for a person; a headless run and an agent get `cause` only.
    Unreadable {
        cause: UnreadReason,
        detail: Option<String>,
    },
    /// `parent` places it from outside its folder, so it is not followed.
    OutsideFolder { parent: String },
}
