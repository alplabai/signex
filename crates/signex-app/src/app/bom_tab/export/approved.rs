//! The approved MPNs of each line, for the export: the line's preferred MPN,
//! then the alternates the project lists for it. The project stores an
//! alternate as a library row key (`<library id>/<row id>`); here each is
//! looked up in the open libraries and replaced by its MPN and manufacturer.
//! A key whose row is not found stays in the MPN's place, and is counted so
//! Messages can say so.

use std::collections::HashMap;

use signex_output::bom::studio::StudioLine;
use signex_types::project::BomLineAlternates;
use uuid::Uuid;

use super::rows::{Approved, approved_of};
use crate::app::Signex;
use crate::app::bom_tab::state::BomStudioTab;
use crate::app::state::ProjectId;

/// The approved MPNs by [`StudioLine::id`], preferred first.
pub type ApprovedBook = HashMap<String, Vec<Approved>>;

/// The book and how many alternates could not be named.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolved {
    pub book: ApprovedBook,
    pub unresolved: usize,
}

/// The approved list of every line of `lines`. `row` names a library row by
/// its key, or `None` when it cannot.
pub(super) fn resolve(
    lines: &[StudioLine],
    alternates: &[BomLineAlternates],
    row: &dyn Fn(&str) -> Option<Approved>,
) -> Resolved {
    let mut resolved = Resolved::default();
    for line in lines {
        let mut approved = approved_of(line);
        let listed = alternates
            .iter()
            .find(|entry| entry.line == line.id)
            .map_or(&[][..], |entry| entry.rows.as_slice());
        for key in listed {
            match row(key) {
                Some(part) => approved.push(part),
                None => {
                    resolved.unresolved += 1;
                    approved.push(Approved {
                        mpn: key.clone(),
                        manufacturer: None,
                    });
                }
            }
        }
        resolved.book.insert(line.id.clone(), approved);
    }
    resolved
}

/// `line`'s approved MPNs: the book's, else its preferred one.
pub(super) fn approved_in(book: &ApprovedBook, line: &StudioLine) -> Vec<Approved> {
    book.get(&line.id)
        .cloned()
        .unwrap_or_else(|| approved_of(line))
}

impl Signex {
    /// The approved MPNs of `tab`'s lines: from the file for a snapshot tab,
    /// else the project's alternates looked up in the open libraries.
    pub(super) fn approved_book(&self, id: ProjectId, tab: &BomStudioTab) -> Resolved {
        approved_book(self, id, tab)
    }

    /// The MPN and manufacturer of the library row at `key`, when its library
    /// is open and the row has an MPN.
    pub(super) fn library_row_part(&self, key: &str) -> Option<Approved> {
        library_row_part(self, key)
    }
}

fn approved_book(app: &Signex, id: ProjectId, tab: &BomStudioTab) -> Resolved {
    if let Some(meta) = &tab.snapshot {
        return Resolved {
            book: meta.approved.clone(),
            unresolved: 0,
        };
    }
    let (Some(model), Some(project)) = (tab.model(), app.document_state.project_by_id(id)) else {
        return Resolved::default();
    };
    resolve(&model.lines, &project.data.bom_alternates, &|key: &str| {
        app.library_row_part(key)
    })
}

fn library_row_part(app: &Signex, key: &str) -> Option<Approved> {
    let (library, row) = key.split_once('/')?;
    let (library, row) = (
        Uuid::parse_str(library.trim()).ok()?,
        Uuid::parse_str(row.trim()).ok()?,
    );
    let open = app
        .library
        .open_libraries
        .iter()
        .find(|open| open.library_id == library)?;
    let found = open
        .tables
        .values()
        .flatten()
        .find(|candidate| candidate.row_id == row)?;
    let mpn = found.primary_mpn.mpn.trim();
    if mpn.is_empty() {
        return None;
    }
    let maker = found.primary_mpn.manufacturer.trim();
    Some(Approved {
        mpn: mpn.to_string(),
        manufacturer: (!maker.is_empty()).then(|| maker.to_string()),
    })
}
