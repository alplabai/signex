//! What `LibrarySnapshot::read` asks of each table a library lists, its
//! cached prices and its rows, and what a failed answer of either leaves.

use signex_library::ports::{LibraryQuestion, LibraryReply};

use super::*;

/// Everything one pass over a library's tables read.
pub(super) struct TableScan {
    pub tables: HashMap<String, Vec<ComponentRow>>,
    pub summaries: Vec<ComponentSummary>,
    pub pricing: HashMap<Uuid, signex_library::RowPricing>,
    /// Fetched alternate supply (#3046), read with the prices and under the
    /// same failure rule.
    pub alternate_supply: HashMap<Uuid, signex_library::RowAlternateSupply>,
    /// Tables whose rows failed to read (cached empty), sorted.
    pub unreadable: Vec<String>,
}

/// What to ask about the tables in `names`, for [`scan_tables`].
pub(super) fn table_questions(names: &[String]) -> Vec<LibraryQuestion> {
    let of = |name: &String| {
        [
            LibraryQuestion::Pricing(name.clone()),
            LibraryQuestion::AlternateSupply(name.clone()),
            LibraryQuestion::Table(name.clone()),
        ]
    };
    names.iter().flat_map(of).collect()
}

/// Take the `answers` to [`table_questions`] of `names`. A failed price read
/// is handed to `on_pricing_err` and the table's rows are still taken; a
/// failed row read is handed to `on_read_err` and the table is kept empty.
/// Each caller owns its logging sink and its summary shape (`summarize`).
pub(super) fn scan_tables(
    names: Vec<String>,
    answers: &mut impl Iterator<Item = Result<LibraryReply, LibraryError>>,
    summarize: fn(&ComponentRow) -> ComponentSummary,
    mut on_pricing_err: impl FnMut(&str, &LibraryError),
    mut on_read_err: impl FnMut(&str, &LibraryError),
) -> TableScan {
    let mut scan = TableScan {
        tables: HashMap::new(),
        summaries: Vec::new(),
        pricing: HashMap::new(),
        alternate_supply: HashMap::new(),
        unreadable: Vec::new(),
    };
    for name in names {
        match next(answers) {
            Ok(LibraryReply::Pricing(cached)) => scan.pricing.extend(cached),
            Ok(_) => on_pricing_err(&name, &unasked()),
            Err(e) => on_pricing_err(&name, &e),
        }
        match next(answers) {
            Ok(LibraryReply::AlternateSupply(cached)) => scan.alternate_supply.extend(cached),
            Ok(_) => on_pricing_err(&name, &unasked()),
            Err(e) => on_pricing_err(&name, &e),
        }
        let rows = match next(answers) {
            Ok(LibraryReply::Table(rows)) => Ok(rows),
            Ok(_) => Err(unasked()),
            Err(e) => Err(e),
        };
        match rows {
            Ok(rows) => {
                scan.summaries.extend(rows.iter().map(summarize));
                scan.tables.insert(name, rows);
            }
            Err(e) => {
                on_read_err(&name, &e);
                scan.unreadable.push(name.clone());
                scan.tables.insert(name, Vec::new());
            }
        }
    }
    scan.unreadable.sort();
    scan
}

/// The next answer; none left is an answer the store owes.
pub(super) fn next(
    answers: &mut impl Iterator<Item = Result<LibraryReply, LibraryError>>,
) -> Result<LibraryReply, LibraryError> {
    answers.next().unwrap_or_else(|| Err(unasked()))
}

pub(super) fn unasked() -> LibraryError {
    LibraryError::Backend("the library answered something else than it was asked".into())
}

#[cfg(test)]
mod tests {
    use signex_library::LibraryAdapter;
    use signex_library::ports::answers;

    use super::*;
    use crate::library::test_adapters::{FailingListingAdapter, PricedAdapter};

    fn summarize(row: &ComponentRow) -> ComponentSummary {
        super::super::methods::summarize_row(row)
    }

    fn scan(
        adapter: &dyn LibraryAdapter,
        names: Vec<String>,
        on_pricing_err: impl FnMut(&str, &LibraryError),
        on_read_err: impl FnMut(&str, &LibraryError),
    ) -> TableScan {
        let mut answered = answers(adapter, &table_questions(&names)).into_iter();
        scan_tables(names, &mut answered, summarize, on_pricing_err, on_read_err)
    }

    #[test]
    fn scan_visits_every_table_and_loads_prices() {
        let adapter = PricedAdapter::new(Uuid::now_v7());
        let scan = scan(
            &adapter,
            vec!["R".into(), "C".into()],
            |_, _| panic!("no price error expected"),
            |_, _| panic!("no read error expected"),
        );
        assert_eq!(scan.tables.len(), 2);
        assert!(scan.pricing.contains_key(&adapter.priced_row));
    }

    #[test]
    fn scan_keeps_a_table_empty_when_its_read_fails() {
        let adapter = FailingListingAdapter::new(Uuid::now_v7());
        let mut read_errs = Vec::new();
        let scan = scan(
            &adapter,
            vec!["R".into()],
            |_, _| {},
            |name, _| read_errs.push(name.to_string()),
        );
        assert_eq!(read_errs, ["R"]);
        assert!(scan.tables["R"].is_empty());
    }
}
