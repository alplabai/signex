//! #4265: a board footprint's fit is decided in one order: its part on the
//! open sheets, else the project's own setting, else its closed sheet as
//! the parts read found it, else fitted.

use signex_types::pcb::{Footprint, Point, SymbolLink};
use signex_types::project::{VariantPart, VariantSettings};
use signex_types::schematic::{InstancePath, SchematicSheet, Symbol};
use uuid::Uuid;

use super::{FitSources, FootprintFit, PlacedFits, VariantMatrix, VariantRow};

const LITE: &str = "Lite";

/// The part symbol `reference` with the symbol id `id` and `fields`.
fn part(id: u128, reference: &str, fields: &[(&str, &str)]) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(id),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        unit: 1,
        fields: fields
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect(),
        ..Default::default()
    }
}

/// The footprint `reference`, linked to the symbol `symbol` on the root
/// sheet when there is one.
fn footprint(id: u128, reference: &str, symbol: Option<u128>) -> Footprint {
    let at = Point::new(0.0, 0.0);
    let mut footprint =
        crate::fab::tests::fixture::footprint(id, reference, at, 0.0, "F.Cu", Vec::new());
    footprint.schematic_link =
        symbol.map(|symbol| SymbolLink::new(InstancePath::root(), [Uuid::from_u128(symbol)]));
    footprint
}

/// A row of the parts read: fitted in Base and in Lite as given.
fn row(designator: &str, base: bool, lite: bool) -> VariantRow {
    VariantRow {
        designator: designator.to_string(),
        link: None,
        value: String::new(),
        source_value: String::new(),
        footprint: String::new(),
        fitted: vec![base, lite],
        parameters: Vec::new(),
        overridden: vec![false, false],
        channel: None,
        library_row: None,
    }
}

fn matrix(rows: Vec<VariantRow>) -> VariantMatrix {
    VariantMatrix {
        variants: vec![LITE.to_string()],
        rows,
    }
}

/// The project's own setting: `designator` fitted or not in Lite.
fn setting(designator: &str, fitted: bool) -> VariantPart {
    VariantPart {
        variant: LITE.into(),
        designator: designator.into(),
        fitted: Some(fitted),
        ..VariantPart::default()
    }
}

/// The fit of `footprint` from `open` (one root sheet), `settings` and the
/// parts read `closed`, in Lite.
fn fit_of(
    footprint: &Footprint,
    open: &SchematicSheet,
    settings: &VariantSettings,
    closed: &VariantMatrix,
) -> FootprintFit {
    let fits = PlacedFits::of(&[(open, InstancePath::root())], Some(LITE), settings);
    let column = closed.column(Some(LITE)).expect("Lite's column");
    let sources = FitSources {
        open: &fits,
        variant: LITE,
        settings,
        closed: Some((closed, column)),
    };
    sources.footprint(footprint)
}

/// The part on an open sheet decides, whatever the closed sheet says.
#[test]
fn the_open_sheets_decide_first() {
    let open = SchematicSheet {
        symbols: vec![part(1, "R1", &[]), part(2, "R2", &[("Fitted@Lite", "no")])],
        ..Default::default()
    };
    let none = VariantSettings::default();
    let closed = matrix(vec![row("R1", true, false), row("R2", true, true)]);

    let fitted = fit_of(&footprint(11, "R1", Some(1)), &open, &none, &closed);
    assert_eq!(
        fitted,
        FootprintFit {
            fitted: true,
            off_sheets: false
        },
        "the open sheet's fit, not the closed sheet's"
    );
    let left_out = fit_of(&footprint(12, "R2", Some(2)), &open, &none, &closed);
    assert!(!left_out.fitted, "the open sheet leaves it out");
    assert!(!left_out.off_sheets);
}

/// The open sheet decides over an opposite project setting: the sheets'
/// fits (here decided without settings) say fitted and not fitted, the
/// setting says the opposite, and the sheets win both ways.
#[test]
fn the_open_sheets_decide_over_an_opposite_setting() {
    let open = SchematicSheet {
        symbols: vec![part(1, "R1", &[]), part(2, "R2", &[("Fitted@Lite", "no")])],
        ..Default::default()
    };
    let none = VariantSettings::default();
    let fits = PlacedFits::of(&[(&open, InstancePath::root())], Some(LITE), &none);
    let opposite = VariantSettings {
        parts: vec![setting("R1", false), setting("R2", true)],
        ..VariantSettings::default()
    };
    let sources = FitSources {
        open: &fits,
        variant: LITE,
        settings: &opposite,
        closed: None,
    };
    let r1 = sources.footprint(&footprint(11, "R1", Some(1)));
    assert!(r1.fitted, "the sheet fits R1 over a setting leaving it out");
    assert!(!r1.off_sheets);
    let r2 = sources.footprint(&footprint(12, "R2", Some(2)));
    assert!(
        !r2.fitted,
        "the sheet leaves R2 out over a setting fitting it"
    );
}

