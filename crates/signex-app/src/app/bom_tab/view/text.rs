//! The words and figures of the BOM Studio tab: which catalog message names
//! a column, a group, an issue or a chip, and how a price, a count and a
//! time are written. Pure; the views draw what these return.

use chrono::{DateTime, TimeZone};
use signex_i18n::{MessageId, ids};
use signex_output::bom::studio::{StudioColumn, StudioColumnGroup, StudioFilter, StudioIssue};

/// The message that names `column`; `None` for a supplier's group, which
/// takes the supplier's own name.
pub(in crate::app::bom_tab) fn column_label(column: &StudioColumn) -> Option<MessageId> {
    Some(match column {
        StudioColumn::Index => ids::BOM_STUDIO_COL_INDEX,
        StudioColumn::Value => ids::BOM_STUDIO_COL_VALUE,
        StudioColumn::Designators => ids::BOM_STUDIO_COL_DESIGNATORS,
        StudioColumn::Qty => ids::BOM_STUDIO_COL_QTY,
        StudioColumn::Footprint => ids::BOM_STUDIO_COL_FOOTPRINT,
        StudioColumn::Mpn => ids::BOM_STUDIO_COL_MPN,
        StudioColumn::Manufacturer => ids::BOM_STUDIO_COL_MANUFACTURER,
        StudioColumn::Description => ids::BOM_STUDIO_COL_DESCRIPTION,
        StudioColumn::Supplier => ids::BOM_STUDIO_COL_SUPPLIER,
        StudioColumn::SupplierPn => ids::BOM_STUDIO_COL_SUPPLIER_PN,
        StudioColumn::UnitPrice => ids::BOM_STUDIO_COL_UNIT_PRICE,
        StudioColumn::LineTotal => ids::BOM_STUDIO_COL_LINE_TOTAL,
        StudioColumn::Stock => ids::BOM_STUDIO_COL_STOCK,
        StudioColumn::BuyQty => ids::BOM_STUDIO_COL_BUY_QTY,
        StudioColumn::PriceAge => ids::BOM_STUDIO_COL_PRICE_AGE,
        StudioColumn::Status => ids::BOM_STUDIO_COL_STATUS,
        StudioColumn::PerSupplier(_) => return None,
    })
}

/// Whether `column`'s heading carries the currency (the two price columns).
pub(in crate::app::bom_tab) fn is_priced(column: &StudioColumn) -> bool {
    matches!(column, StudioColumn::UnitPrice | StudioColumn::LineTotal)
}

pub(in crate::app::bom_tab) fn group_label(group: StudioColumnGroup) -> MessageId {
    match group {
        StudioColumnGroup::Part => ids::BOM_STUDIO_GROUP_PART,
        StudioColumnGroup::Sourcing => ids::BOM_STUDIO_GROUP_SOURCING,
        StudioColumnGroup::PerSupplier => ids::BOM_STUDIO_GROUP_PER_SUPPLIER,
        StudioColumnGroup::Status => ids::BOM_STUDIO_GROUP_STATUS,
    }
}

pub(in crate::app::bom_tab) fn issue_label(issue: StudioIssue) -> MessageId {
    match issue {
        StudioIssue::NoMpn => ids::BOM_STUDIO_ISSUE_NO_MPN,
        StudioIssue::NoFootprint => ids::BOM_STUDIO_ISSUE_NO_FOOTPRINT,
        StudioIssue::NoPrice => ids::BOM_STUDIO_ISSUE_NO_PRICE,
        StudioIssue::ShortStock => ids::BOM_STUDIO_ISSUE_SHORT_STOCK,
        StudioIssue::Alternate => ids::BOM_STUDIO_ISSUE_ALTERNATE,
        StudioIssue::PreferredLifecycle => ids::BOM_STUDIO_ISSUE_PREFERRED_LIFECYCLE,
        StudioIssue::FixedGone => ids::BOM_STUDIO_ISSUE_FIXED_GONE,
    }
}

