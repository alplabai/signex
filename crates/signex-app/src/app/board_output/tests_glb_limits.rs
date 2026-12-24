//! `export_board_glb` says what it leaves out: a copper zone with no copper
//! in the file, a board body made up from the copper extent, and the file's
//! own record of its limits, which never holds a local path.

use std::collections::HashMap;
use std::path::Path;

use serde_json::{Value, json};
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::{PcbBoard, Zone};
use uuid::Uuid;

use super::tests::{app_with_board, app_with_pcb, board};
use super::tests_glb::{export, glb_json, node, warnings_of};
use crate::library::state::{LibraryDisplaySettings, OpenLibrary};

/// A zone `n` on `layer` over (5, 5)..(15, 15) mm, net 1, with the fields
/// of `extra` set over it.
fn zone(n: u128, layer: &str, extra: Value) -> Zone {
    let mut zone = json!({
        "uuid": uuid::Uuid::from_u128(n).to_string(),
        "net": 1,
        "net_name": "VCC",
        "layer": layer,
        "outline": [
            {"x": 5.0, "y": 5.0}, {"x": 15.0, "y": 5.0},
            {"x": 15.0, "y": 15.0}, {"x": 5.0, "y": 15.0}
        ],
    });
    for (key, value) in extra.as_object().expect("an object") {
        zone[key.as_str()] = value.clone();
    }
    serde_json::from_value(zone).expect("a zone")
}

/// The fixture board with `zones` added.
fn board_with_zones(zones: Vec<Zone>) -> PcbBoard {
    let mut pcb = board();
    pcb.zones.extend(zones);
    pcb
}

/// The warnings of exporting `pcb`, and the file's JSON.
fn exported(pcb: PcbBoard, extra: &[&str]) -> (Vec<String>, Value) {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_pcb(dir.path(), pcb);
    let file = dir.path().join("board.glb");
    let answer = export(&mut app, &board, &file, extra);
    (warnings_of(&answer), glb_json(&file))
}

/// The one warning naming `zone`.
fn naming(warnings: &[String], zone: u128) -> String {
    let id = uuid::Uuid::from_u128(zone).to_string();
    let named: Vec<&String> = warnings.iter().filter(|w| w.contains(&id)).collect();
    assert_eq!(named.len(), 1, "one warning names {id}: {warnings:?}");
    named[0].clone()
}

/// A pour whose hatch is finer than the fill draws has no fill: its copper
/// is not in the file, and the warning names it and its layer.
#[test]
fn a_pour_whose_fill_failed_is_named_with_its_layer() {
    let hatched = json!({
        "fill_type": "pour", "fill_mode": "hatched",
        "hatch_width": 0.000_001, "hatch_gap": 0.000_001
    });
    let (warnings, _) = exported(board_with_zones(vec![zone(41, "TopCopper", hatched)]), &[]);
    let line = naming(&warnings, 41);
    assert!(line.contains("could not be computed"), "{line}");
    assert!(line.contains("(Top)"), "the layer: {line}");
    assert!(line.contains("hatch"), "the reason: {line}");
}

#[test]
fn a_pour_not_filled_is_named_with_its_layer() {
    let unfilled = json!({ "fill_type": "pour", "unfilled": true });
    let (warnings, _) = exported(board_with_zones(vec![zone(42, "BottomCopper", unfilled)]), &[]);
    let line = naming(&warnings, 42);
    assert!(line.contains("is not filled"), "{line}");
    assert!(line.contains("(Bottom)"), "the layer: {line}");
}

#[test]
fn a_solid_zone_whose_outline_does_not_convert_is_named_with_its_layer() {
    let far = json!({
        "fill_type": "solid",
        "outline": [
            {"x": 1.0, "y": 1.0}, {"x": 4.0, "y": 1.0}, {"x": 2_000_000.0, "y": 4.0}
        ]
    });
    let (warnings, _) = exported(board_with_zones(vec![zone(45, "TopCopper", far)]), &[]);
    let line = naming(&warnings, 45);
    assert!(line.contains("solid zone"), "{line}");
    assert!(line.contains("(Top)"), "the layer: {line}");
    assert!(line.contains("1 km"), "why: {line}");
}

/// A shelved pour holds no copper on purpose and a solid zone that holds
/// is drawn: neither is warned of.
#[test]
fn zones_drawn_or_shelved_are_not_warned_of() {
    let shelved = json!({ "fill_type": "pour", "shelved": true });
    let solid = json!({ "fill_type": "solid" });
    let pcb = board_with_zones(vec![
        zone(43, "BottomCopper", shelved),
        zone(44, "TopCopper", solid),
    ]);
    let (warnings, _) = exported(pcb, &[]);
    assert_eq!(warnings, Vec::<String>::new());
}

