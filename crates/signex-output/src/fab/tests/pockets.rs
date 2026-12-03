//! #2595: a pocket (a board sketch cutout not through the board) is not on
//! the profile; it is on its side's depth-routing image with its depth, in
//! the Gerber set, the IPC-2581 file and the ODB++ job.

use signex_types::output_job::GERBER_ALL_COPPER;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_sketch::{BoardSketch, PcbCutout, PocketFault};
use signex_types::sketch::attr::PocketSide;
use uuid::Uuid;

use super::fixture::{fixture_board, p};
use super::odb::{job, matrix};
use super::{file, generated};
use crate::fab::{FabExtras, FabFileKind, FabNote, FabOptions, generate};

fn cutout(n: u128, x: f64, through: bool, depth: Option<f64>, side: PocketSide) -> PcbCutout {
    PcbCutout {
        uuid: Uuid::from_u128(n),
        boundary: vec![p(x, 2.0), p(x + 2.0, 2.0), p(x + 2.0, 4.0), p(x, 4.0)],
        edge_radius: 0.0,
        through,
        depth,
        side,
    }
}

/// The fixture board with a through cutout, a top pocket 0.8 mm deep and a
/// bottom pocket 0.4 mm deep.
pub(super) fn pocketed() -> PcbBoard {
    let mut board = fixture_board();
    board.sketch = Some(BoardSketch {
        cutouts: vec![
            cutout(80, 1.0, true, None, PocketSide::Top),
            cutout(81, 5.0, false, Some(0.8), PocketSide::Top),
            cutout(82, 9.0, false, Some(0.4), PocketSide::Bottom),
        ],
        ..BoardSketch::default()
    });
    board
}

#[test]
fn a_pocket_is_not_on_the_profile_but_on_its_sides_depth_routing_image() {
    let set = generated(&pocketed());
    let profile = file(&set, "fab-profile.gbr").expect("profile");
    // Two rings on the profile: the outline and the through cutout.
    assert_eq!(profile.matches("D02*").count(), 2, "{profile}");
    let top = file(&set, "fab-depthrout-top.gbr").expect("the top pocket image");
    assert!(top.contains("%TF.FileFunction,Depthrout,Top*%"), "{top}");
    assert!(top.contains("%TOPocketDepth,0.8*%"), "{top}");
    assert!(top.contains("G36*"), "a pocket is a filled region: {top}");
    assert!(!top.contains("PocketDepth,0.4"), "{top}");
    let bottom = file(&set, "fab-depthrout-bottom.gbr").expect("the bottom pocket image");
    assert!(
        bottom.contains("%TF.FileFunction,Depthrout,Bot*%"),
        "{bottom}"
    );
    assert!(bottom.contains("%TOPocketDepth,0.4*%"), "{bottom}");
    for image in [top, bottom] {
        assert!(
            !profile.contains(image.lines().find(|l| l.ends_with("D02*")).unwrap()),
            "a pocket's first corner is not on the profile"
        );
    }
    let job = file(&set, "fab-job.gbrjob").expect("job");
    assert!(job.contains("fab-depthrout-top.gbr"), "{job}");
    assert!(job.contains("fab-depthrout-bottom.gbr"), "{job}");
}

#[test]
fn a_board_without_pockets_writes_no_depth_routing_image() {
    let set = generated(&fixture_board());
    assert!(set.files.iter().all(|f| !f.name.contains("depthrout")));
    let mut board = fixture_board();
    board.sketch = Some(BoardSketch {
        cutouts: vec![cutout(80, 1.0, true, None, PocketSide::Top)],
        ..BoardSketch::default()
    });
    let set = generated(&board);
    assert!(set.files.iter().all(|f| !f.name.contains("depthrout")));
}

#[test]
fn the_ipc2581_file_declares_a_rout_layer_per_side_with_the_depths() {
    let options = FabOptions {
        gerber: false,
        drill: false,
        centroid: false,
        test_netlist: false,
        ..FabOptions::all("fab")
    };
    let set = generate(&pocketed(), &FabExtras::default(), &options).expect("generates");
    let xml = &set
        .files
        .iter()
        .find(|f| f.kind == FabFileKind::Ipc2581)
        .expect("the IPC-2581 file")
        .contents;
    for (name, side) in [("DepthRout_Top", "TOP"), ("DepthRout_Bottom", "BOTTOM")] {
        let declared = format!("<Layer name=\"{name}\" layerFunction=\"ROUT\" side=\"{side}\"");
        assert!(xml.contains(&declared), "{name}: {xml}");
        assert!(
            xml.contains(&format!("<LayerFeature layerRef=\"{name}\"")),
            "{name}: {xml}"
        );
    }
    for depth in ["0.8", "0.4"] {
        let attribute = format!(
            "<NonstandardAttribute name=\"POCKET_DEPTH\" value=\"{depth}\" type=\"DOUBLE\""
        );
        assert!(xml.contains(&attribute), "{depth}: {xml}");
    }
}