pub(in crate::app::bom_tab) fn filter_label(filter: StudioFilter) -> MessageId {
    match filter {
        StudioFilter::All => ids::BOM_STUDIO_CHIP_ALL,
        StudioFilter::Issues => ids::BOM_STUDIO_CHIP_ISSUES,
        StudioFilter::NoPrice => ids::BOM_STUDIO_CHIP_NO_PRICE,
        StudioFilter::Dnp => ids::BOM_STUDIO_CHIP_DNP,
    }
}

/// The sign a currency is written with; its code when it has no sign here.
pub(in crate::app::bom_tab) fn currency_symbol(code: &str) -> String {
    let code = code.trim();
    let is = |name: &str| code.eq_ignore_ascii_case(name);
    if is("EUR") {
        "€".to_string()
    } else if is("USD") {
        "$".to_string()
    } else if is("GBP") {
        "£".to_string()
    } else if is("JPY") {
        "¥".to_string()
    } else {
        code.to_string()
    }
}

/// "EUR €": a currency as the select lists it (the cache's codes are upper
/// case); the code alone when it has no sign.
pub(in crate::app::bom_tab) fn currency_option(code: &str) -> String {
    let (code, symbol) = (code.trim(), currency_symbol(code));
    if symbol == code {
        symbol
    } else {
        format!("{code} {symbol}")
    }
}

/// "4.86 €": `amount` to `decimals` places with the currency's sign.
pub(in crate::app::bom_tab) fn money(
    amount: f64,
    decimals: usize,
    currency: Option<&str>,
) -> String {
    match currency {
        Some(code) => format!("{amount:.decimals$} {}", currency_symbol(code)),
        None => format!("{amount:.decimals$}"),
    }
}

/// "41 200": a count with a space between thousands.
pub(in crate::app::bom_tab) fn grouped(count: u32) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(digit);
    }
    out
}

/// "09:12" and "2026-11-18 09:12": the time prices were cached, for the top
/// bar and the footer.
pub(in crate::app::bom_tab) fn stamps<Tz: TimeZone>(at: &DateTime<Tz>) -> (String, String)
where
    Tz::Offset: std::fmt::Display,
{
    (
        at.format("%H:%M").to_string(),
        at.format("%Y-%m-%d %H:%M").to_string(),
    )
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;

    #[test]
    fn a_price_is_written_with_its_sign() {
        assert_eq!(money(4.86, 2, Some("EUR")), "4.86 €");
        assert_eq!(money(486.0, 2, Some("eur")), "486.00 €");
        assert_eq!(money(0.084, 3, Some("USD")), "0.084 $");
        assert_eq!(money(1.5, 2, Some("CHF")), "1.50 CHF");
        assert_eq!(money(1.5, 2, None), "1.50");
    }

    #[test]
    fn the_currency_select_names_code_and_sign() {
        assert_eq!(currency_option("EUR"), "EUR €");
        assert_eq!(currency_option("GBP"), "GBP £");
        assert_eq!(currency_option("CHF"), "CHF");
    }

    #[test]
    fn a_count_has_a_space_between_thousands() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(41_200), "41 200");
        assert_eq!(grouped(1_900_000), "1 900 000");
    }

    #[test]
    fn the_cache_time_is_a_clock_and_a_date_with_it() {
        let at = Utc
            .with_ymd_and_hms(2026, 11, 18, 9, 12, 0)
            .single()
            .expect("a real time");
        let (clock, whole) = stamps(&at);
        assert_eq!(clock, "09:12");
        assert_eq!(whole, "2026-11-18 09:12");
    }

    #[test]
    fn every_column_but_a_suppliers_group_has_a_name_in_the_catalog() {
        for column in StudioColumn::catalog(&["Mouser"]) {
            assert_eq!(
                column_label(&column).is_none(),
                matches!(column, StudioColumn::PerSupplier(_)),
                "{column:?}"
            );
        }
    }
}
