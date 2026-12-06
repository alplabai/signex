//! Offers, cell maths and pick rules of BOM Studio (#2793, mockup #113).
//!
//! A line holds an ordered list of approved MPNs (preferred first). Each
//! MPN is offered by some distributors; one (MPN, distributor) pair is a
//! cell. [`CellQuote::at`] prices a cell at the line's need, [`resolve_picks`]
//! applies each line's [`PickRule`] and [`StudioModel::apply_picks`] writes
//! the result into the lines. Pure data: stock is `Option`, `None` is
//! unknown and counts as enough, as in `StudioModel::build`.

use std::collections::{BTreeMap, BTreeSet};

use super::{StudioIssue, StudioLine, StudioModel};
use crate::{PriceBook, PriceQuote, mpn_key, round_cents};

/// One distributor's offer of one MPN.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub distributor: String,
    pub stock: Option<u32>,
    /// `(quantity, unit price)`, in any order.
    pub breaks: Vec<(u32, f64)>,
    /// Minimum order; `None` takes the smallest break.
    pub moq: Option<u32>,
    /// Order multiple; 0 reads as 1.
    pub multiple: u32,
    /// The distributor's own number; a quote may not carry one.
    pub supplier_pn: Option<String>,
    pub age: String,
}

impl Offer {
    /// A cached quote as an offer; the cache has no multiple or part number.
    pub fn from_quote(quote: &PriceQuote) -> Self {
        Self {
            distributor: quote.distributor.clone(),
            stock: quote.stock,
            breaks: quote.breaks.clone(),
            moq: None,
            multiple: 1,
            supplier_pn: None,
            age: quote.age.clone(),
        }
    }
}

/// One approved MPN with its offers, one per distributor that carries it.
#[derive(Debug, Clone, PartialEq)]
pub struct ApprovedPart {
    pub mpn: String,
    pub offers: Vec<Offer>,
}

/// The approved MPNs of `mpns` (preferred first) with the quotes `book`
/// holds for each by MPN, in `currency` when one is asked.
pub fn approved_parts(
    book: &PriceBook,
    mpns: &[String],
    currency: Option<&str>,
) -> Vec<ApprovedPart> {
    mpns.iter()
        .map(|mpn| ApprovedPart {
            mpn: mpn.clone(),
            offers: book
                .by_mpn
                .get(&mpn_key(mpn))
                .into_iter()
                .flatten()
                .filter(|quote| currency.is_none_or(|c| same_code(c, &quote.currency)))
                .map(Offer::from_quote)
                .collect(),
        })
        .collect()
}

