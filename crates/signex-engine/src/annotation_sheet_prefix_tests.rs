//! #3458: under the sheet prefix scheme each unit's designators carry its
//! sheet's prefix (`PWR_R1`) and number on per prefix. Under every other
//! scheme a `X_Y` designator keeps trunk's meaning (Caner, 2026-12-02).

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use signex_types::designator::{
    NumberBlocks, NumberingScheme, SheetPrefixes, seed_counted_prefixes,
};
use signex_types::schematic::{AnnotateOrder, Point, ProjectParts, Symbol};

use crate::Engine;
use crate::annotation::AnnotateScope;
use crate::command::AnnotateMode;
use crate::test_support::test_sheet;

fn part(reference: &str, lib_id: &str, x: f64) -> Symbol {
    Symbol {
        uuid: Uuid::now_v7(),
        lib_id: lib_id.to_string(),
        reference: reference.to_string(),
        unit: 1,
        position: Point::new(x, 0.0),
        ..Default::default()
    }
}

fn resistor(reference: &str, x: f64) -> Symbol {
    part(reference, "Device:R", x)
}

fn engine_with(symbols: Vec<Symbol>) -> Engine {
    let mut sheet = test_sheet();
    sheet.symbols = symbols;
    Engine::new(sheet).unwrap()
}

fn refs(engine: &Engine) -> Vec<String> {
    engine
        .document()
        .symbols
        .iter()
        .map(|s| s.reference.clone())
        .collect()
}

/// The sheet prefix scheme with `units` (one per engine) and `stored`.
fn scheme(units: &[&str], stored: &[&str]) -> SheetPrefixes {
    SheetPrefixes::new(stored.iter().map(|p| (*p).to_owned()))
        .with_units(units.iter().map(|p| (*p).to_owned()).collect())
}

/// A pass over `engines` (one unit each, in order) with `prefixes` (`None`:
/// another scheme) and, when given, page `blocks`; the counter is seeded as
/// the app seeds it.
fn annotate(
    mode: AnnotateMode,
    engines: &mut [Engine],
    prefixes: Option<&SheetPrefixes>,
    blocks: Option<&NumberBlocks>,
) {
    let locked = HashSet::new();
    let sheets: Vec<Vec<Symbol>> = engines
        .iter()
        .map(|e| e.document().symbols.clone())
        .collect();
    let slices: Vec<&[Symbol]> = sheets.iter().map(Vec::as_slice).collect();
    let parts = ProjectParts::new(&slices, &locked, AnnotateOrder::default());
    let resets = !matches!(mode, AnnotateMode::Incremental);
    let mut seed = if resets {
        HashMap::new()
    } else {
        seed_counted_prefixes(
            sheets.iter().flatten().map(|s| s.reference.as_str()),
            prefixes,
        )
    };
    let mut assigned = HashMap::new();
    for (sheet, engine) in engines.iter_mut().enumerate() {
        let scope = AnnotateScope {
            parts: &parts,
            sheet,
            locked: &locked,
            undo_group: None,
            reprefix: None,
            placements: &[],
            blocks,
            sheet_prefixes: prefixes,
        };
        engine
            .annotate_in_project(mode, &mut seed, scope, &mut assigned)
            .unwrap();
    }
}

fn page_hundreds(pages: usize) -> NumberBlocks {
    let pages: Vec<Option<usize>> = (1..=pages).map(Some).collect();
    NumberBlocks::new(NumberingScheme::PageHundreds, &pages, [])
        .unwrap()
        .unwrap()
}

#[test]
fn each_sheet_numbers_under_its_own_prefix() {
    let mut engines = vec![
        engine_with(vec![
            resistor("R?", 0.0),
            resistor("R?", 10.0),
            part("C?", "Device:C", 20.0),
        ]),
        engine_with(vec![resistor("R?", 0.0)]),
        engine_with(vec![resistor("R?", 0.0)]),
    ];
    let prefixes = scheme(&["PWR", "MCU", ""], &["PWR", "MCU"]);
    annotate(
        AnnotateMode::Incremental,
        &mut engines,
        Some(&prefixes),
        None,
    );
    assert_eq!(refs(&engines[0]), ["PWR_R1", "PWR_R2", "PWR_C1"]);
    assert_eq!(refs(&engines[1]), ["MCU_R1"]);
    // A sheet with no prefix numbers on the project's own counter.
    assert_eq!(refs(&engines[2]), ["R1"]);
}

