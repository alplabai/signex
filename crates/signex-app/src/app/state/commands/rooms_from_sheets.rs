//! Whether rooms may be made from the sheets that were read (#2457): only
//! when every sheet that can give a room was. One not read takes its rooms
//! with it and shifts the others, which are laid out together. A sheet that
//! gives none is named and refuses nothing. The dialog, a headless run and
//! an agent all ask [`sheets_for_rooms`] before any change. Rules:
//! `docs/PCB_ROOMS.md`, "Create Rooms from Sheets".

use signex_engine::pcb::rooms::SheetMembers;
use signex_i18n_ids::{MessageId, Translatable, ids};

use crate::app::unread_sheets::UnreadReason;

/// How many sheets a sentence names; the others are counted.
const NAMED_SHEETS: usize = 20;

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

/// The sheets to make rooms for, with the unread ones no room needs; or why
/// no room may be made: the read failed, a sheet the rooms need could not be
/// read (named, with its reason), or no sheet gets a room.
pub(crate) fn sheets_for_rooms(
    read: Result<RoomSheets, String>,
) -> Result<RoomSheets, Translatable> {
    let RoomSheets { placed, mut unread } =
        read.map_err(|why| Translatable::new(ids::ROOMS_READ_FAILED).arg("why", why))?;
    unread.sort_by(|a, b| a.sheet.cmp(&b.sheet));
    unread.dedup();
    let (needed, unread): (Vec<_>, Vec<_>) = unread.into_iter().partition(|sheet| sheet.needed);
    if let Some(reason) = naming(ids::ROOMS_SHEETS_UNREAD, &needed) {
        return Err(reason);
    }
    if placed.is_empty() {
        return Err(Translatable::new(ids::ROOMS_NO_SHEETS));
    }
    Ok(RoomSheets { placed, unread })
}

/// What a person is told of the unread sheets no room needs, if any.
pub(crate) fn not_needed(unread: &[UnreadSheet]) -> Option<Translatable> {
    naming(ids::ROOMS_SHEETS_NOT_NEEDED, unread)
}

/// `message` with the number of `sheets` and the first [`NAMED_SHEETS`] of
/// them, each with its reason; `None` for no sheet. The cap also bounds how
/// deep the list nests.
fn naming(message: MessageId, sheets: &[UnreadSheet]) -> Option<Translatable> {
    let named = sheets.iter().take(NAMED_SHEETS).map(said);
    let mut list = named.reduce(listed)?;
    let more = sheets.len().saturating_sub(NAMED_SHEETS);
    if more > 0 {
        list = Translatable::new(ids::ROOMS_SHEETS_MORE)
            .arg("sheets", list)
            .arg("more", more);
    }
    Some(
        Translatable::new(message)
            .arg("count", sheets.len())
            .arg("sheets", list),
    )
}

/// One unread sheet and why.
fn said(unread: &UnreadSheet) -> Translatable {
    let sheet = unread.sheet.clone();
    match &unread.why {
        UnreadWhy::Missing => Translatable::new(ids::ROOMS_SHEET_MISSING).arg("sheet", sheet),
        UnreadWhy::Unreadable {
            detail: Some(detail),
            ..
        } => Translatable::new(ids::ROOMS_SHEET_UNREADABLE)
            .arg("sheet", sheet)
            .arg("why", detail.clone()),
        UnreadWhy::Unreadable {
            cause,
            detail: None,
        } => Translatable::new(ids::ROOMS_SHEET_UNREAD_CAUSE)
            .arg("sheet", sheet)
            .arg("cause", cause.in_words()),
        UnreadWhy::OutsideFolder { parent } => Translatable::new(ids::ROOMS_SHEET_OUTSIDE)
            .arg("sheet", sheet)
            .arg("parent", parent.clone()),
    }
}

/// `sheets`, then `next`.
fn listed(sheets: Translatable, next: Translatable) -> Translatable {
    Translatable::new(ids::ROOMS_SHEETS_LISTED)
        .arg("sheets", sheets)
        .arg("next", next)
}