/// Every distributor of `book` (in `currency` when asked), sorted by name:
/// the columns of the matrix and of Compare.
pub fn book_distributors(book: &PriceBook, currency: Option<&str>) -> Vec<String> {
    book.by_row
        .values()
        .chain(book.by_mpn.values())
        .flatten()
        .filter(|quote| currency.is_none_or(|c| same_code(c, &quote.currency)))
        .map(|quote| quote.distributor.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn same_code(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// A cell: an approved MPN at one distributor. Held by name, so a pick
/// survives a reorder of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellKey {
    pub mpn: String,
    pub distributor: String,
}

/// The next break above the order, and what buying it costs in total.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NextBreak {
    pub qty: u32,
    pub unit_price: f64,
    /// `unit_price` x `qty`, to cents.
    pub cost: f64,
}

/// What a cell costs at a need.
#[derive(Debug, Clone, PartialEq)]
pub struct CellQuote {
    pub need: u32,
    pub moq: u32,
    pub multiple: u32,
    /// `max(need, moq)` rounded up to the multiple; 0 for no need.
    pub order_qty: u32,
    /// The quantity of the break applied.
    pub break_qty: u32,
    pub unit_price: f64,
    /// `unit_price` x `order_qty`, to cents.
    pub extended: f64,
    pub next: Option<NextBreak>,
    /// The next break costs less in total than this order, and the stock
    /// holds it (item 14: shown, never switched to).
    pub saves: bool,
}

impl CellQuote {
    /// `None` for an offer without breaks.
    pub fn at(offer: &Offer, need: u32) -> Option<Self> {
        let lowest = offer.breaks.iter().min_by_key(|(qty, _)| *qty)?;
        let moq = offer.moq.unwrap_or(lowest.0).max(1);
        let multiple = offer.multiple.max(1);
        let order_qty = if need == 0 {
            0
        } else {
            need.max(moq).div_ceil(multiple).saturating_mul(multiple)
        };
        let (break_qty, unit_price) = offer
            .breaks
            .iter()
            .filter(|(qty, _)| *qty <= order_qty)
            .max_by_key(|(qty, _)| *qty)
            .copied()
            .unwrap_or(*lowest);
        let extended = round_cents(unit_price * f64::from(order_qty));
        let next = offer
            .breaks
            .iter()
            .filter(|(qty, _)| *qty > order_qty)
            .min_by_key(|(qty, _)| *qty)
            .map(|&(qty, price)| NextBreak {
                qty,
                unit_price: price,
                cost: round_cents(price * f64::from(qty)),
            });
        let saves = next
            .is_some_and(|n| n.cost < extended && offer.stock.is_none_or(|stock| stock >= n.qty));
        Some(Self {
            need,
            moq,
            multiple,
            order_qty,
            break_qty,
            unit_price,
            extended,
            next,
            saves,
        })
    }

    /// "0.084 € @100+".
    pub fn price_text(&self, currency: &str) -> String {
        format!(
            "{:.3} {} @{}+",
            self.unit_price,
            currency_sign(currency),
            self.break_qty
        )
    }

    /// "25.70 € for 306".
    pub fn extended_text(&self, currency: &str) -> String {
        format!(
            "{:.2} {} for {}",
            self.extended,
            currency_sign(currency),
            self.order_qty
        )
    }

    /// "MOQ 10 · ×5 · order 306 → 310".
    pub fn order_text(&self) -> String {
        let multiple = if self.multiple > 1 {
            format!(" · ×{}", self.multiple)
        } else {
            String::new()
        };
        format!(
            "MOQ {}{multiple} · order {} → {}",
            self.moq, self.need, self.order_qty
        )
    }

    /// The saving hint when the next break costs less in total, else the
    /// muted "next break" line; `None` with no break above.
    pub fn next_text(&self, currency: &str) -> Option<String> {
        let (next, sign) = (self.next?, currency_sign(currency));
        Some(if self.saves {
            format!(
                "{}+ → {:.3} {sign}: buying {} costs {:.2} {sign} vs {:.2} {sign}",
                next.qty, next.unit_price, next.qty, next.cost, self.extended
            )
        } else {
            format!("next break {}+ {:.3} {sign}", next.qty, next.unit_price)
        })
    }
}

/// The sign printed after an amount; an unknown code stands for itself.
pub(super) fn currency_sign(code: &str) -> String {
    match code.trim().to_ascii_uppercase().as_str() {
        "EUR" => "€".into(),
        "USD" => "$".into(),
        "GBP" => "£".into(),
        _ => code.trim().to_string(),
    }
}

/// How a line chooses its cell.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PickRule {
    /// The preferred MPN's cheapest in-stock distributor, else the next
    /// approved MPN's, and so on (item 12: the default).
    #[default]
    PreferredFirst,
    /// The cheapest in-stock cell over every approved MPN (item 5).
    CheapestInStock,
    /// A cell chosen by hand; a refresh never changes it (item 12).
    Fixed(CellKey),
}

/// What a line offers to the pick: its need, approved MPNs and rule.
#[derive(Debug, Clone, PartialEq)]
pub struct LineSourcing {
    /// [`StudioLine::id`].
    pub id: String,
    pub need: u32,
    /// Preferred first, alternates in order.
    pub parts: Vec<ApprovedPart>,
    /// The preferred MPN's lifecycle word ("Active", "NRND", "EOL").
    pub lifecycle: Option<String>,
    pub rule: PickRule,
}

impl LineSourcing {
    pub fn for_line(
        line: &StudioLine,
        parts: Vec<ApprovedPart>,
        lifecycle: Option<String>,
        rule: PickRule,
    ) -> Self {
        Self {
            id: line.id.clone(),
            need: line.need,
            parts,
            lifecycle,
            rule,
        }
    }

    fn preferred_is_worn(&self) -> bool {
        self.lifecycle.as_deref().is_some_and(|word| {
            ["NRND", "EOL"]
                .iter()
                .any(|worn| word.trim().eq_ignore_ascii_case(worn))
        })
    }

    pub(super) fn cell(&self, part: usize, offer: usize) -> CellKey {
        CellKey {
            mpn: self.parts[part].mpn.clone(),
            distributor: self.parts[part].offers[offer].distributor.clone(),
        }
    }

    fn find(&self, key: &CellKey) -> Option<(usize, usize)> {
        let wanted = mpn_key(&key.mpn);
        self.parts.iter().enumerate().find_map(|(p, part)| {
            if mpn_key(&part.mpn) != wanted {
                return None;
            }
            let o = part.offers.iter().position(|offer| {
                offer.distributor == key.distributor && !offer.breaks.is_empty()
            })?;
            Some((p, o))
        })
    }
}

/// What the picked cells hold, by (normalised MPN, distributor): the sum of
/// the needs of every line that picked it (item 16).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Claims(BTreeMap<(String, String), u32>);

