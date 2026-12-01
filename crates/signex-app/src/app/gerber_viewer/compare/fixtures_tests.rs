//! The board and the package the compare tests share, as the engine's own
//! tests build them (`signex-gerber/tests/compare_with_board.rs`): a 30 x 20
//! mm board of two layers written as a package, and the same board edited
//! afterwards (a new FB track on top, the bottom track gone under a new
//! keep-out, J2 drilled 1.0), which is the board "on disk" of the tests.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use signex_gerber::{Package, assemble, read_file};
use signex_output::fab::{FabExtras, FabFileKind, FabOptions, generate};
use signex_types::format::SnxPcb;
use signex_types::pcb::PcbBoard;

use crate::app::Signex;
use crate::app::gerber_viewer::state::OpenPackage;

/// The name the package's job file gives its board.
pub const BOARD_NAME: &str = "dcdc-buck";

fn id(n: u32) -> String {
    format!("00000000-0000-0000-0000-{n:012}")
}

fn pt(x: f64, y: f64) -> Value {
    json!({ "x": x, "y": y })
}

const THRU: [&str; 4] = [
    "TopCopper",
    "BottomCopper",
    "TopSolderMask",
    "BottomSolderMask",
];

fn thru_part(n: u32, reference: &str, at: (f64, f64), size: f64, drill: f64, net: u32) -> Value {
    json!({
        "uuid": id(n),
        "reference": reference,
        "position": pt(at.0, at.1),
        "layer": "TopCopper",
        "pads": [{
            "uuid": id(n + 1),
            "number": "1",
            "pad_type": "thru",
            "shape": "circle",
            "position": pt(0.0, 0.0),
            "size": pt(size, size),
            "drill": { "diameter": drill },
            "layers": THRU,
            "net": { "number": net, "name": if net == 1 { "GND" } else { "VCC" } },
        }],
    })
}

fn track(n: u32, from: (f64, f64), to: (f64, f64), width: f64, layer: &str, net: u32) -> Value {
    json!({
        "uuid": id(n),
        "start": pt(from.0, from.1),
        "end": pt(to.0, to.1),
        "width": width,
        "layer": layer,
        "net": net,
    })
}

fn written_value() -> Value {
    json!({
        "uuid": id(1),
        "thickness": 1.6,
        "outline": [pt(0.0, 0.0), pt(30.0, 0.0), pt(30.0, 20.0), pt(0.0, 20.0)],
        "layers": [
            { "id": 0, "name": "TopCopper", "layer_type": "signal" },
            { "id": 31, "name": "BottomCopper", "layer_type": "signal" },
        ],
        "nets": [
            { "number": 1, "name": "GND" },
            { "number": 2, "name": "VCC" },
            { "number": 3, "name": "FB" },
        ],
        "footprints": [
            thru_part(10, "J1", (5.0, 10.0), 1.6, 0.8, 1),
            thru_part(20, "J2", (25.0, 10.0), 2.0, 1.1, 2),
        ],
        "segments": [
            track(30, (16.0, 10.0), (24.0, 10.0), 0.25, "TopCopper", 2),
            track(31, (8.0, 15.0), (12.0, 15.0), 0.5, "BottomCopper", 0),
        ],
    })
}

fn board(value: Value) -> PcbBoard {
    serde_json::from_value(value).expect("the test board")
}

/// The board the package was written from.
pub fn written_board() -> PcbBoard {
    board(written_value())
}

/// The board after the package: what is "on disk".
pub fn edited_board() -> PcbBoard {
    let mut value = written_value();
    value["footprints"][1]["pads"][0]["drill"]["diameter"] = json!(1.0);
    value["segments"] = json!([
        track(30, (16.0, 10.0), (24.0, 10.0), 0.25, "TopCopper", 2),
        track(32, (6.0, 3.0), (10.0, 3.0), 0.25, "TopCopper", 3),
    ]);
    value["zones"] = json!([{
        "uuid": id(40),
        "layer": "BottomCopper",
        "fill_type": "keepout",
        "outline": [pt(7.0, 14.0), pt(13.0, 14.0), pt(13.0, 16.0), pt(7.0, 16.0)],
    }]);
    board(value)
}

/// The package Signex writes for `board`, read back.
pub fn package_of(board: &PcbBoard) -> Arc<Package> {
    let mut options = FabOptions::all(BOARD_NAME);
    options.centroid = false;
    options.test_netlist = false;
    options.ipc2581 = false;
    options.odb = None;
    let set = generate(board, &FabExtras::of_board(board), &options).expect("an outline");
    let mut files: Vec<_> = set
        .files
        .iter()
        .filter(|file| {
            matches!(
                file.kind,
                FabFileKind::Gerber { .. } | FabFileKind::Drill { .. } | FabFileKind::Job
            )
        })
        .map(|file| read_file(&file.name, file.contents.as_bytes()))
        .collect();
    files.push(read_file(NOTES_FILE, FAB_NOTES.as_bytes()));
    Arc::new(assemble(files))
}

/// A drawing a fab adds to a package: no X2 file function, so no board layer.
pub const NOTES_FILE: &str = "fab-notes.gbr";
const FAB_NOTES: &str = "G04 fab notes*\n%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.120000*%\nD10*\n\
X0Y-21000000D02*\nX30000000Y-21000000D01*\nM02*\n";

/// `board` saved as `<dir>/<BOARD_NAME>.snxpcb`.
pub fn save_board(dir: &Path, board: &PcbBoard) -> PathBuf {
    let path = dir.join(format!("{BOARD_NAME}.snxpcb"));
    let text = SnxPcb::new(board.clone()).write_string().expect("encodes");
    std::fs::write(&path, text).expect("the board file is written");
    path
}

/// An app with the written package open, from `<dir>/fab`, on the viewer.
pub fn app_with_package(dir: &Path) -> Signex {
    let (mut app, _task) = Signex::new();
    app.open_gerber_viewer_tab();
    let open = OpenPackage::new(package_of(&written_board()), vec![dir.join("fab")]);
    app.document_view.gerber_viewer.open = Some(open);
    app
}
