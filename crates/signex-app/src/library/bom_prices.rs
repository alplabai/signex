//! The BOM's cached prices (#1023), read from the open libraries.
//!
//! Every open library already holds its rows and their cached distributor
//! prices in memory (`OpenLibrary::tables` / `pricing`, refreshed with the
//! library), so building the BOM's [`PriceBook`] reads no file. A placed
//! symbol links to its row by `(library_id, row_id)`; a part placed without
//! that link is matched by MPN instead.

use signex_library::{ComponentRow, age_label, current_pricing};
use signex_output::bom::{LifecycleBook, PriceBook, PriceQuote, library_row_key, mpn_key};

use super::state::{LibraryState, OpenLibrary};

/// The cached quotes of every row of every open library, each row's quotes
/// in its listing order (the first is the one the BOM uses, as the library
/// browser shows it). A price whose SKU no longer matches the row's listing
/// is left out, as everywhere else. For an MPN listed by more than one row,
/// the first row in a fixed order wins: libraries in the order they were
/// opened (so only as stable as that order), tables by name, rows in table
/// order.
pub fn price_book(library: &LibraryState) -> PriceBook {
    price_book_in(library, None)
}

/// [`price_book`] over the libraries whose id is in `allowed`; `None` is
/// every open library (#3571: an agent's scope).
pub fn price_book_in(
    library: &LibraryState,
    allowed: Option<&std::collections::HashSet<uuid::Uuid>>,
) -> PriceBook {
    let mut book = PriceBook::default();
    for open in &library.open_libraries {
        if allowed.is_some_and(|ids| !ids.contains(&open.library_id)) {
            continue;
        }
        let mut tables: Vec<_> = open.tables.iter().collect();
        tables.sort_by(|a, b| a.0.cmp(b.0));
        for row in tables.into_iter().flat_map(|(_, rows)| rows) {
            let quotes = row_quotes(library, open, row);
            if quotes.is_empty() {
                continue;
            }
            let mpn = mpn_key(&row.primary_mpn.mpn);
            if !mpn.is_empty() {
                book.by_mpn.entry(mpn).or_insert_with(|| quotes.clone());
            }
            book.by_row.insert(
                library_row_key(&open.library_id.to_string(), &row.row_id.to_string()),
                quotes,
            );
        }
    }
    book
}

/// The lifecycle word of every row of every open library (#1297), found the
/// way the prices are: by `(library_id, row_id)`, and by MPN for a part
/// placed without the link (the first row wins, in the order of
/// [`price_book_in`]). `allowed` limits the libraries as there.
pub fn lifecycle_book_in(
    library: &LibraryState,
    allowed: Option<&std::collections::HashSet<uuid::Uuid>>,
) -> LifecycleBook {
    let mut book = LifecycleBook::default();
    for open in &library.open_libraries {
        if allowed.is_some_and(|ids| !ids.contains(&open.library_id)) {
            continue;
        }
        let mut tables: Vec<_> = open.tables.iter().collect();
        tables.sort_by(|a, b| a.0.cmp(b.0));
        for row in tables.into_iter().flat_map(|(_, rows)| rows) {
            let word = row.state.bom_word().to_string();
            let mpn = mpn_key(&row.primary_mpn.mpn);
            if !mpn.is_empty() {
                book.by_mpn.entry(mpn).or_insert_with(|| word.clone());
            }
            book.by_row.insert(
                library_row_key(&open.library_id.to_string(), &row.row_id.to_string()),
                word,
            );
        }
    }
    book
}

/// The MPN, manufacturer and lifecycle word of every row of every open
/// library, by `(library_id, row_id)`: what BOM Studio names an approved
/// part by, when the part is an alternate (#2793). `allowed` limits the
/// libraries as in [`price_book_in`].
pub fn row_facts_in(
    library: &LibraryState,
    allowed: Option<&std::collections::HashSet<uuid::Uuid>>,
) -> signex_output::bom::studio::RowFactsBook {
    let mut facts = signex_output::bom::studio::RowFactsBook::new();
    for open in &library.open_libraries {
        if allowed.is_some_and(|ids| !ids.contains(&open.library_id)) {
            continue;
        }
        for row in open.tables.values().flatten() {
            let manufacturer = row.primary_mpn.manufacturer.trim();
            facts.insert(
                library_row_key(&open.library_id.to_string(), &row.row_id.to_string()),
                signex_output::bom::studio::RowFacts {
                    mpn: row.primary_mpn.mpn.clone(),
                    manufacturer: (!manufacturer.is_empty()).then(|| manufacturer.to_string()),
                    lifecycle: Some(row.state.bom_word().to_string()),
                },
            );
        }
    }
    facts
}