impl Claims {
    fn key(mpn: &str, distributor: &str) -> (String, String) {
        (mpn_key(mpn), distributor.to_string())
    }

    fn add(&mut self, mpn: &str, distributor: &str, need: u32) {
        let slot = self.0.entry(Self::key(mpn, distributor)).or_insert(0);
        *slot = slot.saturating_add(need);
    }

    fn total(&self, mpn: &str, distributor: &str) -> u32 {
        self.0
            .get(&Self::key(mpn, distributor))
            .copied()
            .unwrap_or(0)
    }
}

/// Whether the cell holds `need` on top of what other lines claimed. `own`
/// is the line's own pick, whose claim is already in `claims`.
pub(super) fn enough_stock(
    claims: &Claims,
    part: &ApprovedPart,
    offer: &Offer,
    need: u32,
    own: Option<&CellKey>,
) -> bool {
    let is_own = own.is_some_and(|key| {
        key.distributor == offer.distributor && mpn_key(&key.mpn) == mpn_key(&part.mpn)
    });
    let claimed = claims.total(&part.mpn, &offer.distributor);
    let others = if is_own {
        claimed.saturating_sub(need)
    } else {
        claimed
    };
    offer
        .stock
        .is_none_or(|stock| stock >= others.saturating_add(need))
}

/// The cell with enough stock and the lowest extended cost over `parts`
/// (ties to the earlier part, then offer); never an out-of-stock cell.
pub(super) fn cheapest_in(
    line: &LineSourcing,
    parts: std::ops::Range<usize>,
    claims: &Claims,
    own: Option<&CellKey>,
) -> Option<(usize, usize)> {
    let mut best: Option<((usize, usize), f64)> = None;
    for p in parts {
        for (o, offer) in line.parts[p].offers.iter().enumerate() {
            let Some(quote) = CellQuote::at(offer, line.need) else {
                continue;
            };
            if !enough_stock(claims, &line.parts[p], offer, line.need, own) {
                continue;
            }
            if best.is_none_or(|(_, cost)| quote.extended < cost) {
                best = Some(((p, o), quote.extended));
            }
        }
    }
    best.map(|(at, _)| at)
}

pub(super) fn cheapest(
    line: &LineSourcing,
    claims: &Claims,
    own: Option<&CellKey>,
) -> Option<(usize, usize)> {
    cheapest_in(line, 0..line.parts.len(), claims, own)
}

fn preferred_first(line: &LineSourcing, claims: &Claims) -> Option<(usize, usize)> {
    (0..line.parts.len()).find_map(|p| cheapest_in(line, p..p + 1, claims, None))
}

/// One line's chosen cell and what it says about the line.
#[derive(Debug, Clone, PartialEq)]
pub struct LinePick {
    pub id: String,
    /// `None`: no cell with enough stock (or a Fixed cell that is gone).
    pub cell: Option<CellKey>,
    pub quote: Option<CellQuote>,
    pub stock: Option<u32>,
    pub supplier_pn: Option<String>,
    pub age: Option<String>,
    /// The pick is not the preferred MPN (item 10).
    pub alternate: bool,
    /// The cell holds less than every line picking it needs together.
    pub short: bool,
    /// The preferred MPN is NRND or EOL (item 9).
    pub preferred_worn: bool,
    /// Some approved MPN has a priced offer at all.
    pub has_offers: bool,
    /// The line is Fixed on a cell whose MPN or distributor is no longer
    /// offered. The cell stays saved; the line warns (#2793).
    pub fixed_gone: bool,
}

impl LinePick {
    /// The issues the pick adds to its line, problems first.
    pub fn issues(&self) -> Vec<StudioIssue> {
        let mut issues = Vec::new();
        if self.fixed_gone {
            issues.push(StudioIssue::FixedGone);
        } else if self.cell.is_none() || self.short {
            issues.push(if self.has_offers || self.cell.is_some() {
                StudioIssue::ShortStock
            } else {
                StudioIssue::NoPrice
            });
        }
        if self.preferred_worn {
            issues.push(StudioIssue::PreferredLifecycle);
        }
        if self.alternate {
            issues.push(StudioIssue::Alternate);
        }
        issues
    }
}

/// The picks of every line and the stock they claim.
#[derive(Debug, Clone, PartialEq)]
pub struct Resolution {
    /// In the order of the lines given.
    pub picks: Vec<LinePick>,
    pub claims: Claims,
}

