//! Data the views derive from an open document, kept by the document's
//! revision so a view pass reads it instead of deriving it again (#3740).
//! Filled on demand from `&self`, like `DocumentState::ownership`. A
//! revision names one content of its document, so an entry is never stale:
//! an edit, an undo or a reload moves the revision and the next read
//! derives afresh. `UiState` holds them, not `DocumentState`: they are view
//! data (a locale, a filter, palette rows), not document state.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::PcbLayer;
use signex_types::schematic::SchematicSheet;

use crate::app::handlers::editing_commands::net_color_palette::{PaletteRow, sheet_palette_rows};
use crate::app::view::parameter_manager::listing::{ListingKey, ParameterListing};

#[cfg(test)]
thread_local! {
    /// Test probe: how many times this thread walked a board for the layers
    /// it uses.
    pub(crate) static USED_LAYER_WALKS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
    /// Test probe: how many times this thread derived a sheet's net colour
    /// palette rows.
    pub(crate) static PALETTE_DERIVATIONS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
    /// Test probe: how many times this thread derived the Parameter
    /// Manager's listing.
    pub(crate) static PARAMETER_LISTINGS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// The layers a board uses, with the board revision they were read at.
type UsedLayersAt = (u64, Arc<HashSet<PcbLayer>>);

/// The memos, one per kind of derived data.
#[derive(Default)]
pub(crate) struct DocumentMemos {
    /// The layers each board uses (Used On), by path, with the board
    /// revision they were read at. Board revisions are unique per path.
    used_layers: RefCell<HashMap<PathBuf, UsedLayersAt>>,
    /// The net colour palette's rows of the sheet it last listed, with that
    /// sheet's revision. Sheet revisions are unique across sheets.
    palette: RefCell<Option<(u64, Arc<[PaletteRow]>)>>,
    /// The Parameter Manager's last listing, with the key it was derived
    /// under (its sheets, their revisions, the filter).
    parameter_listing: RefCell<Option<(ListingKey, Arc<ParameterListing>)>>,
}

impl DocumentMemos {
    /// The Parameter Manager's listing under `key`: `derive` runs once per
    /// key, then every read of a view pass shares its result.
    pub(crate) fn parameter_listing(
        &self,
        key: ListingKey,
        derive: impl FnOnce() -> ParameterListing,
    ) -> Arc<ParameterListing> {
        let mut memo = self.parameter_listing.borrow_mut();
        if let Some((at, listing)) = memo.as_ref()
            && *at == key
        {
            return Arc::clone(listing);
        }
        #[cfg(test)]
        PARAMETER_LISTINGS.with(|n| n.set(n.get() + 1));
        let listing = Arc::new(derive());
        *memo = Some((key, Arc::clone(&listing)));
        listing
    }

    /// The palette rows of `sheet`, every net, `sheet` being at `revision`:
    /// derived once per revision, then shared by every read of a view pass.
    pub(crate) fn palette_rows(&self, revision: u64, sheet: &SchematicSheet) -> Arc<[PaletteRow]> {
        let mut palette = self.palette.borrow_mut();
        if let Some((at, rows)) = palette.as_ref()
            && *at == revision
        {
            return Arc::clone(rows);
        }
        #[cfg(test)]
        PALETTE_DERIVATIONS.with(|n| n.set(n.get() + 1));
        let rows: Arc<[PaletteRow]> = sheet_palette_rows(sheet).into();
        *palette = Some((revision, Arc::clone(&rows)));
        rows
    }

    /// The layers `board` uses, `board` being the board at `path` at
    /// `revision`: walked once per revision, then shared by the Layers
    /// panel, the layer strip and the Layer dropdown.
    pub(crate) fn used_layers(
        &self,
        path: &Path,
        revision: u64,
        board: &PcbBoard,
    ) -> Arc<HashSet<PcbLayer>> {
        let mut boards = self.used_layers.borrow_mut();
        if let Some((at, used)) = boards.get(path)
            && *at == revision
        {
            return Arc::clone(used);
        }
        #[cfg(test)]
        USED_LAYER_WALKS.with(|n| n.set(n.get() + 1));
        let used = Arc::new(signex_renderer::pcb::used_layers(board));
        boards.insert(path.to_path_buf(), (revision, Arc::clone(&used)));
        used
    }
}
