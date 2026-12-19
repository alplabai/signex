//! The parametric part search of `search_parts` (#1297): the rows of every
//! open library that match the Components panel's query (the same words,
//! read the same way), narrowed by value, package, tolerance, rating and
//! stock, each with its lifecycle state and its cached supplier offers.
//! Nothing is fetched: the offers are the cached prices the BOM prices from
//! (`bom_books::row_quotes`). Shape: `docs/CLI.md`, "BOM and part search".

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use serde_json::{Map, Value, json};
use signex_i18n::I18n;
use signex_library::bom_books::{self, BomLibrary};
use signex_library::{ComponentRow, ParamValue, RowPricing};
use signex_output::bom::PriceQuote;
use uuid::Uuid;

use super::search_words::{SearchKeys, SearchQuery, ValueWord, WordKind};
use super::state::LibraryState;

/// The parameters a `rating` is read from, in order: the generic rating,
/// a voltage, a power and a current rating.
const RATING_PARAMETERS: [&str; 4] = ["rating", "voltage_max", "power", "current_max"];

/// A `value` filter: a number with a prefix or unit, else text.
#[derive(Debug, Clone)]
pub(crate) enum ValueFilter {
    Value(ValueWord),
    Text(String),
    /// A query's value word: the `value` parameter as a number, or its
    /// text read as one (`100nF` stored as text).
    Written(ValueWord),
    /// No `value` parameter: a part whose value is set when it is placed.
    Unset,
}

/// What a search asks.
#[derive(Debug, Clone)]
pub(crate) struct PartSearch {
    pub(crate) query: SearchQuery,
    pub(crate) value: Option<ValueFilter>,
    pub(crate) package: Option<String>,
    /// At most this tolerance.
    pub(crate) tolerance: Option<ValueWord>,
    /// At least this rating.
    pub(crate) rating: Option<ValueWord>,
    pub(crate) min_stock: Option<u32>,
    /// The quantity a unit price is read at.
    pub(crate) quantity: u32,
    pub(crate) limit: usize,
}

fn quantity_of(row: &ComponentRow, name: &str) -> Option<signex_types::quantity::Quantity> {
    row.parameters.get(name).and_then(ParamValue::as_quantity)
}

impl PartSearch {
    /// Whether `row` matches every word and every parameter asked.
    fn matches(&self, i18n: &I18n, row: &ComponentRow) -> bool {
        let keys = SearchKeys::of(i18n, row);
        if !self.query.words().iter().all(|word| keys.matches(word)) {
            return false;
        }
        let value_ok = match &self.value {
            None => true,
            Some(ValueFilter::Value(word)) => {
                quantity_of(row, "value").is_some_and(|q| word.equals(&q))
            }
            Some(ValueFilter::Text(text)) => row
                .parameters
                .get("value")
                .is_some_and(|v| v.display().trim().eq_ignore_ascii_case(text)),
            Some(ValueFilter::Written(word)) => row.parameters.get("value").is_some_and(|v| {
                v.as_quantity().is_some_and(|q| word.equals(&q))
                    || ValueWord::parse(&v.display()).is_some_and(|read| word.same_value(&read))
            }),
            Some(ValueFilter::Unset) => row.parameters.get("value").is_none(),
        };
        let package_ok = self.package.as_deref().is_none_or(|package| {
            row.parameters
                .get("package")
                .is_some_and(|v| v.display().trim().eq_ignore_ascii_case(package))
        });
        let tolerance_ok = self.tolerance.as_ref().is_none_or(|most| {
            quantity_of(row, "tolerance")
                .is_some_and(|q| most.same_unit(&q) && q.base().abs() <= most.base.abs())
        });
        let rating_ok = self.rating.as_ref().is_none_or(|least| {
            RATING_PARAMETERS.iter().any(|name| {
                quantity_of(row, name)
                    .is_some_and(|q| least.same_unit(&q) && q.base() >= least.base)
            })
        });
        value_ok && package_ok && tolerance_ok && rating_ok
    }
}

/// One cached offer as the answer gives it, its unit price read at
/// `quantity` (the minimum order's below it).
fn offer_json(quote: &PriceQuote, quantity: u32) -> Value {
    json!({
        "distributor": quote.distributor,
        "currency": quote.currency,
        "stock": quote.stock,
        "breaks": quote.breaks,
        "unit_price": quote.unit_price_at(quantity),
        "age": quote.age,
    })
}

/// Every open library's rows that match `search`: libraries in the order
/// they were opened, tables by name, rows in table order; at most
/// `search.limit` are listed and `count` says how many matched.
pub(crate) fn search_parts(
    library: &LibraryState,
    i18n: &I18n,
    search: &PartSearch,
    allowed: Option<&HashSet<Uuid>>,
) -> Value {
    let libraries = library.open_libraries.iter().map(|open| SearchedLibrary {
        books: BomLibrary {
            library_id: open.library_id,
            tables: &open.tables,
            pricing: &open.pricing,
        },
        display_name: &open.display_name,
    });
    search_in(libraries, library.clock, i18n, search, allowed)
}