/// Apply each line's rule. Fixed cells claim their stock first, then the
/// other lines choose in order against what is left (item 16).
pub fn resolve_picks(lines: &[LineSourcing]) -> Resolution {
    let mut claims = Claims::default();
    let mut chosen: Vec<Option<(usize, usize)>> = vec![None; lines.len()];
    for (at, line) in lines.iter().enumerate() {
        if let PickRule::Fixed(key) = &line.rule {
            chosen[at] = line.find(key);
            claim(&mut claims, line, chosen[at]);
        }
    }
    for (at, line) in lines.iter().enumerate() {
        chosen[at] = match &line.rule {
            PickRule::Fixed(_) => continue,
            PickRule::PreferredFirst => preferred_first(line, &claims),
            PickRule::CheapestInStock => cheapest(line, &claims, None),
        };
        claim(&mut claims, line, chosen[at]);
    }
    let picks = lines
        .iter()
        .zip(&chosen)
        .map(|(line, at)| line_pick(line, *at, &claims))
        .collect();
    Resolution { picks, claims }
}

fn claim(claims: &mut Claims, line: &LineSourcing, at: Option<(usize, usize)>) {
    if let Some((p, o)) = at {
        let part = &line.parts[p];
        claims.add(&part.mpn, &part.offers[o].distributor, line.need);
    }
}

fn line_pick(line: &LineSourcing, at: Option<(usize, usize)>, claims: &Claims) -> LinePick {
    let has_offers = line
        .parts
        .iter()
        .flat_map(|part| &part.offers)
        .any(|offer| !offer.breaks.is_empty());
    let mut pick = LinePick {
        id: line.id.clone(),
        cell: None,
        quote: None,
        stock: None,
        supplier_pn: None,
        age: None,
        alternate: false,
        short: false,
        preferred_worn: line.preferred_is_worn(),
        has_offers,
        fixed_gone: at.is_none() && matches!(line.rule, PickRule::Fixed(_)),
    };
    if let Some((p, o)) = at {
        let (part, offer) = (&line.parts[p], &line.parts[p].offers[o]);
        let key = line.cell(p, o);
        pick.quote = CellQuote::at(offer, line.need);
        pick.stock = offer.stock;
        pick.supplier_pn = offer.supplier_pn.clone();
        pick.age = Some(offer.age.clone());
        pick.alternate = p > 0;
        pick.short = !enough_stock(claims, part, offer, line.need, Some(&key));
        pick.cell = Some(key);
    }
    pick
}

/// One line's new cell from [`pick_cheapest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkPick {
    pub id: String,
    pub cell: CellKey,
}

/// "Pick cheapest in stock" for the ticked lines (item 6): the cell each
/// ticked line would choose under [`PickRule::CheapestInStock`], with the
/// unticked lines keeping their own rules and claims. A ticked line with no
/// cell in stock is left out, so the app can apply the result as one undo
/// step and the rest stays as it was.
pub fn pick_cheapest(lines: &[LineSourcing], ticked: &BTreeSet<String>) -> Vec<BulkPick> {
    let asked: Vec<LineSourcing> = lines
        .iter()
        .map(|line| {
            let mut line = line.clone();
            if ticked.contains(&line.id) {
                line.rule = PickRule::CheapestInStock;
            }
            line
        })
        .collect();
    resolve_picks(&asked)
        .picks
        .into_iter()
        .filter(|pick| ticked.contains(&pick.id))
        .filter_map(|pick| {
            Some(BulkPick {
                id: pick.id,
                cell: pick.cell?,
            })
        })
        .collect()
}

impl StudioModel {
    /// Write each pick into its line: supplier, part number, price, buy
    /// quantity, stock, age and the pick's issues (replacing the issues of
    /// the first quote), then the stats. A line with no pick loses its
    /// price; a line without a matching pick is left alone.
    pub fn apply_picks(&mut self, picks: &[LinePick]) {
        for pick in picks {
            let Some(line) = self.lines.iter_mut().find(|line| line.id == pick.id) else {
                continue;
            };
            line.supplier = pick.cell.as_ref().map(|cell| cell.distributor.clone());
            line.supplier_pn = pick.supplier_pn.clone();
            line.unit_price = pick.quote.as_ref().map(|q| q.unit_price);
            line.line_total = pick.quote.as_ref().map(|q| q.extended);
            line.buy_qty = pick.quote.as_ref().map(|q| q.order_qty);
            line.stock = pick.stock;
            line.price_age = pick.age.clone();
            line.issues.retain(|issue| {
                !matches!(
                    issue,
                    StudioIssue::NoPrice
                        | StudioIssue::ShortStock
                        | StudioIssue::Alternate
                        | StudioIssue::PreferredLifecycle
                        | StudioIssue::FixedGone
                )
            });
            if !line.dnp {
                line.issues.extend(pick.issues());
            }
        }
        let total = round_cents(self.lines.iter().filter_map(|l| l.line_total).sum());
        self.stats.total = Some(total);
        self.stats.per_board = Some(round_cents(total / f64::from(self.build_quantity.max(1))));
    }
}

#[cfg(test)]
mod tests;
