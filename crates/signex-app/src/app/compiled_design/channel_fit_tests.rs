//! #2963: a channel card's fit on a sheet that is not open reads the sheet
//! as the compile read it, so a part marked DNP there is not fitted; and a
//! card names and decides every channel copy as the canvas's cross-out does.

use std::collections::BTreeMap;
use std::sync::Arc;

use signex_net::ChannelDesignators;
use signex_types::project::{ChannelNaming, VariantSettings};
use signex_types::schematic::{
    ChildSheet, FillType, InstancePath, Point, SchematicSheet, Symbol, SymbolInstance,
};
use uuid::Uuid;

use super::state::CompiledResult;
use crate::app::Signex;

const REPEAT: &str = "Repeat(CH, 1, 2)";
const SHEET_SYMBOL: u128 = 0x2963_0001;

fn part(n: u128, reference: &str, is_dnp: bool) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(0x2963_0000 + n),
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        dnp: is_dnp,
        ..Default::default()
    }
}

/// `top` places `child` as `Repeat(CH, 1, 2)`; `child` holds `symbols`.
/// Compiled with both read, as the job reads them; no sheet is open in the
/// app. Returns the app, the compile and the child's path.
fn compiled(symbols: Vec<Symbol>) -> (Signex, CompiledResult, std::path::PathBuf) {
    let dir = std::path::PathBuf::from("/w/fit-closed");
    let root = SchematicSheet {
        child_sheets: vec![ChildSheet {
            uuid: Uuid::from_u128(SHEET_SYMBOL),
            name: REPEAT.to_string(),
            filename: "child.snxsch".to_string(),
            position: Point::new(20.0, 20.0),
            size: (40.64, 43.18),
            stroke_width: 0.0,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: Vec::new(),
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        }],
        ..Default::default()
    };
    let child = SchematicSheet {
        symbols,
        ..Default::default()
    };
    let root_path = dir.join("top.snxsch");
    let child_path = dir.join("child.snxsch");
    let (mut app, _task) = Signex::new();
    let job = super::job::CompileJob {
        project: app.document_state.mint_project_id(),
        generation: 1,
        open: [(root_path.clone(), root), (child_path.clone(), child)]
            .into_iter()
            .collect(),
        pages: vec![root_path.clone()],
        root: root_path,
        fold: Default::default(),
        project_dir: dir,
        naming: Default::default(),
    };
    let compiled = job.run().result.expect("the design compiles");
    let result = CompiledResult {
        design: Arc::new(compiled.design),
        paths: compiled.paths,
        compiled_at: chrono::DateTime::<chrono::Utc>::UNIX_EPOCH,
        miniatures: Default::default(),
        channel_symbols: compiled.channel_symbols,
        stale: Default::default(),
        has_unread_sheets: false,
        unread_paths: Vec::new(),
        bare_links_missing: Vec::new(),
    };
    (app, result, child_path)
}

#[test]
fn a_closed_sheets_dnp_part_is_not_fitted_on_its_cards() {
    let (app, result, child) = compiled(vec![part(5, "R5", true)]);
    assert!(!app.document_state.engines.contains_key(&child));
    for index in [1, 2] {
        let fits = app.channel_part_fits(&result, &child, index, Some("Lite"));
        assert_eq!(fits.len(), 1, "channel {index}: {fits:?}");
        assert!(!fits[0].is_fitted, "channel {index} reads DNP as fitted");
    }
}

#[test]
fn a_closed_sheets_plain_part_stays_fitted() {
    let (app, result, child) = compiled(vec![part(5, "R5", false)]);
    let fits = app.channel_part_fits(&result, &child, 1, Some("Lite"));
    assert!(fits.iter().all(|fit| fit.is_fitted), "{fits:?}");
}

/// Two parts that share a reference and differ by their entries at the
/// repeated placement: R5 is DNP, R6 is not.
fn twins() -> Vec<Symbol> {
    let placement = InstancePath::from_chain(vec![Uuid::from_u128(SHEET_SYMBOL)]).to_string();
    let entry = |name: &str| SymbolInstance {
        project: String::new(),
        path: placement.clone(),
        reference: name.to_string(),
        unit: 1,
    };
    let mut r5 = part(5, "R", true);
    r5.instances.push(entry("R5"));
    let mut r6 = part(6, "R", false);
    r6.instances.push(entry("R6"));
    vec![r5, r6]
}

/// What the canvas's cross-out decides for channel `path` of `child`: each
/// symbol under its stamped name, fitted or not.
fn canvas_fits(
    child: &[Symbol],
    path: &InstancePath,
    result: &CompiledResult,
) -> BTreeMap<String, bool> {
    let repeat = REPEAT.to_string();
    let placed = [(Uuid::from_u128(SHEET_SYMBOL), repeat.as_str())];
    let names =
        ChannelDesignators::of_placements(path, placed.iter().copied(), &ChannelNaming::default());
    assert!(names.has_channels(), "{:?}", result.design.sheets);
    let mut stamped = SchematicSheet {
        symbols: child.to_vec(),
        ..SchematicSheet::default()
    };
    names.stamp(&mut stamped, path);
    let not_fitted = signex_output::not_fitted_symbols(
        &stamped,
        path,
        Some("Lite"),
        &VariantSettings::default(),
    );
    stamped
        .symbols
        .iter()
        .map(|s| {
            let name = s.designator_in(path).to_string();
            (name, !not_fitted.contains(&s.uuid))
        })
        .collect()
}

#[test]
fn a_card_and_the_canvas_agree_on_every_part_of_every_channel() {
    let symbols = twins();
    let (app, result, child) = compiled(symbols.clone());
    let channels: Vec<_> = result
        .design
        .sheets
        .iter()
        .filter_map(|row| Some((row.channel.as_ref()?.index, row.path.clone())))
        .collect();
    assert_eq!(channels.len(), 2, "{:?}", result.design.sheets);
    for (index, path) in channels {
        let card: BTreeMap<String, bool> = app
            .channel_part_fits(&result, &child, index, Some("Lite"))
            .into_iter()
            .map(|fit| (fit.part.designator, fit.is_fitted))
            .collect();
        let canvas = canvas_fits(&symbols, &path, &result);
        assert_eq!(card.len(), 2, "channel {index}: {card:?}");
        assert_eq!(card, canvas, "channel {index}");
        assert!(!card[&format!("CH{index}_R5")], "channel {index}");
        assert!(card[&format!("CH{index}_R6")], "channel {index}");
    }
}