/// [`search_parts`]; when it finds nothing, no `value` was asked and the
/// query's last word is a value (`cap 100nF`), the words before it again,
/// keeping only the rows whose `value` is that word. That answer says so in
/// `value_filter`. When no row has that value, the rows with no `value`
/// set (parts whose value is set when placed) answer, flagged with
/// `value_unmatched: true`; when there are none either, the plain answer
/// stands.
pub(crate) fn search_parts_or_value_word(
    library: &LibraryState,
    i18n: &I18n,
    search: &PartSearch,
    allowed: Option<&HashSet<Uuid>>,
) -> Value {
    let plain = search_parts(library, i18n, search, allowed);
    if plain["count"].as_u64() != Some(0) || search.value.is_some() {
        return plain;
    }
    let Some((before, word)) = search.query.value_tail() else {
        return plain;
    };
    let WordKind::Value(value) = &word.kind else {
        return plain;
    };
    let narrowed = PartSearch {
        query: before,
        value: Some(ValueFilter::Written(value.clone())),
        ..search.clone()
    };
    let mut found = search_parts(library, i18n, &narrowed, allowed);
    let mut unmatched = false;
    if found["count"].as_u64() == Some(0) {
        let generic = PartSearch {
            value: Some(ValueFilter::Unset),
            ..narrowed
        };
        found = search_parts(library, i18n, &generic, allowed);
        if found["count"].as_u64() == Some(0) {
            return plain;
        }
        unmatched = true;
    }
    if let Value::Object(map) = &mut found {
        map.insert("value_filter".into(), json!(word.text));
        if unmatched {
            map.insert("value_unmatched".into(), json!(true));
        }
    }
    found
}

/// One library as a search reads it: from an open library, or from a
/// [`PartCatalog`].
struct SearchedLibrary<'a> {
    books: BomLibrary<'a>,
    display_name: &'a str,
}

/// The open libraries' rows and cached prices, owned, so a search can run
/// off the update thread (#3908). Taken at one `LibraryState::data_version`;
/// [`PartCatalog::search`] answers as [`search_parts`] did then.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PartCatalog {
    libraries: Vec<CatalogLibrary>,
    /// The `LibraryState::clock` the cached offers' ages are read at.
    clock: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
struct CatalogLibrary {
    library_id: Uuid,
    display_name: String,
    tables: HashMap<String, Vec<ComponentRow>>,
    pricing: HashMap<Uuid, RowPricing>,
}

impl PartCatalog {
    /// The open libraries of `library` as they are now, in the order opened.
    pub(crate) fn of(library: &LibraryState) -> Self {
        let libraries = library
            .open_libraries
            .iter()
            .map(|open| CatalogLibrary {
                library_id: open.library_id,
                display_name: open.display_name.clone(),
                tables: open.tables.clone(),
                pricing: open.pricing.clone(),
            })
            .collect();
        Self {
            libraries,
            clock: library.clock,
        }
    }

    /// [`search_parts`] over the catalog.
    pub(crate) fn search(
        &self,
        i18n: &I18n,
        search: &PartSearch,
        allowed: Option<&HashSet<Uuid>>,
    ) -> Value {
        let libraries = self.libraries.iter().map(|library| SearchedLibrary {
            books: BomLibrary {
                library_id: library.library_id,
                tables: &library.tables,
                pricing: &library.pricing,
            },
            display_name: &library.display_name,
        });
        search_in(libraries, self.clock, i18n, search, allowed)
    }
}

/// The search of [`search_parts`] over `libraries`, the offers aged at `now`.
fn search_in<'a>(
    libraries: impl Iterator<Item = SearchedLibrary<'a>>,
    now: DateTime<Utc>,
    i18n: &I18n,
    search: &PartSearch,
    allowed: Option<&HashSet<Uuid>>,
) -> Value {
    let mut matches = Vec::new();
    let mut count = 0usize;
    for open in libraries {
        let library_id = open.books.library_id;
        // An agent's scope: only the libraries its project lists (#3571).
        if allowed.is_some_and(|ids| !ids.contains(&library_id)) {
            continue;
        }
        let mut tables: Vec<_> = open.books.tables.iter().collect();
        tables.sort_by(|a, b| a.0.cmp(b.0));
        for row in tables.into_iter().flat_map(|(_, rows)| rows) {
            if !search.matches(i18n, row) {
                continue;
            }
            let quotes = bom_books::row_quotes(row, open.books.pricing, now);
            let in_stock = |least: u32| quotes.iter().any(|q| q.stock.is_some_and(|s| s >= least));
            if search.min_stock.is_some_and(|least| !in_stock(least)) {
                continue;
            }
            count += 1;
            if matches.len() >= search.limit {
                continue;
            }
            let parameters: Map<String, Value> = row
                .parameters
                .iter()
                .map(|(name, value)| (name.clone(), json!(value.display())))
                .collect();
            matches.push(json!({
                "library": library_id,
                "library_name": open.display_name,
                "part": row.row_id,
                "internal_pn": row.internal_pn.as_str(),
                "mpn": row.primary_mpn.mpn,
                "manufacturer": row.primary_mpn.manufacturer,
                "description": row.description,
                "lifecycle": row.state.as_str(),
                "parameters": parameters,
                "stock": quotes.iter().filter_map(|q| q.stock).max(),
                "offers": quotes.iter().map(|q| offer_json(q, search.quantity)).collect::<Vec<_>>(),
            }));
        }
    }
    json!({
        "source": "cache",
        "count": count,
        "truncated": count > matches.len(),
        "matches": matches,
    })
}
