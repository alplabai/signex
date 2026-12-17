use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Duration, Utc};
use uuid::Uuid;

use super::*;
use crate::adapter::{LibraryAdapter, LibraryError};
use crate::distributor::PriceBreak;
use crate::manifest::{LibraryMeta, LibraryMode, Manifest, UsersConfig, WorkflowConfig};
use crate::pricing::CachedPricing;
use crate::{DistributorListing, LifecycleState};

fn row(mpn: &str, sku: &str) -> ComponentRow {
    let now = Utc::now();
    ComponentRow {
        row_id: Uuid::now_v7(),
        internal_pn: crate::InternalPn::new("R"),
        class: crate::ComponentClass::new("resistor"),
        datasheet: Default::default(),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Draft,
        symbol_ref: crate::PrimitiveRef::new(Uuid::nil(), Uuid::nil()),
        alternate_symbols: Vec::new(),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: crate::ManufacturerPart::draft("Yageo", mpn),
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

/// One library holding `rows` in the table `Resistors`.
struct Held {
    library_id: Uuid,
    tables: HashMap<String, Vec<ComponentRow>>,
    pricing: HashMap<Uuid, RowPricing>,
}

impl Held {
    fn view(&self) -> BomLibrary<'_> {
        BomLibrary {
            library_id: self.library_id,
            tables: &self.tables,
            pricing: &self.pricing,
        }
    }
}

fn library(rows: Vec<ComponentRow>, pricing: HashMap<Uuid, RowPricing>) -> (Held, Uuid) {
    let library_id = Uuid::now_v7();
    let held = Held {
        library_id,
        tables: HashMap::from([("Resistors".to_string(), rows)]),
        pricing,
    };
    (held, library_id)
}

fn price_book_of(held: &Held) -> signex_bom::PriceBook {
    price_book(&[held.view()], None, Utc::now())
}

#[test]
fn a_priced_row_is_found_by_its_library_row_and_its_mpn() {
    let priced = row("rc0603fr-0710kl", "DK-1");
    let unpriced = row("GRM188", "DK-2");
    let pricing = HashMap::from([(priced.row_id, cached("DK-1", 3))]);
    let priced_id = priced.row_id;
    let (state, library_id) = library(vec![priced, unpriced], pricing);

    let book = price_book_of(&state);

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
        price_book_of(&state).by_mpn["RC0603"][0].breaks,
        vec![(1, 0.1)]
    );
}

/// #1297: the library's words are the words the BOM ranks.
#[test]
fn the_library_words_are_the_words_the_bom_ranks() {
    use crate::{BOM_UNKNOWN, LifecycleState};
    use signex_bom::lifecycle as word;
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
    released.state = LifecycleState::Released;
    let mut obsolete = row("GRM188", "DK-2");
    obsolete.state = LifecycleState::Obsolete;
    let (released_id, obsolete_id) = (released.row_id, obsolete.row_id);
    let (state, library_id) = library(vec![released, obsolete], HashMap::new());

    let book = lifecycle_book(&[state.view()], None);

    let key = |row: Uuid| library_row_key(&library_id.to_string(), &row.to_string());
    assert_eq!(book.by_row[&key(released_id)], "Active");
    assert_eq!(book.by_row[&key(obsolete_id)], "EOL");
    assert_eq!(book.by_mpn["GRM188"], "EOL");
    let none = HashSet::new();
    assert!(
        lifecycle_book(&[state.view()], Some(&none))
            .by_row
            .is_empty()
    );
}

#[test]
fn a_price_for_a_replaced_sku_is_not_used() {
    let r = row("RC0603", "DK-NEW");
    let pricing = HashMap::from([(r.row_id, cached("DK-OLD", 1))]);
    let (state, _) = library(vec![r], pricing);
    assert!(price_book_of(&state).is_empty());
}

#[test]
fn only_the_allowed_libraries_are_priced() {
    let r = row("RC0603", "DK-1");
    let pricing = HashMap::from([(r.row_id, cached("DK-1", 1))]);
    let (state, library_id) = library(vec![r], pricing);
    let now = Utc::now();

    let other = HashSet::from([Uuid::now_v7()]);
    assert!(price_book(&[state.view()], Some(&other), now).is_empty());
    let this = HashSet::from([library_id]);
    assert!(!price_book(&[state.view()], Some(&this), now).is_empty());
}

#[test]
fn a_row_with_no_cached_price_has_no_quotes() {
    let r = row("RC0603", "DK-1");
    assert!(row_quotes(&r, &HashMap::new(), Utc::now()).is_empty());
}

