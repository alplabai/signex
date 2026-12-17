//! The sourcing of every line of the Studio (#2793, mockup #113): the
//! approved parts of each line (its own MPN, then its alternates in the
//! project's order) with their offers, the pick rule the project stores for
//! the line, and the picks that follow. The tab keeps one [`Sourcing`] next
//! to the model; a pick edit changes a rule here and
//! [`StudioModel::apply_sourcing`] writes the result into the lines.

use std::collections::{BTreeSet, HashMap};

use signex_types::project::{BomFixedCell, BomLineAlternates, BomPickRule};

use super::pick::{
    ApprovedPart, BulkPick, CellKey, LinePick, LineSourcing, Offer, PickRule, Resolution, cheapest,
    enough_stock, pick_cheapest, resolve_picks,
};
use super::{StudioLine, StudioModel, manufacturer_of, same_currency};
use crate::pricing::row_mpn;
use crate::{BomRow, BomTable, PriceBook, PriceQuote, line_key, mpn_key};

/// What the library says of one of its rows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RowFacts {
    pub mpn: String,
    pub manufacturer: Option<String>,
    /// The BOM word: Active, NRND, EOL, Draft, In review.
    pub lifecycle: Option<String>,
}

/// [`RowFacts`] by library row key, `<library id>/<row id>`.
pub type RowFactsBook = HashMap<String, RowFacts>;

/// What the pane shows of one approved part besides its offers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PartFacts {
    pub manufacturer: Option<String>,
    pub lifecycle: Option<String>,
    /// The library row of an alternate; `None` for the line's own part.
    pub row: Option<String>,
}

/// One line's sourcing: the parts and rule the pick reads, and the facts
/// the pane draws.
#[derive(Debug, Clone, PartialEq)]
pub struct SourcedLine {
    pub sourcing: LineSourcing,
    /// One per part of `sourcing`.
    pub facts: Vec<PartFacts>,
    /// The key the project stores the line's alternates and pick under;
    /// `None` for a line that has none, whose pick cannot be saved.
    pub stored_key: Option<String>,
    /// The variants the project stores an override of this line for. The
    /// pane warns of one the project no longer has; none is ever dropped.
    pub override_variants: Vec<String>,
}

impl SourcedLine {
    /// The index of the part named `mpn`, as the BOM matches MPNs.
    pub fn part_named(&self, mpn: &str) -> Option<usize> {
        let wanted = mpn_key(mpn);
        self.sourcing
            .parts
            .iter()
            .position(|part| mpn_key(&part.mpn) == wanted)
    }

    /// Whether the part at `at` is the line's own, the preferred one.
    pub fn is_own(&self, at: usize) -> bool {
        self.facts.get(at).is_some_and(|facts| facts.row.is_none())
    }
}

/// How one cell stands in its line (item 16: stock is shared).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellState {
    /// The cell holds less than every line picking it needs together.
    pub short: bool,
    /// The line's cheapest cell with enough stock.
    pub cheapest: bool,
    /// The line's current pick.
    pub chosen: bool,
}

/// The sourcing of every line that has a part, and what each picks.
#[derive(Debug, Clone, PartialEq)]
pub struct Sourcing {
    pub lines: Vec<SourcedLine>,
    pub resolution: Resolution,
    /// The currency every offer is in; `None` while no offer is held.
    pub currency: Option<String>,
}

impl Sourcing {
    /// The parts of each row of `table` (`model`'s lines, in the same
    /// order) with their offers from `book`, the rows and rule `stored`
    /// keeps for the line (its override for `variant` when it has one), and
    /// the picks. `facts` names the library rows of the alternates. Offers
    /// are in `model`'s currency; with none, the first offer's, so the
    /// picks never add up prices in two currencies.
    pub fn build(
        table: &BomTable,
        model: &StudioModel,
        book: &PriceBook,
        facts: &RowFactsBook,
        stored: &[BomLineAlternates],
        variant: Option<&str>,
    ) -> Self {
        let mut currency = model.currency.clone();
        let lines: Vec<SourcedLine> = table
            .rows
            .iter()
            .zip(&model.lines)
            .filter_map(|(row, line)| {
                sourced_line(row, line, (book, facts, stored), (&mut currency, variant))
            })
            .collect();
        let resolution = resolve_picks(&sourcings(&lines));
        Self {
            lines,
            resolution,
            currency,
        }
    }

    pub fn line(&self, id: &str) -> Option<&SourcedLine> {
        self.lines.iter().find(|line| line.sourcing.id == id)
    }

    pub fn pick(&self, id: &str) -> Option<&LinePick> {
        self.resolution.picks.iter().find(|pick| pick.id == id)
    }

    /// Give line `id` a rule and pick again for every line (stock is
    /// shared).
    pub fn set_rule(&mut self, id: &str, rule: PickRule) {
        if let Some(line) = self.lines.iter_mut().find(|l| l.sourcing.id == id) {
            line.sourcing.rule = rule;
        }
        self.resolution = resolve_picks(&sourcings(&self.lines));
    }

    /// "Pick cheapest in stock" for the ticked lines.
    pub fn cheapest_for(&self, ticked: &BTreeSet<String>) -> Vec<BulkPick> {
        pick_cheapest(&sourcings(&self.lines), ticked)
    }

