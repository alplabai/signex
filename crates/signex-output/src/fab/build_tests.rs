//! The shared board-output builder (#3646): each kind of the Export Job
//! yields its files, a variant is refused where parts are listed, and a bad
//! board or name is a problem as data.

use signex_types::output_job::{GerberSettings, OutputKind};
use signex_types::pcb::PcbBoard;

use super::build::{
    BuildProblem, BuildRequest, Built, build_files, kinds_of, lists_parts, variant_refusal,
};
use super::tests::fixture::{empty_board, fixture_board};
use super::{FabError, check_job};

fn build(board: PcbBoard, kind: OutputKind, odb_folder: bool) -> Result<Built, BuildProblem> {
    let kinds = kinds_of(kind, odb_folder);
    let gerber = GerberSettings::default();
    build_files(
        board,
        &BuildRequest {
            kinds: &kinds,
            name: " t ",
            whole_panel: false,
            designator_standard: None,
            gerber: &gerber,
        },
    )
}

fn names(built: &Built) -> Vec<&str> {
    built.files.iter().map(|f| f.name.as_str()).collect()
}

#[test]
fn gerber_makes_images_named_after_the_trimmed_stem() {
    let built = build(fixture_board(), OutputKind::Gerber, false).expect("built");
    assert_eq!(built.name, "t");
    let images: Vec<_> = built.files.iter().filter(|f| f.kind == "gerber").collect();
    assert!(!images.is_empty());
    assert!(
        images
            .iter()
            .all(|f| f.name.starts_with("t-") && f.name.ends_with(".gbr"))
    );
    assert!(built.files.iter().all(|f| !f.bytes.is_empty()));
}

#[test]
fn nc_drill_makes_drill_files() {
    let built = build(fixture_board(), OutputKind::NcDrill, false).expect("built");
    let drills: Vec<_> = built.files.iter().filter(|f| f.kind == "drill").collect();
    assert!(!drills.is_empty());
    assert!(drills.iter().all(|f| f.name.ends_with(".drl")));
}

#[test]
fn pick_and_place_makes_the_centroid_csv() {
    let built = build(fixture_board(), OutputKind::PickAndPlace, false).expect("built");
    assert!(names(&built).contains(&"t-centroid.csv"));
}

#[test]
fn test_points_make_the_ipc_netlist() {
    let built = build(fixture_board(), OutputKind::TestPoints, false).expect("built");
    assert!(names(&built).contains(&"t-netlist.ipc"));
}

#[test]
fn ipc2581_makes_the_xml() {
    let built = build(fixture_board(), OutputKind::Ipc2581, false).expect("built");
    assert!(names(&built).contains(&"t-ipc2581.xml"));
}

#[test]
fn odb_is_one_archive_or_a_folder_tree() {
    let archive = build(fixture_board(), OutputKind::Odb, false).expect("archive");
    assert!(names(&archive).contains(&"t-odb.tar"));
    let folder = build(fixture_board(), OutputKind::Odb, true).expect("folder");
    let odb: Vec<_> = folder.files.iter().filter(|f| f.kind == "odb").collect();
    assert!(!odb.is_empty());
    assert!(odb.iter().all(|f| f.name.starts_with("t-odb/")));
}

#[test]
fn the_documents_kinds_make_no_fabrication_file_but_check_the_board() {
    let built = build(fixture_board(), OutputKind::Step, false).expect("built");
    assert!(built.files.is_empty());
    assert_eq!(built.name, "t");
    let refused = build(empty_board(), OutputKind::Step, false);
    assert_eq!(
        refused.err(),
        Some(BuildProblem::Refused(FabError::NoOutline))
    );
}

#[test]
fn a_board_without_an_outline_is_a_problem_as_data() {
    let problem = build(empty_board(), OutputKind::Gerber, false).err();
    assert_eq!(problem, Some(BuildProblem::Refused(FabError::NoOutline)));
    assert_eq!(check_job(&empty_board(), "x"), Err(FabError::NoOutline));
}

#[test]
fn the_other_kinds_set_no_flag() {
    for kind in [
        OutputKind::SchematicPdf,
        OutputKind::SchematicPng,
        OutputKind::Bom,
        OutputKind::Netlist,
    ] {
        let kinds = kinds_of(kind, false);
        assert!(
            !kinds.has_fab_files() && !kinds.step && !kinds.assembly_pdf,
            "{kind:?}"
        );
    }
}

#[test]
fn a_variant_is_refused_where_parts_are_listed() {
    let refused = variant_refusal(OutputKind::Ipc2581, "Fab", "Pilot").expect("refused");
    assert_eq!(
        refused,
        "Fab: the board writer does not apply variants yet, so it cannot write variant Pilot"
    );
    for kind in [OutputKind::PickAndPlace, OutputKind::Odb, OutputKind::Step] {
        assert!(lists_parts(kind), "{kind:?}");
        assert!(variant_refusal(kind, "x", "Pilot").is_some(), "{kind:?}");
    }
}

#[test]
fn the_base_variant_and_the_partless_kinds_are_not_refused() {
    assert_eq!(variant_refusal(OutputKind::Odb, "x", "Base"), None);
    for kind in [
        OutputKind::Gerber,
        OutputKind::NcDrill,
        OutputKind::TestPoints,
    ] {
        assert!(!lists_parts(kind), "{kind:?}");
        assert_eq!(variant_refusal(kind, "x", "Pilot"), None, "{kind:?}");
    }
}