#[test]
fn the_odb_job_has_a_rout_layer_per_side_with_the_depths() {
    let job = job(&pocketed(), &FabExtras::default(), "fab");
    let rows = matrix(&job);
    for name in ["depth_rout_top", "depth_rout_bot"] {
        let row = rows
            .iter()
            .find(|r| r[0] == name)
            .unwrap_or_else(|| panic!("{name}: {rows:?}"));
        assert_eq!(row[1], "BOARD");
        assert_eq!(row[2], "ROUT");
        assert_eq!(row[3], row[4], "a pocket starts and stops on one side");
    }
    let top = &job["steps/pcb/layers/depth_rout_top/features"];
    assert!(top.contains("@0 pocket_depth"), "{top}");
    assert!(top.contains("S P 0;0=0.8"), "{top}");
    let bottom = &job["steps/pcb/layers/depth_rout_bot/features"];
    assert!(bottom.contains("S P 0;0=0.4"), "{bottom}");
    // The user attribute is declared, a float on features, after the
    // UNITS directive the file needs (#3333).
    let userattr = &job["misc/userattr"];
    assert!(userattr.starts_with("UNITS=MM\nFLOAT {\n"), "{userattr}");
    assert!(userattr.contains("NAME=pocket_depth\n"), "{userattr}");
    assert!(userattr.contains("ENTITY=FEATURE\n"), "{userattr}");
    assert!(userattr.contains("MAX_VAL=1.6\n"), "{userattr}");
}

#[test]
fn a_job_without_pockets_declares_no_user_attribute() {
    let job = job(&fixture_board(), &FabExtras::default(), "fab");
    assert!(!job.contains_key("misc/userattr"));
}

/// The fixture board with one top pocket of `depth`.
fn one_pocket(depth: Option<f64>) -> PcbBoard {
    let mut board = fixture_board();
    board.sketch = Some(BoardSketch {
        cutouts: vec![cutout(81, 5.0, false, depth, PocketSide::Top)],
        ..BoardSketch::default()
    });
    board
}

#[test]
fn a_pocket_with_no_depth_is_left_out_and_named() {
    let set = generated(&one_pocket(None));
    assert!(
        set.files.iter().all(|f| !f.name.contains("depthrout")),
        "no depth-routing area without a depth"
    );
    assert_eq!(
        set.notes,
        vec![FabNote::PocketSkipped {
            id: Uuid::from_u128(81),
            fault: PocketFault::NoDepth,
        }]
    );
}

#[test]
fn a_pocket_at_or_past_the_board_thickness_is_left_out_and_named() {
    // A depth a parameter drove past the board (`= p`), or a thicker
    // board edited thinner: the fixture board is 1.6 mm thick.
    for depth in [1.6, 2.0] {
        let set = generated(&one_pocket(Some(depth)));
        assert!(
            set.files.iter().all(|f| !f.name.contains("depthrout")),
            "{depth}"
        );
        assert_eq!(
            set.notes,
            vec![FabNote::PocketSkipped {
                id: Uuid::from_u128(81),
                fault: PocketFault::NotLessThanThickness,
            }],
            "{depth}"
        );
    }
}

#[test]
fn a_pocket_on_a_board_with_no_thickness_is_checked_at_the_default() {
    let mut board = one_pocket(Some(1.0));
    board.thickness = 0.0;
    let set = generated(&board);
    assert!(file(&set, "fab-depthrout-top.gbr").is_some(), "1.0 < 1.6");
    let mut board = one_pocket(Some(1.7));
    board.thickness = 0.0;
    let set = generated(&board);
    assert!(file(&set, "fab-depthrout-top.gbr").is_none(), "1.7 >= 1.6");
}

/// The set `pocketed` makes with Gerber only, writing the layers `listed`.
fn gerber_listing(listed: &[&str]) -> crate::fab::FabSet {
    let mut options = FabOptions::all("fab");
    options.drill = false;
    options.centroid = false;
    options.test_netlist = false;
    options.ipc2581 = false;
    options.odb = None;
    options.gerber_settings.layers = Some(listed.iter().map(|id| id.to_string()).collect());
    generate(&pocketed(), &FabExtras::default(), &options).expect("generates")
}

#[test]
fn a_layer_list_without_the_pocket_ids_names_each_pocket_image_left_out() {
    // A list saved before the depthrout ids existed (#3301).
    let set = gerber_listing(&[GERBER_ALL_COPPER, "profile"]);
    assert!(set.files.iter().all(|f| !f.name.contains("depthrout")));
    assert_eq!(
        set.notes,
        vec![
            FabNote::PocketImageNotListed {
                side: PocketSide::Top
            },
            FabNote::PocketImageNotListed {
                side: PocketSide::Bottom
            },
        ]
    );
    // A list naming the top image notes only the bottom one.
    let set = gerber_listing(&[GERBER_ALL_COPPER, "profile", "depthrout-top"]);
    assert!(file(&set, "fab-depthrout-top.gbr").is_some());
    assert_eq!(
        set.notes,
        vec![FabNote::PocketImageNotListed {
            side: PocketSide::Bottom
        }]
    );
}

#[test]
fn a_layer_list_leaving_out_an_empty_pocket_image_says_nothing() {
    let mut options = FabOptions::all("fab");
    options.gerber_settings.layers = Some(vec![GERBER_ALL_COPPER.to_string()]);
    let set = generate(&fixture_board(), &FabExtras::default(), &options).expect("generates");
    assert!(
        !set.notes
            .iter()
            .any(|n| matches!(n, FabNote::PocketImageNotListed { .. })),
        "{:?}",
        set.notes
    );
}

#[test]
fn every_output_names_a_left_out_pocket_once() {
    let set = generate(
        &one_pocket(None),
        &FabExtras::default(),
        &FabOptions::all("fab"),
    )
    .expect("generates");
    let named = set
        .notes
        .iter()
        .filter(|n| matches!(n, FabNote::PocketSkipped { .. }))
        .count();
    assert_eq!(named, 1, "{:?}", set.notes);
}
