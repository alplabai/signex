//! Whether rooms may be made from the sheets that were read (#2457): only
//! when every sheet that can give a room was. One not read takes its rooms
//! with it and shifts the others, which are laid out together. A sheet that
//! gives none is named and refuses nothing. The dialog, a headless run and
//! an agent all ask [`sheets_for_rooms`] before any change. Rules:
//! `docs/PCB_ROOMS.md`, "Create Rooms from Sheets".

use signex_i18n_ids::{MessageId, Translatable, ids};

use crate::app::core::room_sheets::{RoomSheets, UnreadSheet, UnreadWhy};

/// How many sheets a sentence names; the others are counted.
const NAMED_SHEETS: usize = 20;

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
