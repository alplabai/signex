//! #2963: a channel card's fit on a sheet that is not open reads the sheet
//! as the compile read it, so a part marked DNP there is not fitted.

use std::sync::Arc;

use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet, Symbol};
use uuid::Uuid;

use super::state::CompiledResult;
use crate::app::Signex;

fn r5(is_dnp: bool) -> Symbol {
    Symbol {
        uuid: Uuid::from_u128(0x2963_0005),
        lib_id: "Device:R".to_string(),
        reference: "R5".to_string(),
        dnp: is_dnp,
        ..Default::default()
    }
}

/// `top` places `child` as `Repeat(CH, 1, 2)`; `child` holds R5. Compiled
/// with both read, as the job reads them; no sheet is open in the app.
fn compiled(is_dnp: bool) -> (Signex, CompiledResult, std::path::PathBuf) {
    let dir = std::path::PathBuf::from("/w/fit-closed");
    let root = SchematicSheet {
        child_sheets: vec![ChildSheet {
            uuid: Uuid::from_u128(0x2963_0001),
            name: "Repeat(CH, 1, 2)".to_string(),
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
        }],
        ..Default::default()
    };
    let child = SchematicSheet {
        symbols: vec![r5(is_dnp)],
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
    let (app, result, child) = compiled(true);
    assert!(!app.document_state.engines.contains_key(&child));
    for index in [1, 2] {
        let fits = app.channel_part_fits(&result, &child, index, Some("Lite"));
        assert_eq!(fits.len(), 1, "channel {index}: {fits:?}");
        assert!(!fits[0].is_fitted, "channel {index} reads DNP as fitted");
    }
}

#[test]
fn a_closed_sheets_plain_part_stays_fitted() {
    let (app, result, child) = compiled(false);
    let fits = app.channel_part_fits(&result, &child, 1, Some("Lite"));
    assert!(fits.iter().all(|fit| fit.is_fitted), "{fits:?}");
}
