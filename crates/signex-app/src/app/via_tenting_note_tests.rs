//! #4486: opening a board whose vias have a side with its own mask
//! expansion and no tenting cell writes one Messages line naming the board
//! and the count; a board with none writes nothing.

use std::path::Path;

use signex_types::pcb::{PcbBoard, Point, Via, ViaAttributes, ViaType};
use signex_types::pcb_route_attrs::{MaskExpansion, ViaMaskSide};
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::test_scope::OwnLines;

/// A through via `n` whose top side is `top`.
pub(crate) fn via(n: u128, top: ViaMaskSide) -> Via {
    Via {
        uuid: Uuid::from_u128(0x4486_1000 + n),
        position: Point::new(n as f64, 1.0),
        diameter: 0.6,
        drill: 0.3,
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: 0,
        via_type: ViaType::Through,
        locked: false,
        layer_sizes: None,
        removed_rings: Vec::new(),
        attributes: ViaAttributes {
            top,
            ..ViaAttributes::default()
        },
        unknown_columns: Default::default(),
    }
}

/// A two-layer board with `vias`, as read from a file with no tenting
/// cells.
pub(crate) fn board(vias: Vec<Via>) -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0x4486),
        "thickness": 1.6,
        "layers": [
            {"id": 0, "name": "TopCopper", "layer_type": "signal"},
            {"id": 31, "name": "BottomCopper", "layer_type": "signal"},
        ],
    }))
    .expect("a board");
    board.vias = vias;
    board
}

/// The `caught` lines that name `path` with the note, without any
/// direction-isolation marks around the arguments.
pub(crate) fn notes_about(caught: &OwnLines, path: &Path) -> Vec<String> {
    let file = path.display().to_string();
    let marks = [0x2068, 0x2069].map(|c| char::from_u32(c).expect("a mark"));
    (caught.messages().into_iter())
        .map(|message| message.replace(marks, ""))
        .filter(|line| line.contains(&file) && line.contains("no tented setting"))
        .collect()
}

#[test]
fn a_board_with_covered_sides_of_its_own_expansion_is_noted_once_on_open() {
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let own = ViaMaskSide {
        expansion: MaskExpansion::Manual { mm: 0.05 },
        tented: true,
    };
    let noted = dir.path().join("noted-4486.snxpcb");
    let vias = vec![via(1, own), via(2, own), via(3, ViaMaskSide::default())];

    app.open_pcb_tab(noted.clone(), "noted".into(), board(vias));

    let notes = notes_about(&caught, &noted);
    assert_eq!(notes.len(), 1, "one line on open: {notes:?}");
    assert!(notes[0].contains("2 vias have"), "{}", notes[0]);
    // #4536 review point 7: kept whole, past a plain warning's 160 bytes,
    // so what the change means and how to fix it are read.
    assert!(notes[0].len() > 160, "{}", notes[0]);
    assert!(
        notes[0].ends_with("Either way this note stops."),
        "{}",
        notes[0]
    );
}

/// The via with its own top expansion and no tenting cell, as the tests
/// here and the reload test use it.
pub(crate) fn own_top_expansion() -> ViaMaskSide {
    ViaMaskSide {
        expansion: MaskExpansion::Manual { mm: 0.05 },
        tented: true,
    }
}

/// One via gives the one-via wording. A blind via's own expansion on the
/// bottom, which it does not reach, is not counted: that side had no
/// opening before either.
#[test]
fn one_via_is_noted_as_one_and_a_side_a_blind_via_does_not_reach_is_left_out() {
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let own = ViaMaskSide {
        expansion: MaskExpansion::Manual { mm: 0.05 },
        tented: true,
    };
    let mut blind = via(2, ViaMaskSide::default());
    blind.via_type = ViaType::Blind;
    blind.layers = vec!["TopCopper".into(), "Inner1Copper".into()];
    blind.attributes.bottom = own;
    let single = dir.path().join("single-4486.snxpcb");

    app.open_pcb_tab(
        single.clone(),
        "single".into(),
        board(vec![via(1, own), blind]),
    );

    let notes = notes_about(&caught, &single);
    assert_eq!(notes.len(), 1, "one line on open: {notes:?}");
    assert!(notes[0].contains("1 via has"), "{}", notes[0]);
}

#[test]
fn a_board_with_none_is_not_noted() {
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let open = ViaMaskSide {
        expansion: MaskExpansion::Manual { mm: 0.05 },
        tented: false,
    };
    let plain = dir.path().join("plain-4486.snxpcb");
    let vias = vec![via(1, ViaMaskSide::default()), via(2, open)];

    app.open_pcb_tab(plain.clone(), "plain".into(), board(vias));

    assert!(notes_about(&caught, &plain).is_empty());
}
