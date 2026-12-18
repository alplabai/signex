//! #4046 through Update PCB: a board laid out while a local net label and a
//! same-name power port were two nets gets their join as changes to review,
//! read from the shared fixture (`signex_net::join_cases`) by the stitcher
//! Update PCB runs.

use signex_net::join_cases::label_port_join::{GND, R1, R2, R3, one_sheet_project};
use signex_types::net::{NetId, Netlist};
use signex_types::pcb::PcbBoard;

use super::fixture::*;
use super::net_tests::{execute, net_of, number_of, pad_key};
use super::*;

/// The name the netlist gave the local labels' net before #4046.
const TWIN: &str = "GND_3";

fn parts() -> Vec<EcoPart> {
    vec![
        part("R1", &[R1.as_u128()], "1k", Ok(r0603())),
        part("R2", &[R2.as_u128()], "1k", Ok(r0603())),
        part("R3", &[R3.as_u128()], "1k", Ok(r0603())),
    ]
}

fn placed() -> PcbBoard {
    board(vec![
        board_fp(0xa1, "R1", "1k", &[R1.as_u128()], &r0603(), (10.0, 10.0)),
        board_fp(0xa2, "R2", "1k", &[R2.as_u128()], &r0603(), (20.0, 10.0)),
        board_fp(0xa3, "R3", "1k", &[R3.as_u128()], &r0603(), (30.0, 10.0)),
    ])
}

/// What Update PCB reads now: the project stitcher over sheet A.
fn joined() -> Netlist {
    signex_net::build_project_netlist(&one_sheet_project().graph()).netlist
}

/// [`joined`] as it was before #4046: R2.2 and R3.2, on the local labels,
/// a net of their own.
fn split() -> Netlist {
    let mut netlist = joined();
    let at = (netlist.nets.iter())
        .position(|n| n.name == GND)
        .expect("a GND net");
    let terminals = std::mem::take(&mut netlist.nets[at].terminals);
    let (labelled, kept): (Vec<_>, Vec<_>) = terminals
        .into_iter()
        .partition(|t| t.pin == "2" && (t.symbol == R2 || t.symbol == R3));
    netlist.nets[at].terminals = kept;
    let mut twin = netlist.nets[at].clone();
    twin.id = NetId(netlist.nets.len() as u32 + 1);
    twin.name = TWIN.to_string();
    twin.terminals = labelled;
    netlist.nets.push(twin);
    netlist
}

#[test]
fn update_pcb_lists_the_join_of_a_local_label_and_its_port_for_review() {
    let mut design = Design::new(placed(), parts(), split());
    let list = design.diff();
    execute(&mut design, &list);
    assert_eq!(net_of(&design.board, "R2", "2"), Some(TWIN));
    assert!(design.diff().rows.is_empty(), "synced to the split nets");

    // Net sync keeps the board net holding most of the joined pads (the
    // twin, two of three), renames it GND and removes the old GND net.
    design.netlist = joined();
    let gnd = number_of(&design.board, GND);
    let twin = number_of(&design.board, TWIN);
    let list = design.diff();
    let pad_row = |reference: &str| {
        let row = list
            .row(&pad_key(&design.board, reference, "2"))
            .unwrap_or_else(|| panic!("no row for {reference}.2: {}", report_text(&list)));
        &row.change
    };
    for reference in ["R2", "R3"] {
        assert!(
            matches!(
                pad_row(reference),
                EcoChange::PadNet { from: Some(f), to: Some(t), .. }
                    if f.number == twin && f.name == TWIN && t.number == twin && t.name == GND
            ),
            "{}",
            report_text(&list)
        );
    }
    assert!(
        matches!(
            pad_row("R1"),
            EcoChange::PadNet { from: Some(f), to: Some(t), .. }
                if f.number == gnd && f.name == GND && t.number == twin && t.name == GND
        ),
        "{}",
        report_text(&list)
    );
    let renamed = list.row(&EcoKey::RenameNet(twin)).map(|row| &row.change);
    assert!(
        matches!(
            renamed,
            Some(EcoChange::RenameNet { from, to, .. }) if from == TWIN && to == GND
        ),
        "{}",
        report_text(&list)
    );
    assert!(
        list.row(&EcoKey::RemoveNet(gnd)).is_some(),
        "{}",
        report_text(&list)
    );

    execute(&mut design, &list);
    for reference in ["R1", "R2", "R3"] {
        assert_eq!(net_of(&design.board, reference, "2"), Some(GND));
    }
    assert!(!design.board.nets.iter().any(|n| n.name == TWIN));
}