/// The cached quotes of `row` of `open`, in its listing order; empty when
/// none is cached. What the BOM prices a row from, and what `search_parts`
/// answers (#1297).
pub fn row_quotes(
    library: &LibraryState,
    open: &OpenLibrary,
    row: &ComponentRow,
) -> Vec<PriceQuote> {
    let Some(cached) = open.pricing.get(&row.row_id) else {
        return Vec::new();
    };
    current_pricing(row, cached)
        .into_iter()
        .map(|(distributor, price)| PriceQuote {
            distributor: distributor.to_string(),
            currency: price.currency.clone(),
            stock: price.stock,
            breaks: price.breaks.iter().map(|b| (b.qty, b.unit_price)).collect(),
            age: age_label(price.age(library.clock)),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashMap};
    use std::path::PathBuf;

    use chrono::{Duration, Utc};
    use signex_library::distributor::PriceBreak;
    use signex_library::{CachedPricing, ComponentRow, DistributorListing, RowPricing};
    use uuid::Uuid;

    use super::*;
    use crate::library::state::{LibraryDisplaySettings, OpenLibrary};

    fn row(mpn: &str, sku: &str) -> ComponentRow {
        let now = Utc::now();
        ComponentRow {
            row_id: Uuid::now_v7(),
            internal_pn: signex_library::InternalPn::new("R"),
            class: signex_library::ComponentClass::new("resistor"),
            datasheet: Default::default(),
            datasheet_label: String::new(),
            description: String::new(),
            more_datasheets: Vec::new(),
            state: signex_library::LifecycleState::Draft,
            symbol_ref: signex_library::PrimitiveRef::new(Uuid::nil(), Uuid::nil()),
            alternate_symbols: Vec::new(),
            footprint_ref: None,
            alternate_footprints: Vec::new(),
            sim_ref: None,
            pin_map_overrides: Vec::new(),
            primary_mpn: signex_library::ManufacturerPart::draft("Yageo", mpn),
            alternates: Vec::new(),
            supply: vec![DistributorListing::new("DigiKey", sku)],
            parameters: Default::default(),
            plm: Default::default(),
            version: "0.0.1".into(),
            released: false,
            symbol_version: String::new(),
            footprint_version: String::new(),
            sim_version: String::new(),
            created: now,
            updated: now,
            content_hash: [0; 32],
            server_revision: None,
        }
    }

    fn cached(sku: &str, fetched_days_ago: i64) -> RowPricing {
        cached_at(sku, fetched_days_ago, 0.1)
    }

    fn cached_at(sku: &str, fetched_days_ago: i64, unit_price: f64) -> RowPricing {
        RowPricing::from([(
            "DigiKey".to_string(),
            BTreeMap::from([(
                sku.to_string(),
                CachedPricing {
                    sku: sku.into(),
                    currency: "USD".into(),
                    stock: Some(42),
                    breaks: vec![PriceBreak { qty: 1, unit_price }],
                    fetched_at: Utc::now() - Duration::days(fetched_days_ago),
                },
            )]),
        )])
    }

    fn library(
        rows: Vec<ComponentRow>,
        pricing: HashMap<Uuid, RowPricing>,
    ) -> (LibraryState, Uuid) {
        let library_id = Uuid::now_v7();
        let mut state = LibraryState {
            clock: Utc::now(),
            ..Default::default()
        };
        state.open_libraries.push(OpenLibrary {
            root: PathBuf::from("/tmp/prices/P.snxlib"),
            display_name: "P".into(),
            library_id,
            tables: HashMap::from([("Resistors".to_string(), rows)]),
            cached_components: Vec::new(),
            cached_symbols: Vec::new(),
            cached_footprints: Vec::new(),
            cached_sims: Vec::new(),
            cached_classes: Vec::new(),
            observed_stamp: None,
            dangling: Default::default(),
            pricing,
            alternate_supply: Default::default(),
            own_edit_stamp: None,
            display: LibraryDisplaySettings::default(),
            provenance: Default::default(),
        });
        (state, library_id)
    }

    #[test]
    fn a_priced_row_is_found_by_its_library_row_and_its_mpn() {
        let priced = row("rc0603fr-0710kl", "DK-1");
        let unpriced = row("GRM188", "DK-2");
        let pricing = HashMap::from([(priced.row_id, cached("DK-1", 3))]);
        let priced_id = priced.row_id;
        let (state, library_id) = library(vec![priced, unpriced], pricing);

        let book = price_book(&state);

        let key = library_row_key(&library_id.to_string(), &priced_id.to_string());
        let quote = &book.by_row[&key][0];
        assert_eq!(quote.distributor, "DigiKey");
        assert_eq!(quote.breaks, vec![(1, 0.1)]);
        assert_eq!(quote.stock, Some(42));
        assert_eq!(quote.age, age_label(Duration::days(3)));
        assert!(book.by_mpn.contains_key("RC0603FR-0710KL"));
        assert_eq!(book.by_row.len(), 1, "an unpriced row adds nothing");
    }

    /// Two rows listing one MPN: the first in table order prices it.
    #[test]
    fn the_first_row_listing_an_mpn_wins() {
        let first = row("RC0603", "DK-1");
        let second = row("rc0603", "DK-2");
        let pricing = HashMap::from([
            (first.row_id, cached_at("DK-1", 1, 0.1)),
            (second.row_id, cached_at("DK-2", 1, 0.9)),
        ]);
        let (state, _) = library(vec![first, second], pricing);
        assert_eq!(
            price_book(&state).by_mpn["RC0603"][0].breaks,
            vec![(1, 0.1)]
        );
    }

    /// #1297: the library's words are the ones the BOM ranks.
    #[test]
    fn the_library_words_are_the_words_the_bom_ranks() {
        use signex_library::{BOM_UNKNOWN, LifecycleState};
        use signex_output::bom::lifecycle as word;
        assert_eq!(LifecycleState::Released.bom_word(), word::ACTIVE);
        assert_eq!(LifecycleState::Deprecated.bom_word(), word::NRND);
        assert_eq!(LifecycleState::Obsolete.bom_word(), word::EOL);
        assert_eq!(LifecycleState::Draft.bom_word(), word::DRAFT);
        assert_eq!(LifecycleState::InReview.bom_word(), word::IN_REVIEW);
        assert_eq!(BOM_UNKNOWN, word::UNKNOWN);
    }

    #[test]
    fn a_row_is_found_by_its_library_row_and_its_mpn_with_its_state_word() {
        let mut released = row("RC0603", "DK-1");
        released.state = signex_library::LifecycleState::Released;
        let mut obsolete = row("GRM188", "DK-2");
        obsolete.state = signex_library::LifecycleState::Obsolete;
        let (released_id, obsolete_id) = (released.row_id, obsolete.row_id);
        let (state, library_id) = library(vec![released, obsolete], HashMap::new());

        let book = lifecycle_book_in(&state, None);

        let key = |row: Uuid| library_row_key(&library_id.to_string(), &row.to_string());
        assert_eq!(book.by_row[&key(released_id)], "Active");
        assert_eq!(book.by_row[&key(obsolete_id)], "EOL");
        assert_eq!(book.by_mpn["GRM188"], "EOL");
        let none = std::collections::HashSet::new();
        assert!(lifecycle_book_in(&state, Some(&none)).by_row.is_empty());
    }

    #[test]
    fn a_price_for_a_replaced_sku_is_not_used() {
        let r = row("RC0603", "DK-NEW");
        let pricing = HashMap::from([(r.row_id, cached("DK-OLD", 1))]);
        let (state, _) = library(vec![r], pricing);
        assert!(price_book(&state).is_empty());
    }
}
