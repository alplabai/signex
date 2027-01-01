//! Fills of an earlier revision of a board, laid on the board as it is now
//! (#3971): while the new fills are worked out the canvas keeps drawing the
//! old copper, each pour's under that pour, wherever it now sits in
//! `PcbBoard::zones`.

use std::borrow::Cow;
use std::collections::BTreeMap;

use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::ZoneFills;

impl ZoneFills {
    /// These fills by `board`'s zone order: a fill or an unfilled entry
    /// moves to the index its pour (by id) has on `board`; a pour `board`
    /// no longer has drops out. Borrowed when every index already holds.
    pub fn laid_on(&self, board: &PcbBoard) -> Cow<'_, ZoneFills> {
        let holds =
            |index: usize, zone: Uuid| board.zones.get(index).is_some_and(|z| z.uuid == zone);
        let aligned = self.fills.iter().all(|f| holds(f.index, f.zone))
            && self.unfilled.iter().all(|(at, zone, _)| holds(*at, *zone));
        if aligned {
            return Cow::Borrowed(self);
        }
        let place: BTreeMap<Uuid, usize> = (board.zones.iter().enumerate())
            .map(|(index, zone)| (zone.uuid, index))
            .collect();
        let mut fills: Vec<_> = (self.fills.iter())
            .filter_map(|fill| {
                let index = *place.get(&fill.zone)?;
                let mut fill = fill.clone();
                fill.index = index;
                Some(fill)
            })
            .collect();
        fills.sort_by_key(|fill| fill.index);
        let mut unfilled: Vec<_> = (self.unfilled.iter())
            .filter_map(|(_, zone, why)| Some((*place.get(zone)?, *zone, *why)))
            .collect();
        unfilled.sort_by_key(|(index, _, _)| *index);
        let source_fills = (self.source_fills.iter())
            .filter(|zone| place.contains_key(zone))
            .copied()
            .collect();
        Cow::Owned(ZoneFills {
            fills,
            unfilled,
            source_fills,
            unresolved_pockets: self.unresolved_pockets.clone(),
            grown: self.grown.clone(),
        })
    }
}

#[cfg(test)]
#[path = "laid_on_tests.rs"]
mod tests;
