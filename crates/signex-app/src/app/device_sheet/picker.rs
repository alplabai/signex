//! The Device Sheet Symbol picker's state (#3511, mockup row 230): the
//! listing once read, the search text and the card picked, and the groups
//! the view draws, one per open library. Pure: the listing arrives in a
//! message.

use std::path::PathBuf;
use std::sync::Arc;

use super::listing::{DeviceSheet, DeviceSheetListing};

/// The picker while it is open.
#[derive(Debug, Clone)]
pub struct DeviceSheetPicker {
    /// The read this picker waits for; an older read is dropped.
    pub(crate) generation: u64,
    /// The sheet the picker was opened on: the symbol lands there.
    pub(crate) target: PathBuf,
    /// `None` while the libraries are being read.
    pub(crate) listing: Option<Arc<DeviceSheetListing>>,
    /// Cards whose name or path holds this text show, without case.
    pub(crate) query: String,
    /// The picked card, by its index in the listing.
    pub(crate) picked: Option<usize>,
}

/// The cards of one library, in the order the view draws them.
#[derive(Debug, Clone)]
pub struct DeviceSheetGroup<'a> {
    pub library: &'a str,
    /// Each card's index in the listing, with the sheet.
    pub cards: Vec<(usize, &'a DeviceSheet)>,
}

impl DeviceSheetPicker {
    /// A picker for `target`, waiting for read `generation`.
    pub(crate) fn new(generation: u64, target: PathBuf) -> Self {
        Self {
            generation,
            target,
            listing: None,
            query: String::new(),
            picked: None,
        }
    }

    /// The read landed: the first card that shows is picked.
    pub(crate) fn take_listing(&mut self, listing: Arc<DeviceSheetListing>) {
        self.listing = Some(listing);
        self.picked = self.first_shown();
    }

    /// The search changed; a picked card it hides gives way to the first
    /// card that shows.
    pub(crate) fn set_query(&mut self, query: String) {
        self.query = query;
        if self.picked_sheet().is_none() {
            self.picked = self.first_shown();
        }
    }

    /// Pick the card at `index`, when it is one that shows.
    pub(crate) fn pick(&mut self, index: usize) {
        let shown = self.sheets().get(index).is_some_and(|s| self.shows(s));
        if shown {
            self.picked = Some(index);
        }
    }

    /// The picked sheet, while its card shows: what Place places.
    pub(crate) fn picked_sheet(&self) -> Option<&DeviceSheet> {
        let sheet = self.sheets().get(self.picked?)?;
        self.shows(sheet).then_some(sheet)
    }

    pub(crate) fn is_listed(&self) -> bool {
        self.listing.is_some()
    }

    /// How many device sheets the libraries hold, search aside.
    pub(crate) fn total(&self) -> usize {
        self.sheets().len()
    }

    /// One group per library with a card that shows, in listing order.
    pub(crate) fn groups(&self) -> Vec<DeviceSheetGroup<'_>> {
        let mut groups: Vec<DeviceSheetGroup<'_>> = Vec::new();
        for (index, sheet) in self.sheets().iter().enumerate() {
            if !self.shows(sheet) {
                continue;
            }
            match groups.last_mut() {
                Some(group) if group.library == sheet.library => {
                    group.cards.push((index, sheet));
                }
                _ => groups.push(DeviceSheetGroup {
                    library: &sheet.library,
                    cards: vec![(index, sheet)],
                }),
            }
        }
        groups
    }

    fn sheets(&self) -> &[DeviceSheet] {
        self.listing
            .as_deref()
            .map_or(&[], |listing| listing.sheets.as_slice())
    }

    fn first_shown(&self) -> Option<usize> {
        self.sheets().iter().position(|sheet| self.shows(sheet))
    }

    /// Whether `sheet`'s card shows under the search text.
    fn shows(&self, sheet: &DeviceSheet) -> bool {
        let query = self.query.trim().to_lowercase();
        query.is_empty()
            || sheet.name.to_lowercase().contains(&query)
            || sheet.path.to_lowercase().contains(&query)
    }
}
