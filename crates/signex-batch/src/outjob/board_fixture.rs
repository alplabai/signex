//! Boards and the projects around them for the Export Job's board outputs:
//! a board with parts, holes and a track to write files from, a bare one
//! with an outline to run DRC over, and one whose part came from a library
//! the project declares, for the rules that measure part bodies (#3663).

use serde_json::{Value, json};
use signex_types::format::SnxPcb;
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::{
    DrillDef, Footprint, NetDef, Pad, PadNet, PadShape, PadType, PcbBoard, Point, Segment, Via,
    ViaType,
};
use signex_types::project::SetupProfile;
use uuid::Uuid;

use crate::testing::{MemoryFiles, project_file, sheet_file, valueless_part};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// A two-layer 20 x 10 mm board with an outline and nothing on it.
pub(super) fn bare_board() -> PcbBoard {
    let mut board = SetupProfile::Standard.pcb(2).new_board();
    board.outline = vec![p(0.0, 0.0), p(20.0, 0.0), p(20.0, 10.0), p(0.0, 10.0)];
    board
}

/// [`bare_board`] with two tracks of different nets 0.05 mm apart: a DRC
/// clearance error.
pub(super) fn crowded_board() -> PcbBoard {
    let mut board = bare_board();
    board.nets = vec![net(1, "GND"), net(2, "VCC")];
    board.segments = vec![track(30, 0.0, 1), track(31, 0.3, 2)];
    board
}

fn net(number: u32, name: &str) -> NetDef {
    NetDef {
        number,
        name: name.into(),
    }
}

fn track(id: u128, y: f64, net: u32) -> Segment {
    Segment {
        uuid: Uuid::from_u128(id),
        start: p(2.0, y + 5.0),
        end: p(12.0, y + 5.0),
        width: 0.25,
        layer: "TopCopper".into(),
        net,
        unknown_columns: Default::default(),
        attributes: Default::default(),
        locked: false,
    }
}

fn pad(number: &str, thru: bool, at: Point) -> Pad {
    let layers: &[&str] = match thru {
        true => &[
            "TopCopper",
            "BottomCopper",
            "TopSolderMask",
            "BottomSolderMask",
        ],
        false => &["TopCopper", "TopSolderMask", "TopPaste"],
    };
    Pad {
        uuid: Uuid::from_u128(1000 + u128::from(thru)),
        number: number.into(),
        pad_type: if thru { PadType::Thru } else { PadType::Smd },
        shape: if thru {
            PadShape::Circle
        } else {
            PadShape::Rect
        },
        position: at,
        size: if thru { p(1.6, 1.6) } else { p(1.0, 1.2) },
        drill: thru.then(|| DrillDef {
            diameter: 0.8,
            shape: String::new(),
            slot: None,
        }),
        layers: layers.iter().map(|layer| layer.to_string()).collect(),
        net: Some(PadNet {
            number: 1,
            name: "GND".into(),
        }),
        roundrect_ratio: 0.0,
        trapezoid_delta: Default::default(),
        custom_outline: Vec::new(),
        rotation: 0.0,
        net_locked: false,
        thermal: Default::default(),
        mask: Default::default(),
        layer_sizes: None,
        removed_rings: Vec::new(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

/// A footprint `reference` at (`x`, 5) holding one pad.
pub(super) fn footprint(id: u128, reference: &str, x: f64, thru: bool) -> Footprint {
    Footprint {
        uuid: Uuid::from_u128(id),
        reference: reference.into(),
        value: String::new(),
        footprint_id: "FP".into(),
        position: p(x, 5.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: vec![pad("1", thru, p(0.0, 0.0))],
        graphics: Vec::new(),
        properties: Vec::new(),
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

/// A board every kind of board output has something to write for: an SMD
/// part, a through-hole part, a track and a via.
pub(super) fn fab_board() -> PcbBoard {
    let mut board = bare_board();
    board.nets = vec![net(1, "GND"), net(2, "VCC")];
    board.footprints = vec![
        footprint(10, "R1", 5.0, false),
        footprint(20, "J1", 10.0, true),
    ];
    board.segments = vec![track(30, 0.0, 2)];
    board.vias = vec![Via {
        uuid: Uuid::from_u128(40),
        position: p(15.0, 5.0),
        diameter: 0.6,
        drill: 0.3,
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: 2,
        via_type: ViaType::Through,
        unknown_columns: Default::default(),
        attributes: Default::default(),
        layer_sizes: None,
        removed_rings: Vec::new(),
        locked: false,
    }];
    board
}

/// `board` as the `.snxpcb` file holds it.
pub(super) fn board_file(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone())
        .write_string()
        .expect("a fixture board encodes")
}

/// `/work/p/p.snxprj` over a root sheet with one part, declaring `entry` as
/// its board (no file is made for it), with `rules` as its `rules` section
/// when given.
pub(super) fn project_declaring(entry: &str, rules: Option<Value>) -> MemoryFiles {
    project_of(entry, rules, None)
}

/// [`project_declaring`], the project's `libraries` list `libraries` when
/// given.
fn project_of(entry: &str, rules: Option<Value>, libraries: Option<Value>) -> MemoryFiles {
    let mut project: Value = serde_json::from_slice(&project_file(&["root.snxsch"], rules))
        .expect("a fixture project is JSON");
    project["pcb_file"] = json!(entry);
    if let Some(libraries) = libraries {
        project["libraries"] = libraries;
    }
    MemoryFiles::new()
        .with(
            "/work/p/p.snxprj",
            serde_json::to_vec(&project).expect("a project encodes"),
        )
        .with("/work/p/root.snxsch", sheet_file(&valueless_part()))
}

/// [`project_declaring`] `board.snxpcb`, with `board` (the file's text) in it.
pub(super) fn project_with_board(board: &str, rules: Option<Value>) -> MemoryFiles {
    project_declaring("board.snxpcb", rules).with("/work/p/board.snxpcb", board)
}

/// The library the body-rule tests' project declares, as it resolves.
pub(super) const BODY_LIBRARY: &str = "/work/p/libs/Bodies/Bodies.snxlib";

/// The library footprint R1 of [`part_board`] was placed from.
pub(super) fn body_source() -> FootprintSourceRef {
    FootprintSourceRef {
        library: Uuid::from_u128(0xb01),
        footprint: Uuid::from_u128(0xb21),
        version: "1.0.0".into(),
    }
}

/// [`bare_board`] with one SMD part, R1, placed from the library footprint
/// [`body_source`], whose stored height is `stored_mm` (0: none). Nothing
/// else is on it, so a body rule is the only DRC rule that can find.
pub(super) fn part_board(stored_mm: f64) -> PcbBoard {
    let mut board = bare_board();
    board.nets = vec![net(1, "GND")];
    let mut part = footprint(10, "R1", 5.0, false);
    part.library_ref = Some(body_source());
    part.component.height_mm = stored_mm;
    board.footprints = vec![part];
    board
}

/// [`project_with_board`] whose project also declares the project-local
/// library [`BODY_LIBRARY`].
pub(super) fn project_with_library(board: &str, rules: Option<Value>) -> MemoryFiles {
    let libraries = json!([{
        "path": "libs/Bodies/Bodies.snxlib",
        "kind": "project_local",
    }]);
    project_of("board.snxpcb", rules, Some(libraries)).with("/work/p/board.snxpcb", board)
}
