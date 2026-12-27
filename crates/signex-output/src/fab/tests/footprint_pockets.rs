//! #3201: a placed part's own pockets and cutouts reach the fabrication
//! files as board sketch ones do: a pocket on its side's depth-routing image
//! with its depth, a through cutout on the profile. One part sits on top
//! and one on the bottom, whose pocket is cut from the bottom face.

use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::pcb_sketch::PcbCutout;
use signex_types::sketch::attr::PocketSide;
use uuid::Uuid;

use super::fixture::{fixture_board, footprint, p};
use super::odb::{job, matrix};
use super::{file, generated};
use crate::fab::{FabExtras, FabFileKind, FabSet};

/// A part's library pocket, cut from its own face, `depth` mm deep, and a
/// through cutout beside it, in the part's frame.
fn part(id: u128, x: f64, depth: f64) -> Footprint {
    let mut fp = footprint(id, "J", p(x, 5.0), 0.0, "TopCopper", Vec::new());
    fp.cutouts = vec![
        PcbCutout {
            uuid: Uuid::from_u128(id * 0x10 + 1),
            boundary: vec![p(-1.0, -1.0), p(1.0, -1.0), p(1.0, 1.0), p(-1.0, 1.0)],
            edge_radius: 0.0,
            through: false,
            depth: Some(depth),
            side: PocketSide::Top,
        },
        PcbCutout {
            uuid: Uuid::from_u128(id * 0x10 + 2),
            boundary: vec![p(1.5, -0.5), p(2.0, -0.5), p(2.0, 0.5)],
            edge_radius: 0.0,
            through: true,
            depth: None,
            side: PocketSide::Top,
        },
    ];
    fp
}

/// The fixture board with one part on top (pocket 0.8 mm) and one flipped
/// to the bottom (pocket 0.4 mm, now cut from the bottom face).
fn two_parts() -> PcbBoard {
    let mut board = fixture_board();
    board.footprints.push(part(40, 11.0, 0.8));
    let mut under = part(41, 16.0, 0.4);
    pcb_geom::flip_footprint(&mut under, &Default::default());
    board.footprints.push(under);
    board
}

#[test]
fn a_top_and_a_bottom_part_export_their_pockets_with_depth_and_side() {
    let board = two_parts();
    assert_eq!(board.footprints[3].cutouts[0].side, PocketSide::Bottom);
    let set = generated(&board);
    let top = file(&set, "fab-depthrout-top.gbr").expect("the top pocket image");
    assert!(top.contains("%TF.FileFunction,Depthrout,Top*%"), "{top}");
    assert!(top.contains("%TOPocketDepth,0.8*%"), "{top}");
    assert!(!top.contains("PocketDepth,0.4"), "{top}");
    let bottom = file(&set, "fab-depthrout-bottom.gbr").expect("the bottom pocket image");
    assert!(
        bottom.contains("%TF.FileFunction,Depthrout,Bot*%"),
        "{bottom}"
    );
    assert!(bottom.contains("%TOPocketDepth,0.4*%"), "{bottom}");
    assert!(!bottom.contains("PocketDepth,0.8"), "{bottom}");
    // The outline and each part's through cutout; no pocket.
    let profile = file(&set, "fab-profile.gbr").expect("profile");
    assert_eq!(profile.matches("D02*").count(), 3, "{profile}");
}

#[test]
fn the_ipc2581_file_and_the_odb_job_carry_a_parts_pockets() {
    let board = two_parts();
    let job = job(&board, &FabExtras::default(), "fab");
    let rows = matrix(&job);
    for name in ["depth_rout_top", "depth_rout_bot"] {
        assert!(rows.iter().any(|r| r[0] == name), "{name}: {rows:?}");
    }
    let top = &job["steps/pcb/layers/depth_rout_top/features"];
    assert!(top.contains("S P 0;0=0.8"), "{top}");
    let bottom = &job["steps/pcb/layers/depth_rout_bot/features"];
    assert!(bottom.contains("S P 0;0=0.4"), "{bottom}");
    let set = generated(&board);
    let xml = set
        .files
        .iter()
        .find(|f| f.kind == FabFileKind::Ipc2581)
        .map(|f| f.contents.as_str())
        .expect("the IPC-2581 file");
    for depth in ["0.8", "0.4"] {
        let attribute = format!(
            "<NonstandardAttribute name=\"POCKET_DEPTH\" value=\"{depth}\" type=\"DOUBLE\""
        );
        assert!(xml.contains(&attribute), "{depth}: {xml}");
    }
}

#[test]
fn moving_a_part_moves_its_pocket_in_the_files() {
    let board = two_parts();
    let before = generated(&board);
    let mut moved = board.clone();
    moved.footprints[2].position = p(12.0, 4.0);
    let after = generated(&moved);
    let image = |set: &FabSet| file(set, "fab-depthrout-top.gbr").map(str::to_owned);
    assert_ne!(image(&before), image(&after), "the region moved");
    assert_eq!(
        file(&before, "fab-depthrout-bottom.gbr"),
        file(&after, "fab-depthrout-bottom.gbr"),
        "the other part's pocket stayed"
    );
}
