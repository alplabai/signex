//! The Compare suppliers columns (#2793, mockup #113): per distributor,
//! the stock, "€ @ qty" and supplier PN of the cell shown for a line, with
//! the cheapest in-stock cell flagged. Pure data; the table only draws it.

use super::pick::{CellKey, CellQuote, Claims, LinePick, LineSourcing, cheapest, enough_stock};

/// One supplier's group of columns for one line.
#[derive(Debug, Clone, PartialEq)]
pub struct CompareCell {
    pub distributor: String,
    /// The MPN the cell shows: the line's pick when this supplier is the
    /// pick, else this supplier's cheapest in-stock MPN.
    pub mpn: String,
    pub stock: Option<u32>,
    /// Less in stock than the line needs (with other lines' claims): shown
    /// flagged, and never the cheapest.
    pub out_of_stock: bool,
    /// "0.084 € @100+".
    pub price_text: String,
    pub supplier_pn: Option<String>,
    /// The line's cheapest in-stock cell (green).
    pub cheapest: bool,
    /// The line's current pick.
    pub chosen: bool,
    need: u32,
}

impl CompareCell {
    /// "41200 in stock", or "100 < 204" when short.
    pub fn stock_text(&self) -> String {
        match (self.stock, self.out_of_stock) {
            (Some(stock), true) => format!("{stock} < {}", self.need),
            (Some(stock), false) => format!("{stock} in stock"),
            (None, _) => "stock unknown".to_string(),
        }
    }
}

/// The cells of `line` for each of `distributors`, in that order; `None` is
/// a supplier that carries none of the line's MPNs. A supplier that holds
/// the line's pick shows it; any other shows its cheapest in-stock cell,
/// else its cheapest cell flagged out of stock. `claims` is the
/// resolution's, so stock shared with other lines counts.
pub fn compare_cells(
    line: &LineSourcing,
    pick: &LinePick,
    claims: &Claims,
    distributors: &[String],
    currency: &str,
) -> Vec<Option<CompareCell>> {
    let best = cheapest(line, claims, pick.cell.as_ref());
    distributors
        .iter()
        .map(|distributor| {
            let at = shown_cell(line, pick.cell.as_ref(), claims, distributor)?;
            let (part, offer) = (&line.parts[at.0], &line.parts[at.0].offers[at.1]);
            let quote = CellQuote::at(offer, line.need)?;
            let key = line.cell(at.0, at.1);
            Some(CompareCell {
                distributor: distributor.clone(),
                mpn: part.mpn.clone(),
                stock: offer.stock,
                out_of_stock: !enough_stock(claims, part, offer, line.need, pick.cell.as_ref()),
                price_text: quote.price_text(currency),
                supplier_pn: offer.supplier_pn.clone(),
                cheapest: best == Some(at),
                chosen: pick.cell.as_ref() == Some(&key),
                need: line.need,
            })
        })
        .collect()
}

/// The (part, offer) a supplier's group shows.
fn shown_cell(
    line: &LineSourcing,
    own: Option<&CellKey>,
    claims: &Claims,
    distributor: &str,
) -> Option<(usize, usize)> {
    if let Some(key) = own.filter(|key| key.distributor == distributor) {
        let at = (0..line.parts.len()).find_map(|p| {
            let o = line.parts[p]
                .offers
                .iter()
                .position(|offer| offer.distributor == distributor)?;
            (line.cell(p, o) == *key).then_some((p, o))
        });
        if at.is_some() {
            return at;
        }
    }
    let mut in_stock: Option<((usize, usize), f64)> = None;
    let mut any: Option<((usize, usize), f64)> = None;
    for (p, part) in line.parts.iter().enumerate() {
        for (o, offer) in part.offers.iter().enumerate() {
            if offer.distributor != distributor {
                continue;
            }
            let Some(quote) = CellQuote::at(offer, line.need) else {
                continue;
            };
            let slot = if enough_stock(claims, part, offer, line.need, own) {
                &mut in_stock
            } else {
                &mut any
            };
            if slot.is_none_or(|(_, cost)| quote.extended < cost) {
                *slot = Some(((p, o), quote.extended));
            }
        }
    }
    in_stock.or(any).map(|(at, _)| at)
}