    /// How the cell of `part` and `offer` of `line` stands.
    pub fn cell_state(&self, line: &SourcedLine, part: usize, offer: usize) -> CellState {
        let sourcing = &line.sourcing;
        let own = self.pick(&sourcing.id).and_then(|pick| pick.cell.as_ref());
        let (approved, held) = (&sourcing.parts[part], &sourcing.parts[part].offers[offer]);
        let best = cheapest(sourcing, &self.resolution.claims, own);
        CellState {
            short: !enough_stock(&self.resolution.claims, approved, held, sourcing.need, own),
            cheapest: best == Some((part, offer)),
            chosen: own == Some(&sourcing.cell(part, offer)),
        }
    }
}

impl StudioModel {
    /// Write the picks of `sourcing` into the lines, and each line's count
    /// of alternates (a variant's override may differ from the line's own).
    /// The currency the sourcing chose becomes the model's, so the totals
    /// name the currency they are in (#3758).
    pub fn apply_sourcing(&mut self, sourcing: &Sourcing) {
        if let Some(code) = &sourcing.currency {
            self.currency = Some(code.clone());
        }
        self.apply_picks(&sourcing.resolution.picks);
        for sourced in &sourcing.lines {
            if let Some(line) = self.lines.iter_mut().find(|l| l.id == sourced.sourcing.id) {
                line.alternates = sourced.facts.iter().filter(|f| f.row.is_some()).count();
            }
        }
    }
}

/// The rule a stored pick stands for. A Fixed rule with no cell is the
/// default.
pub fn rule_from_stored(pick: BomPickRule, fixed: Option<&BomFixedCell>) -> PickRule {
    match (pick, fixed) {
        (BomPickRule::CheapestInStock, _) => PickRule::CheapestInStock,
        (BomPickRule::Fixed, Some(cell)) => PickRule::Fixed(CellKey {
            mpn: cell.mpn.clone(),
            distributor: cell.distributor.clone(),
        }),
        _ => PickRule::PreferredFirst,
    }
}

/// The quantities the price table of a cell lists.
pub const TIERS: [u32; 4] = [1, 10, 100, 1000];

/// The unit price at each of [`TIERS`]: the break that fits, `None` below
/// the offer's first break.
pub fn tier_prices(offer: &Offer) -> Vec<(u32, Option<f64>)> {
    TIERS
        .iter()
        .map(|&qty| {
            let fits = offer
                .breaks
                .iter()
                .filter(|(at, _)| *at <= qty)
                .max_by_key(|(at, _)| *at);
            (qty, fits.map(|(_, price)| *price))
        })
        .collect()
}

fn sourcings(lines: &[SourcedLine]) -> Vec<LineSourcing> {
    lines.iter().map(|line| line.sourcing.clone()).collect()
}

/// The offers of `quotes` in `currency`; with none chosen yet, the first
/// quote's currency is chosen (#3758).
fn offers_of(quotes: Option<&Vec<PriceQuote>>, currency: &mut Option<String>) -> Vec<Offer> {
    let mut offers = Vec::new();
    for quote in quotes.into_iter().flatten() {
        let wanted = currency.get_or_insert_with(|| quote.currency.clone());
        if same_currency(wanted, &quote.currency) {
            offers.push(Offer::from_quote(quote));
        }
    }
    offers
}

fn sourced_line(
    row: &BomRow,
    line: &StudioLine,
    (book, facts, stored): (&PriceBook, &RowFactsBook, &[BomLineAlternates]),
    (currency, variant): (&mut Option<String>, Option<&str>),
) -> Option<SourcedLine> {
    let stored_key = line_key(row);
    let entry = stored_key
        .as_deref()
        .and_then(|key| stored.iter().find(|entry| entry.line == key));
    let scoped = entry.and_then(|entry| variant.and_then(|name| entry.variants.get(name)));
    let alternates: &[String] =
        scoped.map_or(row.alternates.as_slice(), |held| held.rows.as_slice());
    let mut parts = Vec::new();
    let mut about = Vec::new();
    if let Some(mpn) = row_mpn(row) {
        let by_row = row
            .library_row
            .as_ref()
            .and_then(|key| book.by_row.get(key))
            .filter(|quotes| !quotes.is_empty());
        let quotes = by_row.or_else(|| book.by_mpn.get(&mpn_key(mpn)));
        parts.push(ApprovedPart {
            mpn: mpn.to_string(),
            offers: offers_of(quotes, currency),
        });
        about.push(PartFacts {
            manufacturer: manufacturer_of(row),
            lifecycle: row.lifecycle.clone(),
            row: None,
        });
    }
    for alternate in alternates {
        let known = facts.get(alternate);
        let mpn = known
            .map(|facts| facts.mpn.trim())
            .filter(|mpn| !mpn.is_empty())
            .unwrap_or(alternate.as_str());
        parts.push(ApprovedPart {
            mpn: mpn.to_string(),
            offers: offers_of(book.by_row.get(alternate), currency),
        });
        about.push(PartFacts {
            manufacturer: known.and_then(|facts| facts.manufacturer.clone()),
            lifecycle: known.and_then(|facts| facts.lifecycle.clone()),
            row: Some(alternate.clone()),
        });
    }
    if parts.is_empty() {
        return None;
    }
    let rule = match (scoped, entry) {
        (Some(held), _) => rule_from_stored(held.pick, held.fixed.as_ref()),
        (None, Some(entry)) => rule_from_stored(entry.pick, entry.fixed.as_ref()),
        (None, None) => PickRule::PreferredFirst,
    };
    let override_variants =
        entry.map_or_else(Vec::new, |entry| entry.variants.keys().cloned().collect());
    Some(SourcedLine {
        sourcing: LineSourcing {
            id: line.id.clone(),
            need: line.need,
            parts,
            lifecycle: row.lifecycle.clone(),
            rule,
        },
        facts: about,
        stored_key,
        override_variants,
    })
}
