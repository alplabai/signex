//! The `bom_lib` fixture project (`tests/fixtures/README.md`) over an
//! in-memory file system, with its library `Conformance` answered from memory:
//! a released part with a cached price, a draft with none, and a part in
//! review.

use std::collections::{BTreeMap, HashMap};

use chrono::Utc;
use signex_library::bom_books::LibraryRows;
use signex_library::distributor::PriceBreak;
use signex_library::{
    CachedPricing, ComponentClass, ComponentRow, DistributorListing, InternalPn, LifecycleState,
    ManufacturerPart, PrimitiveRef, RowPricing,
};
use uuid::Uuid;

use crate::testing::MemoryFiles;

pub(crate) const LIBRARY: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0001);
pub(crate) const RESISTOR: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0011);
pub(crate) const NAND: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0012);
pub(crate) const ROW_10K: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0041);
pub(crate) const ROW_1K: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0042);
pub(crate) const ROW_NAND: Uuid = Uuid::from_u128(0x0194_0000_0000_7000_8000_0000_0000_0043);

/// Where the project declares its library, resolved against `/work/p/`.
pub(crate) const LIBRARY_FILE: &str = "/work/p/libs/Conformance/Conformance.snxlib";

/// 2026-01-06 10:00:00 UTC: three days after the cached price was fetched.
pub(crate) const THREE_DAYS_AFTER_FETCH: i64 = 1_767_693_600;

fn row(row_id: Uuid, mpn: &str, state: LifecycleState, listing: &str) -> ComponentRow {
    let now = Utc::now();
    ComponentRow {
        row_id,
        internal_pn: InternalPn::new("PN"),
        class: ComponentClass::new("resistor"),
        datasheet: Default::default(),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state,
        symbol_ref: PrimitiveRef::new(LIBRARY, RESISTOR),
        alternate_symbols: Vec::new(),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Example Corp", mpn),
        alternates: Vec::new(),
        supply: vec![DistributorListing::new("ExampleDistributor", listing)],
        parameters: Default::default(),
        plm: Default::default(),
        version: "1.0.0".into(),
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

/// The rows of the fixture library `Conformance`.
pub(crate) fn conformance() -> LibraryRows {
    let fetched = chrono::DateTime::parse_from_rfc3339("2026-01-03T10:00:00Z")
        .expect("a date")
        .with_timezone(&Utc);
    let price = RowPricing::from([(
        "ExampleDistributor".to_string(),
        BTreeMap::from([(
            "ED-123".to_string(),
            CachedPricing {
                sku: "ED-123".into(),
                currency: "EUR".into(),
                stock: Some(5000),
                breaks: vec![
                    PriceBreak {
                        qty: 1,
                        unit_price: 0.1,
                    },
                    PriceBreak {
                        qty: 100,
                        unit_price: 0.02,
                    },
                ],
                fetched_at: fetched,
            },
        )]),
    )]);
    LibraryRows {
        library_id: LIBRARY,
        name: "Conformance".into(),
        tables: HashMap::from([
            (
                "resistors".to_string(),
                vec![
                    row(ROW_10K, "EX-R0603-10K", LifecycleState::Released, "ED-123"),
                    row(ROW_1K, "EX-R0805-1K", LifecycleState::Draft, "ED-456"),
                ],
            ),
            (
                "logic".to_string(),
                vec![row(
                    ROW_NAND,
                    "EX-74-00",
                    LifecycleState::InReview,
                    "ED-789",
                )],
            ),
        ]),
        pricing: HashMap::from([(ROW_10K, price)]),
        symbol_names: HashMap::from([
            (RESISTOR, "Conformance/Resistor".to_string()),
            (NAND, "Conformance/Dual NAND".to_string()),
        ]),
        problems: Vec::new(),
    }
}

/// The `lib_id` of a placed symbol of `symbol` in the fixture library.
pub(crate) fn lib_id(symbol: Uuid) -> String {
    format!("{LIBRARY}:{symbol}")
}

/// The project at `/work/p/` with no library answered yet, the clock three
/// days after the price was fetched.
pub(crate) fn bom_lib_files() -> MemoryFiles {
    MemoryFiles::new()
        .at(THREE_DAYS_AFTER_FETCH)
        .with(
            "/work/p/bom_lib.snxprj",
            include_bytes!("../../tests/fixtures/bom_lib/bom_lib.snxprj"),
        )
        .with(
            "/work/p/main.snxsch",
            include_bytes!("../../tests/fixtures/bom_lib/main.snxsch"),
        )
}
