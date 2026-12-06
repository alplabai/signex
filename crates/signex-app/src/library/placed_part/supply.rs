//! What a placed part's Properties show of its library row's supply (#1297):
//! the lifecycle state and the best cached stock offer. Read from the open
//! libraries' memory only; nothing is fetched. A part links to its row by
//! `(library_id, row_id)`; one placed without that link has no supply.

use chrono::Duration;
use signex_library::{LifecycleState, best_stock_offer, current_pricing};
use uuid::Uuid;

use crate::library::state::LibraryState;

/// A cached price older than this many days is stale: its age draws in the
/// warn tone (Caner, 2026-12-06, #1297). Information only; nothing blocks.
pub const STALE_PRICE_DAYS: i64 = 7;

/// The offer that reports the part's best stock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockOffer {
    /// Units the offer reports.
    pub stock: u32,
    /// The distributor that reports them.
    pub distributor: String,
    /// How long ago the offer was fetched, as the library words it.
    pub age: String,
    /// The offer is older than [`STALE_PRICE_DAYS`].
    pub stale: bool,
}

/// A placed part's library row, as its Properties show it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartSupply {
    /// The row's lifecycle state; `None` when the row is not found.
    pub state: Option<LifecycleState>,
    /// The best cached stock offer; `None` reads "—" (unknown stock counts
    /// as available).
    pub offer: Option<StockOffer>,
}

/// The supply of the row `(library_id, row_id)` among the open libraries;
/// empty when the link is missing or the row is not open.
pub fn part_supply(
    library: &LibraryState,
    library_id: Option<Uuid>,
    row_id: Option<Uuid>,
) -> PartSupply {
    let (Some(library_id), Some(row_id)) = (library_id, row_id) else {
        return PartSupply::default();
    };
    let Some(open) = library
        .open_libraries
        .iter()
        .find(|l| l.library_id == library_id)
    else {
        return PartSupply::default();
    };
    let Some(row) = open.tables.values().flatten().find(|r| r.row_id == row_id) else {
        return PartSupply::default();
    };
    let offer = open.pricing.get(&row_id).and_then(|cached| {
        let best = best_stock_offer(row, cached)?;
        let (distributor, price) = current_pricing(row, cached)
            .into_iter()
            .find(|(_, p)| std::ptr::eq(*p, best))?;
        let age = price.age(library.clock);
        Some(StockOffer {
            stock: best.stock?,
            distributor: distributor.to_string(),
            age: signex_library::age_label(age),
            stale: age > Duration::days(STALE_PRICE_DAYS),
        })
    });
    PartSupply {
        state: Some(row.state),
        offer,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};
    use std::path::PathBuf;

    use chrono::Utc;
    use signex_library::distributor::PriceBreak;
    use signex_library::{CachedPricing, DistributorListing, RowPricing};

    use super::*;
    use crate::library::state::{LibraryDisplaySettings, OpenLibrary};

    const SKU: &str = "DK-1";

    /// One open library holding a Released row listed at DigiKey, its price
    /// fetched `days` ago reporting `stock`.
    fn library_with_price(days: i64, stock: Option<u32>) -> (LibraryState, Uuid, Uuid) {
        let mut row = crate::library::component_preview::test_row();
        row.state = LifecycleState::Released;
        row.supply = vec![DistributorListing::new("DigiKey", SKU)];
        let (library_id, row_id) = (Uuid::now_v7(), row.row_id);
        let pricing = RowPricing::from([(
            "DigiKey".to_string(),
            BTreeMap::from([(
                SKU.to_string(),
                CachedPricing {
                    sku: SKU.into(),
                    currency: "USD".into(),
                    stock,
                    breaks: vec![PriceBreak {
                        qty: 1,
                        unit_price: 0.1,
                    }],
                    fetched_at: Utc::now() - Duration::days(days),
                },
            )]),
        )]);
        let mut state = LibraryState {
            clock: Utc::now(),
            ..Default::default()
        };
        state.open_libraries.push(OpenLibrary {
            root: PathBuf::from("/tmp/supply/P.snxlib"),
            display_name: "P".into(),
            library_id,
            tables: HashMap::from([("Resistors".to_string(), vec![row])]),
            cached_components: Vec::new(),
            cached_symbols: Vec::new(),
            cached_footprints: Vec::new(),
            cached_sims: Vec::new(),
            cached_classes: Vec::new(),
            observed_stamp: None,
            dangling: Default::default(),
            pricing: HashMap::from([(row_id, pricing)]),
            alternate_supply: Default::default(),
            own_edit_stamp: None,
            display: LibraryDisplaySettings::default(),
            provenance: Default::default(),
        });
        (state, library_id, row_id)
    }

    #[test]
    fn a_fresh_offer_is_not_stale_and_names_its_distributor() {
        let (state, lib, row) = library_with_price(3, Some(41_200));
        let supply = part_supply(&state, Some(lib), Some(row));
        assert_eq!(supply.state, Some(LifecycleState::Released));
        assert_eq!(
            supply.offer,
            Some(StockOffer {
                stock: 41_200,
                distributor: "DigiKey".into(),
                age: "3 d ago".into(),
                stale: false,
            })
        );
    }

    /// Six days old is fresh; eight is stale.
    #[test]
    fn an_offer_older_than_seven_days_is_stale() {
        let at = |days| {
            let (state, lib, row) = library_with_price(days, Some(10));
            part_supply(&state, Some(lib), Some(row)).offer.unwrap()
        };
        assert!(!at(STALE_PRICE_DAYS - 1).stale);
        assert!(at(STALE_PRICE_DAYS + 1).stale);
        assert_eq!(at(9).age, "9 d ago");
    }

    #[test]
    fn unknown_stock_or_no_link_has_no_offer() {
        let (state, lib, row) = library_with_price(1, None);
        let supply = part_supply(&state, Some(lib), Some(row));
        assert_eq!(supply.state, Some(LifecycleState::Released));
        assert_eq!(supply.offer, None);
        assert_eq!(
            part_supply(&state, None, Some(row)),
            PartSupply::default(),
            "a part placed without its link"
        );
        assert_eq!(
            part_supply(&state, Some(lib), Some(Uuid::now_v7())),
            PartSupply::default(),
            "a row that is not open"
        );
    }
}