/// With no outline the body is the box round the copper: the answer and
/// the file say so.
#[test]
fn a_board_without_an_outline_warns_its_body_is_the_copper_box() {
    let mut pcb = board();
    pcb.outline.clear();
    let (warnings, json) = exported(pcb, &[]);
    let boxed: Vec<&String> = (warnings.iter())
        .filter(|w| w.contains("no outline"))
        .collect();
    assert_eq!(boxed.len(), 1, "{warnings:?}");
    assert!(boxed[0].contains("round the copper"), "{warnings:?}");
    assert_eq!(json["asset"]["extras"]["warnings"], json!(warnings));
}

/// `asset.extras` carries the variant exported, whether the via drills are
/// cut and the answer's own warnings; each part node says whether it is a
/// placeholder body or a model.
#[test]
fn the_file_records_its_variant_vias_shapes_and_warnings() {
    let dir = tempfile::tempdir().unwrap();
    let unfilled = json!({ "fill_type": "pour", "unfilled": true });
    let pcb = board_with_zones(vec![zone(42, "TopCopper", unfilled)]);
    let (mut app, board) = app_with_pcb(dir.path(), pcb);
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".to_string()];
    data.active_variant = Some("Lite".to_string());
    let file = dir.path().join("lite.glb");
    let answer = export(&mut app, &board, &file, &["vias=true"]);
    let json = glb_json(&file);
    let extras = &json["asset"]["extras"];
    assert_eq!(extras["variant"], "Lite", "{extras}");
    assert_eq!(extras["vias"], true, "{extras}");
    assert_eq!(extras["warnings"], answer["warnings"], "{extras}");
    naming(&warnings_of(&answer), 42);
    for part in ["R1", "R2", "C1", "MH1"] {
        assert_eq!(node(&json, part)["extras"]["shape"], "placeholder", "{part}");
    }

    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    let file = dir.path().join("drills-left-out.glb");
    export(&mut app, &board, &file, &[]);
    let extras = &glb_json(&file)["asset"]["extras"];
    assert_eq!(extras["vias"], false, "{extras}");
    assert_eq!(extras["warnings"], json!([]), "{extras}");
}

/// The library `id` open in `app` at `file`.
fn open_library(app: &mut crate::app::Signex, id: Uuid, file: &Path) {
    app.library.open_libraries.push(OpenLibrary {
        root: file.to_path_buf(),
        display_name: "broken".into(),
        library_id: id,
        tables: HashMap::new(),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: HashMap::new(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: Default::default(),
    });
}

/// `dir` in each form a file could hold it in: as given and canonical, each
/// as it is and JSON-escaped (a Windows backslash doubled).
fn path_forms(dir: &Path) -> Vec<String> {
    let mut forms = vec![dir.display().to_string()];
    if let Ok(canonical) = std::fs::canonicalize(dir) {
        forms.push(canonical.display().to_string());
    }
    let escaped: Vec<String> = (forms.iter())
        .map(|form| {
            let quoted = serde_json::to_string(form).expect("a JSON string");
            quoted.trim_matches('"').to_owned()
        })
        .collect();
    forms.extend(escaped);
    forms
}

/// A library that is open but does not read: the answer gives the reason,
/// which names the library's file; the file names the part alone, and its
/// bytes hold the temp folder's path in no form.
#[test]
fn the_file_holds_no_local_path_where_the_answer_gives_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let library = Uuid::from_u128(0x4251);
    let mut pcb = board();
    let r1 = (pcb.footprints.iter_mut())
        .find(|f| f.reference == "R1")
        .expect("the fixture part");
    r1.library_ref = Some(FootprintSourceRef {
        library,
        footprint: Uuid::from_u128(0x4252),
        version: "1".into(),
    });
    let (mut app, board) = app_with_pcb(dir.path(), pcb);
    let folder = dir.path().join("broken");
    std::fs::create_dir_all(&folder).unwrap();
    let library_file = folder.join("broken.snxlib");
    std::fs::write(&library_file, "not a library\n").unwrap();
    open_library(&mut app, library, &library_file);
    let file = dir.path().join("private.glb");
    let answer = export(&mut app, &board, &file, &[]);

    let warnings = warnings_of(&answer);
    let unread: Vec<&String> = (warnings.iter())
        .filter(|w| w.contains("could not be read"))
        .collect();
    assert_eq!(unread.len(), 1, "{warnings:?}");
    assert!(
        unread[0].contains("broken.snxlib"),
        "the answer gives the reason: {warnings:?}"
    );
    let bytes = std::fs::read(&file).expect("the file was written");
    for form in path_forms(dir.path()) {
        let held = bytes.windows(form.len()).any(|w| w == form.as_bytes());
        assert!(!held, "the file holds {form}");
    }
    assert_eq!(
        glb_json(&file)["asset"]["extras"]["warnings"],
        json!(["glTF export: the model of R1 could not be read; its plain body is used"])
    );
}
