//! The ids a `.snxbom` names the table's columns by (`designators`, `mpn`,
//! `supplier:Mouser`): the file's own words, apart from the catalog's.

use signex_output::bom::studio::StudioColumn;

/// The prefix of a supplier's group.
const SUPPLIER_PREFIX: &str = "supplier:";

/// The id `column` is written under.
pub(super) fn column_id(column: &StudioColumn) -> String {
    let fixed = match column {
        StudioColumn::Index => "index",
        StudioColumn::Value => "value",
        StudioColumn::Designators => "designators",
        StudioColumn::Qty => "qty",
        StudioColumn::Footprint => "footprint",
        StudioColumn::Mpn => "mpn",
        StudioColumn::Manufacturer => "manufacturer",
        StudioColumn::Description => "description",
        StudioColumn::Supplier => "supplier",
        StudioColumn::SupplierPn => "supplier_pn",
        StudioColumn::UnitPrice => "unit_price",
        StudioColumn::LineTotal => "line_total",
        StudioColumn::Stock => "stock",
        StudioColumn::BuyQty => "buy_qty",
        StudioColumn::PriceAge => "price_age",
        StudioColumn::Status => "status",
        StudioColumn::PerSupplier(name) => return format!("{SUPPLIER_PREFIX}{name}"),
    };
    fixed.to_string()
}

/// The column an id names; `None` for one this build does not know.
pub(super) fn column_of(id: &str) -> Option<StudioColumn> {
    if let Some(name) = id.strip_prefix(SUPPLIER_PREFIX) {
        return Some(StudioColumn::PerSupplier(name.to_string()));
    }
    Some(match id {
        "index" => StudioColumn::Index,
        "value" => StudioColumn::Value,
        "designators" => StudioColumn::Designators,
        "qty" => StudioColumn::Qty,
        "footprint" => StudioColumn::Footprint,
        "mpn" => StudioColumn::Mpn,
        "manufacturer" => StudioColumn::Manufacturer,
        "description" => StudioColumn::Description,
        "supplier" => StudioColumn::Supplier,
        "supplier_pn" => StudioColumn::SupplierPn,
        "unit_price" => StudioColumn::UnitPrice,
        "line_total" => StudioColumn::LineTotal,
        "stock" => StudioColumn::Stock,
        "buy_qty" => StudioColumn::BuyQty,
        "price_age" => StudioColumn::PriceAge,
        "status" => StudioColumn::Status,
        _ => return None,
    })
}
