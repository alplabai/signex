//! The boxes of a sheet's items, as the selection layer draws them.

use super::*;

#[cfg(test)]
thread_local! {
    /// Test probe: how many times this thread indexed a sheet's non-symbol
    /// item boxes.
    pub(crate) static OTHER_INDEX_BUILDS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// The boxes of the items of one sheet. A symbol body is the only box that
/// costs a library lowering, so a symbol is looked up directly and no body is
/// lowered for any other item; the other kinds share one pass over the sheet.
/// Each index is built on first use and kept, so the overlays of one frame
/// (halos, unions, padlocks, net-tie bridges) share them (#3744).
pub struct ItemBoxes<'a> {
    snapshot: &'a SchematicRenderSnapshot,
    designators: &'a Designators,
    widths: WireWidths<'a>,
    symbols: std::cell::OnceCell<HashMap<uuid::Uuid, &'a Symbol>>,
    others: std::cell::OnceCell<HashMap<SelectedItem, Aabb>>,
}

impl<'a> ItemBoxes<'a> {
    #[must_use]
    pub fn new(
        snapshot: &'a SchematicRenderSnapshot,
        designators: &'a Designators,
        widths: WireWidths<'a>,
    ) -> Self {
        Self {
            snapshot,
            designators,
            widths,
            symbols: std::cell::OnceCell::new(),
            others: std::cell::OnceCell::new(),
        }
    }

    /// The sheet the boxes are of.
    #[must_use]
    pub fn snapshot(&self) -> &'a SchematicRenderSnapshot {
        self.snapshot
    }

    /// The box of each of `items`, aligned with `items`; `None` for an item
    /// the sheet does not hold.
    #[must_use]
    pub fn boxes(&self, items: &[SelectedItem]) -> Vec<Option<Aabb>> {
        items.iter().map(|item| self.box_of(item)).collect()
    }

    fn box_of(&self, item: &SelectedItem) -> Option<Aabb> {
        // A power port's field stands for the port, so it is boxed as one.
        let is_port_field = matches!(
            item.kind,
            SelectedKind::SymbolRefField | SelectedKind::SymbolValField
        ) && self.symbols().get(&item.uuid).is_some_and(|s| s.is_power);
        if item.kind == SelectedKind::Symbol || is_port_field {
            return self
                .symbols()
                .get(&item.uuid)
                .map(|symbol| symbol::symbol_bounds(self.snapshot, symbol));
        }
        self.others().get(item).copied()
    }

    fn symbols(&self) -> &HashMap<uuid::Uuid, &'a Symbol> {
        let snapshot: &'a SchematicRenderSnapshot = self.snapshot;
        self.symbols.get_or_init(|| {
            let mut index = HashMap::with_capacity(snapshot.symbols.len());
            for symbol in &snapshot.symbols {
                index.entry(symbol.uuid).or_insert(symbol);
            }
            index
        })
    }

    fn others(&self) -> &HashMap<SelectedItem, Aabb> {
        self.others.get_or_init(|| {
            #[cfg(test)]
            OTHER_INDEX_BUILDS.with(|n| n.set(n.get() + 1));
            let mut index = HashMap::new();
            let (snapshot, bodies) = (self.snapshot, SymbolBodies::Left);
            for entry in collect_item_bounds_with(snapshot, bodies, self.designators, self.widths) {
                index.entry(entry.item).or_insert(entry.bbox);
            }
            index
        })
    }
}
