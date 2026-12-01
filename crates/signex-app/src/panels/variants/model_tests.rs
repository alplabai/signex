//! #3153: the Variants panel's facts follow the project's active variant:
//! the variants with the active one marked, its fitted count, its changes
//! against Base and its cost against Base's.

use std::collections::BTreeMap;

use signex_output::bom::{PriceBook, PriceQuote, mpn_key};
use signex_output::{VariantMatrix, VariantRow};
use signex_types::project::{MPN_PARAMETER, VALUE_PARAMETER, VariantPart, VariantSettings};

use super::{CostLine, PartChange, VariantCost, VariantsSource, facts};
use crate::app::ProjectId;

fn part(designator: &str, mpn: &str, fitted: [bool; 3]) -> VariantRow {
    VariantRow {
        designator: designator.into(),
        link: None,
        value: "10k".into(),
        source_value: "10k".into(),
        footprint: "R_0603".into(),
        fitted: fitted.to_vec(),
        parameters: vec![("MPN".to_string(), mpn.to_string())],
        overridden: vec![false; 3],
        channel: None,
        library_row: None,
    }
}

/// Base fits R1, R2, R3 and U1; Lite leaves R2 out; Pro fits all.
fn matrix() -> VariantMatrix {
    VariantMatrix {
        variants: vec!["Lite".into(), "Pro".into()],
        rows: vec![
            part("R1", "A", [true, true, true]),
            part("R2", "A", [true, false, true]),
            part("R3", "A", [true, true, true]),
            part("U1", "U", [true, true, true]),
        ],
    }
}

/// Lite gives R1 the value 47k and U1 the alternate part V.
fn settings() -> VariantSettings {
    let own = |designator: &str, name: &str, value: &str| VariantPart {
        variant: "Lite".into(),
        designator: designator.into(),
        parameters: BTreeMap::from([(name.to_string(), value.to_string())]),
        ..VariantPart::default()
    };
    VariantSettings {
        parts: vec![
            own("R1", VALUE_PARAMETER, "47k"),
            own("U1", MPN_PARAMETER, "V"),
        ],
        ..VariantSettings::default()
    }
}

fn eur(price: f64) -> Vec<PriceQuote> {
    vec![PriceQuote {
        distributor: "DigiKey".into(),
        currency: "EUR".into(),
        stock: None,
        breaks: vec![(1, price)],
        age: String::new(),
    }]
}

fn book() -> PriceBook {
    let mut book = PriceBook::default();
    book.by_mpn.insert(mpn_key("A"), eur(0.10));
    book.by_mpn.insert(mpn_key("U"), eur(2.00));
    book.by_mpn.insert(mpn_key("V"), eur(1.00));
    book
}

fn definitions() -> Vec<String> {
    vec!["Lite".into(), "Pro".into()]
}

#[test]
fn the_active_variant_is_marked_with_its_counts_and_changes() {
    let (definitions, settings, matrix, book) = (definitions(), settings(), matrix(), book());
    let facts = facts(&VariantsSource {
        project_id: ProjectId::test_id(59),
        definitions: &definitions,
        active: Some("lite"),
        default: Some("Pro"),
        settings: &settings,
        matrix: Some(&matrix),
        read_failed: false,
        book: &book,
        boards: 1,
    });
    assert_eq!(facts.active, 1);
    let names: Vec<Option<&str>> = facts.variants.iter().map(|v| v.name.as_deref()).collect();
    assert_eq!(names, [None, Some("Lite"), Some("Pro")]);
    let defaults: Vec<bool> = facts.variants.iter().map(|v| v.is_default).collect();
    assert_eq!(defaults, [false, false, true]);
    assert_eq!(facts.total, Some(4));
    assert_eq!(facts.variants[1].fitted, Some(3));
    assert_eq!(facts.variants[1].changes, Some(3));
    assert_eq!(facts.variants[2].changes, Some(0));
    let changes: Vec<(&str, &PartChange)> = facts
        .changes
        .iter()
        .map(|c| (c.part.designator.as_str(), &c.change))
        .collect();
    assert_eq!(
        changes,
        [
            (
                "R1",
                &PartChange::Value {
                    from: "10k".into(),
                    to: "47k".into()
                }
            ),
            ("R2", &PartChange::NotFitted),
            ("U1", &PartChange::Alternate("V".into())),
        ]
    );
    // Lite: R1 and R3 at 0.10 and U1's alternate at 1.00; Base: 3 × 0.10 + 2.00.
    let Some(CostLine {
        cost: VariantCost::Priced { per_board, .. },
        vs_base: Some(vs_base),
    }) = facts.cost
    else {
        panic!("a known cost against Base: {:?}", facts.cost);
    };
    assert!((per_board - 1.20).abs() < 1e-9, "{per_board}");
    assert!((vs_base + 1.10).abs() < 1e-9, "{vs_base}");
}

#[test]
fn base_active_has_no_changes_and_no_difference_from_itself() {
    let (definitions, settings, matrix, book) = (definitions(), settings(), matrix(), book());
    let facts = facts(&VariantsSource {
        project_id: ProjectId::test_id(59),
        definitions: &definitions,
        active: Some("Base"),
        default: None,
        settings: &settings,
        matrix: Some(&matrix),
        read_failed: false,
        book: &book,
        boards: 1,
    });
    assert_eq!(facts.active, 0);
    assert!(facts.variants[0].is_default);
    assert!(facts.changes.is_empty());
    assert_eq!(facts.cost.as_ref().and_then(|line| line.vs_base), None);
}

/// Before the parts are read the panel lists the variants without counts.
#[test]
fn before_the_read_the_variants_have_no_counts() {
    let (definitions, settings, book) = (definitions(), settings(), book());
    let facts = facts(&VariantsSource {
        project_id: ProjectId::test_id(59),
        definitions: &definitions,
        active: Some("Gone"),
        default: None,
        settings: &settings,
        matrix: None,
        read_failed: false,
        book: &book,
        boards: 1,
    });
    // An active name the project does not define is Base.
    assert_eq!(facts.active, 0);
    assert_eq!(facts.total, None);
    assert_eq!(facts.cost, None);
    assert!(facts.variants.iter().all(|v| v.fitted.is_none()));
}