#[test]
fn the_age_of_a_quote_is_read_against_the_given_clock() {
    let r = row("RC0603", "DK-1");
    let pricing = HashMap::from([(r.row_id, cached("DK-1", 0))]);
    let later = Utc::now() + Duration::days(10);
    let quotes = row_quotes(&r, &pricing, later);
    assert_eq!(quotes[0].age, age_label(Duration::days(10)));
}

/// An adapter with two tables, one of which cannot be read, and a symbol
/// lookup that answers not found for the nil uuid and fails for any other.
struct TwoTables {
    manifest: Manifest,
    good: Vec<ComponentRow>,
}

impl TwoTables {
    fn new(good: Vec<ComponentRow>) -> Self {
        Self {
            manifest: Manifest {
                library: LibraryMeta {
                    name: "Two".to_string(),
                    library_id: Uuid::now_v7(),
                    description: None,
                },
                mode: LibraryMode::default(),
                workflow: WorkflowConfig::default(),
                users: UsersConfig::default(),
                tables: Vec::new(),
            },
            good,
        }
    }
}

impl LibraryAdapter for TwoTables {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn list_tables(&self) -> Result<Vec<String>, LibraryError> {
        Ok(vec!["Bad".into(), "Good".into()])
    }

    fn read_table(&self, name: &str) -> Result<Vec<ComponentRow>, LibraryError> {
        match name {
            "Good" => Ok(self.good.clone()),
            _ => Err(LibraryError::Backend("unreadable".into())),
        }
    }

    fn get_symbol(&self, uuid: Uuid) -> Result<crate::Symbol, LibraryError> {
        if uuid.is_nil() {
            Err(LibraryError::NotFound("symbol".into()))
        } else {
            Err(LibraryError::Backend("unreadable symbol".into()))
        }
    }
}

#[test]
fn an_unreadable_table_is_kept_empty_and_said_while_the_others_read() {
    let adapter = TwoTables::new(vec![row("RC0603", "DK-1")]);
    let rows = LibraryRows::read(&adapter, []).expect("the tables list");
    assert_eq!(rows.name, "Two");
    assert!(rows.tables["Bad"].is_empty());
    assert_eq!(rows.tables["Good"].len(), 1);
    assert_eq!(rows.problems.len(), 1, "{:?}", rows.problems);
    assert!(
        rows.problems[0].starts_with("table Bad"),
        "{:?}",
        rows.problems
    );
}

#[test]
fn a_symbol_the_library_lacks_has_no_name_and_no_problem() {
    let adapter = TwoTables::new(Vec::new());
    let own = adapter.manifest().library.library_id;
    let rows = LibraryRows::read(&adapter, [(own, Uuid::nil())]).expect("the tables list");
    assert!(rows.symbol_names.is_empty());
    assert_eq!(rows.problems.len(), 1, "only the unreadable table is said");
}

#[test]
fn a_symbol_of_another_library_is_passed_over() {
    let adapter = TwoTables::new(Vec::new());
    let elsewhere = (Uuid::now_v7(), Uuid::now_v7());
    let rows = LibraryRows::read(&adapter, [elsewhere]).expect("the tables list");
    assert!(rows.symbol_names.is_empty());
    assert_eq!(
        rows.problems.len(),
        1,
        "no lookup was made: {:?}",
        rows.problems
    );
}

#[test]
fn a_symbol_that_fails_to_read_is_said_not_named() {
    let adapter = TwoTables::new(Vec::new());
    let own = adapter.manifest().library.library_id;
    let symbol = Uuid::now_v7();
    let rows = LibraryRows::read(&adapter, [(own, symbol)]).expect("the tables list");
    assert!(rows.symbol_names.is_empty());
    assert!(
        rows.problems
            .iter()
            .any(|p| p.starts_with(&format!("symbol {symbol}"))),
        "{:?}",
        rows.problems
    );
}

#[test]
fn the_view_of_read_rows_prices_them_like_any_other() {
    let priced = row("RC0603", "DK-1");
    let adapter = TwoTables::new(vec![priced.clone()]);
    let mut rows = LibraryRows::read(&adapter, []).expect("the tables list");
    rows.pricing.insert(priced.row_id, cached("DK-1", 1));
    let book = price_book(&[rows.as_bom_library()], None, Utc::now());
    let key = library_row_key(&rows.library_id.to_string(), &priced.row_id.to_string());
    assert_eq!(book.by_row[&key][0].distributor, "DigiKey");
}
