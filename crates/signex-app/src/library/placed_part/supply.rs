//! What a placed part's Properties show of its library row's supply (#1297):
//! the lifecycle state and the best cached stock offer. Read from the open
//! libraries' memory only; nothing is fetched. A part links to its row by
//! `(library_id, row_id)`, else by its MPN as the BOM matches it; one with
//! neither has no supply.

use chrono::Duration;
use signex_library::{LifecycleState, best_stock_offer, current_pricing};
use signex_output::bom::mpn_key;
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

/// The supply of the row `(library_id, row_id)` among the open libraries,
/// else of the first open row whose MPN is the part's `mpn` (the BOM's own
/// matching, `bom_prices`); empty when neither finds a row.
pub fn part_supply(
    library: &LibraryState,
    library_id: Option<Uuid>,
    row_id: Option<Uuid>,
    mpn: Option<&str>,
) -> PartSupply {
    let linked = library_id.zip(row_id).and_then(|(library_id, row_id)| {
        let open = library
            .open_libraries
            .iter()
            .find(|l| l.library_id == library_id)?;
        let row = open
            .tables
            .values()
            .flatten()
            .find(|r| r.row_id == row_id)?;
        Some((open, row))
    });
    let by_mpn = || {
        let key = mpn_key(mpn?);
        if key.is_empty() {
            return None;
        }
        library.open_libraries.iter().find_map(|open| {
            let row = open
                .tables
                .values()
                .flatten()
                .find(|r| mpn_key(&r.primary_mpn.mpn) == key)?;
            Some((open, row))
        })
    };
    let Some((open, row)) = linked.or_else(by_mpn) else {
        return PartSupply::default();
    };
    let row_id = row.row_id;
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
        let supply = part_supply(&state, Some(lib), Some(row), None);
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
            part_supply(&state, Some(lib), Some(row), None)
                .offer
                .unwrap()
        };
        assert!(!at(STALE_PRICE_DAYS - 1).stale);
        assert!(at(STALE_PRICE_DAYS + 1).stale);
        assert_eq!(at(9).age, "9 d ago");
    }

    #[test]
    fn unknown_stock_or_no_link_has_no_offer() {
        let (state, lib, row) = library_with_price(1, None);
        let supply = part_supply(&state, Some(lib), Some(row), None);
        assert_eq!(supply.state, Some(LifecycleState::Released));
        assert_eq!(supply.offer, None);
        assert_eq!(
            part_supply(&state, None, Some(row), None),
            PartSupply::default(),
            "a part placed without its link or an MPN"
        );
        assert_eq!(
            part_supply(&state, Some(lib), Some(Uuid::now_v7()), None),
            PartSupply::default(),
            "a row that is not open"
        );
    }

    /// A part placed without its row link is found by its MPN, matched as
    /// the BOM matches it (spaces and case ignored); an MPN no open row
    /// has finds nothing.
    #[test]
    fn a_part_without_its_link_is_found_by_its_mpn() {
        let (state, _, _) = library_with_price(2, Some(500));
        let mpn = state.open_libraries[0]
            .tables
            .values()
            .flatten()
            .next()
            .expect("the row")
            .primary_mpn
            .mpn
            .clone();
        assert!(!mpn.is_empty(), "the fixture row has an MPN");
        let typed = format!("  {}  ", mpn.to_lowercase());
        let supply = part_supply(&state, None, None, Some(&typed));
        assert_eq!(supply.state, Some(LifecycleState::Released));
        assert_eq!(supply.offer.map(|o| o.stock), Some(500));
        assert_eq!(
            part_supply(&state, None, None, Some("NOT-IN-ANY-LIBRARY")),
            PartSupply::default()
        );
    }
}
