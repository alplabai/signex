//! #4012: a pour whose fill could not be computed refuses the copper
//! outputs; a board whose fills all compute writes the bytes it always did
//! (the golden was written by the code before the refusal existed).

use signex_types::pcb::{PcbBoard, Zone};
use signex_types::zone_pour::POUR_FILL;
use signex_types::zone_pour_shape::PourFillMode;
use uuid::Uuid;

use super::fixture::{fixture_board, p};
use super::{FabExtras, FabOptions, golden_path, zone};
use crate::fab::{OdbForm, generate};

/// A pour of `net` on `layer` over `(x0, y0)..(x1, y1)` mm.
fn pour(n: u128, net: (u32, &str), layer: &str, rect: (f64, f64, f64, f64)) -> Zone {
    let (x0, y0, x1, y1) = rect;
    Zone {
        uuid: Uuid::from_u128(n),
        net: net.0,
        net_name: net.1.into(),
        fill_type: POUR_FILL.into(),
        clearance: 0.3,
        outline: vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)],
        ..zone(layer)
    }
}

/// Every pour fills: a solid GND pour on the bottom, a hatched VCC pour on
/// top, a solid GND copper zone on top, and a pour outside the outline
/// whose fill computes and is empty.
fn poured_board() -> PcbBoard {
    let mut board = fixture_board();
    let hatched = Zone {
        fill_mode: PourFillMode::Hatched,
        hatch_width: 0.3,
        hatch_gap: 0.7,
        ..pour(91, (2, "VCC"), "TopCopper", (12.0, 1.0, 19.0, 4.0))
    };
    let solid = Zone {
        fill_type: "solid".into(),
        ..pour(92, (1, "GND"), "TopCopper", (1.0, 8.5, 3.0, 9.5))
    };
    board.zones = vec![
        pour(90, (1, "GND"), "BottomCopper", (0.0, 0.0, 20.0, 10.0)),
        hatched,
        solid,
        pour(93, (1, "GND"), "BottomCopper", (30.0, 0.0, 35.0, 5.0)),
    ];
    board
}

/// Gerber, IPC-2581 and the ODB++ folder, each file under a `=== <name>`
/// line.
fn copper_listing(board: &PcbBoard) -> String {
    let options = FabOptions {
        drill: false,
        centroid: false,
        test_netlist: false,
        odb: Some(OdbForm::Directory),
        ..FabOptions::all("fab")
    };
    let set = generate(board, &FabExtras::of_board(board), &options).expect("generates");
    set.files
        .iter()
        .map(|f| format!("=== {}\n{}", f.name, f.contents))
        .collect()
}

#[test]
fn a_board_whose_fills_all_compute_writes_the_bytes_it_always_did() {
    let actual = copper_listing(&poured_board());
    let path = golden_path("poured-board.txt");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, &actual).expect("golden written");
        return;
    }
    let expected = std::fs::read_to_string(&path).expect("golden file");
    assert_eq!(
        actual, expected,
        "the copper outputs differ from the golden"
    );
}