/// Incremental keeps what is numbered and goes past the highest number of
/// the same prefix, on any sheet; two sheets with one prefix share it.
#[test]
fn a_prefix_numbers_on_past_what_it_holds_anywhere() {
    let mut engines = vec![
        engine_with(vec![resistor("PWR_R4", 0.0), resistor("R?", 10.0)]),
        engine_with(vec![resistor("PWR_R7", 0.0), resistor("R?", 10.0)]),
    ];
    let prefixes = scheme(&["PWR", "PWR"], &["PWR"]);
    annotate(
        AnnotateMode::Incremental,
        &mut engines,
        Some(&prefixes),
        None,
    );
    assert_eq!(refs(&engines[0]), ["PWR_R4", "PWR_R8"]);
    assert_eq!(refs(&engines[1]), ["PWR_R7", "PWR_R9"]);
}

/// Under the scheme a reset drops a stored sheet prefix with the number, so
/// a renumber gives the prefix the sheet has now, or none.
#[test]
fn a_reset_drops_a_stored_sheet_prefix_with_the_number() {
    let mut engines = vec![engine_with(vec![
        resistor("PWR_R5", 0.0),
        resistor("PWR_R9", 10.0),
    ])];
    let prefixes = scheme(&["PWR"], &["PWR"]);
    annotate(AnnotateMode::ResetOnly, &mut engines, Some(&prefixes), None);
    assert_eq!(refs(&engines[0]), ["R?", "R?"]);

    let mut engines = vec![engine_with(vec![resistor("PWR_R5", 0.0)])];
    let prefixes = scheme(&["POW"], &["POW", "PWR"]);
    annotate(
        AnnotateMode::ResetAndRenumber,
        &mut engines,
        Some(&prefixes),
        None,
    );
    assert_eq!(refs(&engines[0]), ["POW_R1"]);
}

/// Under the scheme a head that is not a stored prefix is class letters,
/// as before (`LED_D?` is an `LED` part).
#[test]
fn a_head_that_is_not_a_stored_prefix_is_not_a_sheet_prefix() {
    let mut engines = vec![engine_with(vec![resistor("LED_D5", 0.0)])];
    let prefixes = scheme(&["PWR"], &["PWR"]);
    annotate(AnnotateMode::ResetOnly, &mut engines, Some(&prefixes), None);
    assert_eq!(refs(&engines[0]), ["LED?"]);
}

/// Caner (2026-12-02): outside the scheme, trunk's behaviour exactly, under
/// Continuous and under a page scheme: `PWR_R5` resets to `PWR?`, `LED_D?`
/// numbers `LED1`, `R_TOP` resets to `R?` and renumbers as `R`.
#[test]
fn outside_the_scheme_an_underscored_designator_keeps_trunk_behaviour() {
    let mut engines = vec![engine_with(vec![resistor("PWR_R5", 0.0)])];
    annotate(AnnotateMode::ResetOnly, &mut engines, None, None);
    assert_eq!(refs(&engines[0]), ["PWR?"]);

    let mut engines = vec![engine_with(vec![part("LED_D?", "Device:LED", 0.0)])];
    annotate(AnnotateMode::Incremental, &mut engines, None, None);
    assert_eq!(refs(&engines[0]), ["LED1"]);

    let mut engines = vec![engine_with(vec![resistor("R_TOP", 0.0)])];
    annotate(AnnotateMode::ResetAndRenumber, &mut engines, None, None);
    assert_eq!(refs(&engines[0]), ["R1"]);

    let blocks = page_hundreds(1);
    let mut engines = vec![engine_with(vec![
        part("LED_D?", "Device:LED", 0.0),
        resistor("R_TOP", 10.0),
    ])];
    annotate(
        AnnotateMode::ResetAndRenumber,
        &mut engines,
        None,
        Some(&blocks),
    );
    assert_eq!(refs(&engines[0]), ["LED101", "R101"]);
}

/// A page block numbers the class letters.
#[test]
fn a_page_block_numbers_the_class_letters() {
    let mut engines = vec![engine_with(vec![resistor("PWR_R?", 0.0)])];
    let blocks = page_hundreds(1);
    let prefixes = scheme(&["PWR"], &["PWR"]);
    annotate(
        AnnotateMode::Incremental,
        &mut engines,
        Some(&prefixes),
        Some(&blocks),
    );
    assert_eq!(refs(&engines[0]), ["R101"]);
}

/// A second section (`U1_2`) is not a sheet prefix: it resets as before.
#[test]
fn a_second_section_is_not_a_sheet_prefix() {
    let mut engines = vec![engine_with(vec![part("U1_2", "Amp:A", 0.0)])];
    let prefixes = scheme(&["PWR"], &["PWR"]);
    annotate(AnnotateMode::ResetOnly, &mut engines, Some(&prefixes), None);
    assert_eq!(refs(&engines[0]), ["U?"]);
}
