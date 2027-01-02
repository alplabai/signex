//! #3133: Update PCB (and Compare Board's Apply, which runs the same list)
//! names in Messages the mechanical layers a footprint it places brings
//! graphics on that the board's layer table does not list.

use signex_engine::pcb::eco::{EcoChange, EcoChangeList, EcoGroup, EcoKey, EcoRow};
use signex_types::pcb::{Footprint, FpGraphic, PcbBoard, Point};
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::tests::headless_project_with;
use crate::test_scope::OwnLines;

fn on(layer: &str) -> FpGraphic {
    FpGraphic {
        graphic_type: "line".into(),
        layer: layer.into(),
        width: 0.1,
        start: Some(Point::new(0.0, 0.0)),
        end: Some(Point::new(1.0, 0.0)),
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        position: None,
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    }
}

fn r9(layers: &[&str]) -> Footprint {
    Footprint {
        uuid: Uuid::from_u128(0x3133_0009),
        reference: "R9".into(),
        value: "1k".into(),
        footprint_id: "R0603".into(),
        position: Point::new(5.0, 5.0),
        rotation: 0.0,
        layer: "TopCopper".into(),
        locked: false,
        pads: Vec::new(),
        graphics: layers.iter().map(|l| on(l)).collect(),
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

fn adding(footprint: Footprint, revision: u64) -> EcoChangeList {
    EcoChangeList {
        revision,
        rows: vec![EcoRow {
            key: EcoKey::AddFootprint {
                sheet: InstancePath::root(),
                part: Uuid::from_u128(0x3133_0001),
            },
            group: EcoGroup::AddFootprints,
            change: EcoChange::AddFootprint {
                footprint: Box::new(footprint),
            },
            default_on: true,
            on: true,
            blocked: None,
            needs: Vec::new(),
        }],
        notes: Vec::new(),
        pad_locks: Vec::new(),
    }
}

fn noticed(caught: &OwnLines, wanted: &str) -> bool {
    caught.messages().iter().any(|message| {
        message
            .replace(['\u{2068}', '\u{2069}'], "")
            .contains(wanted)
    })
}

#[test]
fn update_pcb_names_the_mechanical_layers_the_board_does_not_list() {
    let _ = crate::diagnostics::init_logging();
    let tmp = tempfile::tempdir().expect("tmp");
    let board: PcbBoard = signex_types::project::SetupProfile::Standard
        .pcb(4)
        .new_board();
    let mut app = headless_project_with(tmp.path(), board, Vec::new());
    let path = tmp.path().join("demo.snxpcb");
    let revision = app
        .document_state
        .board_engine(&path)
        .expect("open")
        .revision();
    // The list runs by a direct call, on this thread.
    let caught = OwnLines::begin();
    let list = adding(
        r9(&["Mechanical7", "TopAssembly", "TopSilkscreen"]),
        revision,
    );
    app.execute_eco_list(&path, &list, "Update PCB")
        .expect("the list runs");

    let placed = (app
        .document_state
        .pcb_board(&path)
        .expect("open")
        .footprints
        .iter())
    .find(|f| f.reference == "R9")
    .expect("R9 placed")
    .clone();
    assert!(placed.graphics.iter().any(|g| g.layer == "Mechanical7"));
    assert!(noticed(
        &caught,
        "R9 has footprint graphics on Mechanical 7, which this board does not list"
    ));
    assert!(
        !noticed(&caught, "TopAssembly"),
        "a technical layer is on every board"
    );
}