/// A part on no open sheet takes the project's own setting before the
/// closed sheet.
#[test]
fn then_the_projects_variant_setting() {
    let open = SchematicSheet::default();
    let settings = VariantSettings {
        parts: vec![setting("R3", false), setting("R4", true)],
        ..VariantSettings::default()
    };
    let closed = matrix(vec![row("R3", true, true), row("R4", true, false)]);

    let r3 = fit_of(&footprint(13, "R3", None), &open, &settings, &closed);
    assert!(!r3.fitted, "the setting leaves it out over a fitted sheet");
    assert!(r3.off_sheets);
    let r4 = fit_of(&footprint(14, "R4", None), &open, &settings, &closed);
    assert!(
        r4.fitted,
        "the setting fits it over a sheet that leaves it out"
    );
}

/// With no open sheet and no setting, the closed sheet decides; with none
/// of the three, the footprint is fitted.
#[test]
fn then_the_closed_sheet_else_fitted() {
    let open = SchematicSheet::default();
    let none = VariantSettings::default();
    let closed = matrix(vec![row("R5", true, false)]);

    let r5 = fit_of(&footprint(15, "R5", None), &open, &none, &closed);
    assert_eq!(
        r5,
        FootprintFit {
            fitted: false,
            off_sheets: true
        },
        "the closed sheet leaves it out"
    );
    let r6 = fit_of(&footprint(16, "R6", None), &open, &none, &closed);
    assert_eq!(
        r6,
        FootprintFit {
            fitted: true,
            off_sheets: true
        },
        "nothing decides it: fitted"
    );
}

/// The footprints a variant leaves out, and whether any part is on no open
/// sheet; without a parts read the closed sheet decides nothing.
#[test]
fn not_fitted_collects_the_left_out_and_the_off_sheet_flag() {
    let open = SchematicSheet {
        symbols: vec![part(1, "R1", &[("Fitted@Lite", "no")])],
        ..Default::default()
    };
    let none = VariantSettings::default();
    let fits = PlacedFits::of(&[(&open, InstancePath::root())], Some(LITE), &none);
    let sources = FitSources {
        open: &fits,
        variant: LITE,
        settings: &none,
        closed: None,
    };
    let on_sheet = footprint(21, "R1", Some(1));
    let (left_out, off_sheets) = sources.not_fitted(std::slice::from_ref(&on_sheet));
    assert_eq!(left_out, [on_sheet.uuid].into_iter().collect());
    assert!(!off_sheets);

    let elsewhere = footprint(22, "R9", None);
    let (left_out, off_sheets) = sources.not_fitted(&[on_sheet.clone(), elsewhere]);
    assert_eq!(left_out, [on_sheet.uuid].into_iter().collect());
    assert!(off_sheets, "R9 is on no open sheet");
}

/// The closed sheets are needed only for a footprint that no open sheet and
/// no setting decides.
#[test]
fn only_an_undecided_footprint_needs_the_closed_sheets() {
    let open = SchematicSheet {
        symbols: vec![part(1, "R1", &[])],
        ..Default::default()
    };
    let settings = VariantSettings {
        parts: vec![setting("R2", false), setting("R3", true)],
        ..VariantSettings::default()
    };
    let fits = PlacedFits::of(&[(&open, InstancePath::root())], Some(LITE), &settings);
    let sources = FitSources {
        open: &fits,
        variant: LITE,
        settings: &settings,
        closed: None,
    };
    let on_open_sheet = footprint(31, "R1", Some(1));
    let left_out_by_setting = footprint(32, "R2", Some(2));
    let fitted_by_setting = footprint(33, "R3", None);
    let decided = [on_open_sheet, left_out_by_setting, fitted_by_setting];
    assert!(!sources.needs_closed(&decided));

    let on_closed_sheet = footprint(34, "R4", Some(4));
    assert!(sources.needs_closed(&[on_closed_sheet]));
    let mounting_hole = footprint(35, "H1", None);
    assert!(sources.needs_closed(&[mounting_hole]));
}
