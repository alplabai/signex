//! #2576: a via's IPC-4761 protection reaches the fabrication files that
//! carry it: the drill file names it per tool (X2 `ViaDrill`), the drill
//! table in its own column, IPC-2581 as a set attribute and ODB++ as a hole
//! attribute. A board with only open vias writes what it wrote before.

use signex_types::pcb::{PcbBoard, ViaAttributes};
use signex_types::pcb_via_protection::Ipc4761;

use super::fixture::{fixture_board, p};
use super::{FabExtras, file, generated};

/// The fixture board with a second through via of the same drill, filled
/// and capped (type VII).
fn board_with_capped_via() -> PcbBoard {
    let mut board = fixture_board();
    let mut capped = board.vias[0].clone();
    capped.uuid = uuid::Uuid::from_u128(41);
    capped.position = p(17.0, 5.0);
    capped.attributes = Ipc4761::VII
        .preset()
        .expect("VII has settings")
        .applied_to(ViaAttributes::default());
    board.vias.push(capped);
    board
}

#[test]
fn the_drill_file_gives_protected_vias_their_own_tool_with_the_type() {
    let set = generated(&board_with_capped_via());
    let pth = file(&set, "fab-pth.drl").expect("plated through file");
    assert!(
        pth.contains("; #@! TA.AperFunction,ViaDrill,VII\nT"),
        "{pth}"
    );
    assert!(pth.contains("; #@! TD\n"), "{pth}");
    let tools = pth
        .lines()
        .filter(|l| l.starts_with('T') && l.contains('C'));
    let sizes: Vec<&str> = tools.collect();
    assert!(
        sizes.iter().filter(|t| t.ends_with("C0.300")).count() == 2,
        "the open and the capped via of one size are two tools: {pth}"
    );
    let table = file(&set, "fab-drill-table.csv").expect("drill table");
    assert!(
        table.starts_with("File,Tool,Diameter (mm),Holes,Slots,IPC-4761\n"),
        "{table}"
    );
    assert!(table.contains(",0.300,1,0,VII\n"), "{table}");
    assert!(table.contains(",0.300,1,0,\n"), "the open via: {table}");
}

#[test]
fn a_board_with_open_vias_keeps_its_drill_file_and_table() {
    let set = generated(&fixture_board());
    let pth = file(&set, "fab-pth.drl").expect("plated through file");
    assert!(!pth.contains("ViaDrill"), "{pth}");
    let table = file(&set, "fab-drill-table.csv").expect("drill table");
    assert!(
        table.starts_with("File,Tool,Diameter (mm),Holes,Slots\n"),
        "{table}"
    );
}

#[test]
fn ipc2581_puts_protected_holes_in_a_set_named_by_their_type() {
    let set = generated(&board_with_capped_via());
    let xml = file(&set, "fab-ipc2581.xml").expect("the IPC-2581 file");
    assert!(
        xml.contains(r#"<NonstandardAttribute name="IPC-4761" value="VII" type="STRING"/>"#),
        "{xml}"
    );
    let open = generated(&fixture_board());
    let xml = file(&open, "fab-ipc2581.xml").expect("the IPC-2581 file");
    assert!(!xml.contains("IPC-4761"), "{xml}");
}

#[test]
fn odb_marks_protected_holes_with_the_declared_option() {
    let board = board_with_capped_via();
    let job = super::odb::job(&board, &FabExtras::of_board(&board), "fab");
    let userattr = &job["misc/userattr"];
    assert!(userattr.starts_with("UNITS=MM\nOPTION {\n"), "{userattr}");
    assert!(userattr.contains("NAME=ipc_4761\n"), "{userattr}");
    assert!(
        userattr.contains("OPTIONS=I-a;I-b;II;III-a;III-b;IV-a;IV-b;V;VI-a;VI-b;VII\n"),
        "{userattr}"
    );
    let drill = &job["steps/pcb/layers/drill_pth/features"];
    assert!(drill.contains("@0 ipc_4761\n"), "{drill}");
    assert!(
        drill.contains(";0=10\n"),
        "VII is the eleventh option: {drill}"
    );
    let open = fixture_board();
    let job = super::odb::job(&open, &FabExtras::of_board(&open), "fab");
    assert!(!job.contains_key("misc/userattr"));
}

/// The fixture board with its via tented on both sides and a second via
/// of the same drill tented on the top: tenting only, the data boards had
/// before #2576 (stored since #2378).
fn board_with_tented_vias() -> PcbBoard {
    let mut board = fixture_board();
    let mut top_only = board.vias[0].clone();
    top_only.uuid = uuid::Uuid::from_u128(42);
    top_only.position = p(17.0, 5.0);
    top_only.attributes.top.tented = true;
    top_only.attributes.bottom.tented = false;
    board.vias[0].attributes.top.tented = true;
    board.vias[0].attributes.bottom.tented = true;
    board.vias.push(top_only);
    board
}

/// Review M2 (Caner, 2026-11-29): tenting alone (I-a / I-b) writes nothing
/// new. The drill file and drill table equal those of the same vias left
/// open, and no IPC-4761 word, column, IPC-2581 set or ODB++ attribute is
/// written: a board without fill, plug or cap data keeps its fab outputs.
#[test]
fn a_tented_only_board_writes_its_fab_outputs_as_before() {
    let tented = board_with_tented_vias();
    let mut open = tented.clone();
    for via in &mut open.vias {
        via.attributes.top.tented = false;
        via.attributes.bottom.tented = false;
    }
    let tented_set = generated(&tented);
    let open_set = generated(&open);
    for name in ["fab-pth.drl", "fab-drill-table.csv"] {
        let with = file(&tented_set, name).expect("the tented board's file");
        let without = file(&open_set, name).expect("the open board's file");
        assert_eq!(with, without, "{name}");
    }
    let pth = file(&tented_set, "fab-pth.drl").expect("plated through file");
    assert!(!pth.contains("ViaDrill"), "{pth}");
    let table = file(&tented_set, "fab-drill-table.csv").expect("drill table");
    assert!(!table.contains("IPC-4761"), "{table}");
    let xml = file(&tented_set, "fab-ipc2581.xml").expect("the IPC-2581 file");
    assert!(!xml.contains("IPC-4761"), "{xml}");
    let job = super::odb::job(&tented, &FabExtras::of_board(&tented), "fab");
    assert!(!job.contains_key("misc/userattr"));
    let drill = &job["steps/pcb/layers/drill_pth/features"];
    assert!(!drill.contains("ipc_4761"), "{drill}");
}
