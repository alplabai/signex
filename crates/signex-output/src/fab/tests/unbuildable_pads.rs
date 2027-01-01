//! #4288: a pad whose shape cannot be built (a custom pad with no outline,
//! made in memory) refuses every output that draws or places pads, and the
//! refusal names the pad. Before, the images left the pad out and only
//! counted it as one item skipped.

use signex_i18n_ids::{Arg, Translatable, ids};
use signex_types::output_job::GerberSettings;
use signex_types::pcb::{Pad, PadShape, PadType, PcbBoard};
use signex_types::pcb_pad_shape::PadShapeFault;
use signex_types::pcb_panel::BoardPanel;
use signex_types::project::FabOutputKinds;
use uuid::Uuid;

use super::fixture::{fixture_board, p, pad};
use super::{FabError, FabExtras, FabOptions, FabSet};
use crate::fab::{BuildProblem, BuildRequest, OdbForm, build_files, generate, refused_message};
use signex_drc::UnbuildablePad;

const PAD: u128 = 4288;

/// A custom pad numbered `number` whose outline holds no corner.
fn outline_less(number: &str) -> Pad {
    Pad {
        uuid: Uuid::from_u128(PAD),
        ..pad(
            number,
            PadType::Smd,
            PadShape::Custom,
            p(3.0, 0.0),
            p(1.0, 1.0),
            &["TopCopper", "TopSolderMask", "TopPaste"],
        )
    }
}

/// The fixture board with pad 3 of R1 a custom pad with no outline.
fn with_outline_less_pad() -> PcbBoard {
    let mut board = fixture_board();
    let r1 = (board.footprints.iter_mut())
        .find(|f| f.reference == "R1")
        .expect("R1");
    r1.pads.push(outline_less("3"));
    board
}

fn generated(board: &PcbBoard, options: &FabOptions) -> Result<FabSet, FabError> {
    generate(board, &FabExtras::of_board(board), options)
}

/// Only the output `pick` sets.
fn only(pick: fn(&mut FabOptions)) -> FabOptions {
    let mut options = FabOptions {
        gerber: false,
        drill: false,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: None,
        ..FabOptions::all("fab")
    };
    pick(&mut options);
    options
}

fn r1_pad_3() -> UnbuildablePad {
    UnbuildablePad {
        pad: Uuid::from_u128(PAD),
        designator: Some("R1".into()),
        number: "3".into(),
        fault: PadShapeFault::OutlineTooFewCorners,
    }
}

#[test]
fn a_custom_pad_without_an_outline_refuses_the_outputs_and_is_named() {
    let board = with_outline_less_pad();
    let refused = generated(&board, &FabOptions::all("fab"));
    assert_eq!(refused, Err(FabError::PadsUnbuildable(vec![r1_pad_3()])));
    let message = refused_message(&refused.expect_err("refused"));
    assert_eq!(message.id(), ids::FAB_OUTPUTS_PADS_UNBUILDABLE);
    let named = Translatable::new(ids::DRC_NOTE_PAD_UNBUILDABLE_ITEM)
        .arg("pad", Uuid::from_u128(PAD).to_string())
        .arg("number", "3")
        .arg("designator", "R1")
        .arg(
            "fault",
            Translatable::new(ids::SKETCH_WARNING_FAULT_OUTLINE_TOO_FEW_CORNERS),
        );
    assert_eq!(
        message.args(),
        [("count", Arg::from(1_usize)), ("pads", Arg::from(named))]
    );
}

#[test]
fn a_free_pad_without_an_outline_is_named_by_its_id() {
    let mut board = fixture_board();
    board.free.pads.push(outline_less("1"));
    let refused = generated(&board, &FabOptions::all("fab"));
    let want = UnbuildablePad {
        designator: None,
        number: "1".into(),
        ..r1_pad_3()
    };
    assert_eq!(refused, Err(FabError::PadsUnbuildable(vec![want])));
    let message = refused_message(&refused.expect_err("refused"));
    let named = Translatable::new(ids::DRC_NOTE_FREE_PAD_UNBUILDABLE_ITEM)
        .arg("pad", Uuid::from_u128(PAD).to_string())
        .arg("number", "1")
        .arg("designator", "")
        .arg(
            "fault",
            Translatable::new(ids::SKETCH_WARNING_FAULT_OUTLINE_TOO_FEW_CORNERS),
        );
    let pads = message.args().into_iter().find(|(name, _)| *name == "pads");
    assert_eq!(pads, Some(("pads", Arg::from(named))));
}

#[test]
fn each_output_that_draws_or_places_pads_is_refused_and_the_others_are_not() {
    let board = with_outline_less_pad();
    let refusing: [fn(&mut FabOptions); 4] = [
        |o| o.gerber = true,
        |o| o.test_netlist = true,
        |o| o.ipc2581 = true,
        |o| o.odb = Some(OdbForm::Archive),
    ];
    for pick in refusing {
        let options = only(pick);
        let refused = generated(&board, &options);
        assert_eq!(
            refused,
            Err(FabError::PadsUnbuildable(vec![r1_pad_3()])),
            "{options:?}"
        );
    }
    // The drill files and the pick-and-place file read no pad shape.
    let writing: [fn(&mut FabOptions); 2] = [|o| o.drill = true, |o| o.centroid = true];
    for pick in writing {
        let options = only(pick);
        assert!(generated(&board, &options).is_ok(), "{options:?}");
    }
}

#[test]
fn a_board_whose_pads_all_build_is_not_refused() {
    let board = fixture_board();
    assert!(generated(&board, &FabOptions::all("fab")).is_ok());
}

/// A whole-panel set names the pad once, by the board's own id, not once
/// per copy (as a failed pour is, #4012).
#[test]
fn a_panel_refusal_names_the_pad_of_the_board_once() {
    let mut board = with_outline_less_pad();
    board.options.panel = Some(BoardPanel::default());
    let kinds = FabOutputKinds::default();
    let gerber = GerberSettings::default();
    let request = BuildRequest {
        kinds: &kinds,
        name: "fab",
        whole_panel: true,
        designator_standard: None,
        gerber: &gerber,
        edge_gaps: &pcb_geom::EdgeGaps::none(),
        drc: &signex_types::output_job::DrcStatus::NotChecked,
    };
    let refused = build_files(board, &request).err();
    let want = FabError::PadsUnbuildable(vec![r1_pad_3()]);
    assert_eq!(refused, Some(BuildProblem::Refused(want)));
}

/// A part with no designator is named by its id, which each panel copy
/// changes: the refusal still names the board's own part, once.
#[test]
fn a_panel_refusal_names_a_part_without_a_designator_by_its_own_id_once() {
    let mut board = with_outline_less_pad();
    let r1 = (board.footprints.iter_mut())
        .find(|f| f.reference == "R1")
        .expect("R1");
    r1.reference = String::new();
    let part = r1.uuid;
    board.options.panel = Some(BoardPanel::default());
    let kinds = FabOutputKinds::default();
    let gerber = GerberSettings::default();
    let request = BuildRequest {
        kinds: &kinds,
        name: "fab",
        whole_panel: true,
        designator_standard: None,
        gerber: &gerber,
        edge_gaps: &pcb_geom::EdgeGaps::none(),
        drc: &signex_types::output_job::DrcStatus::NotChecked,
    };
    let refused = build_files(board, &request).err();
    let want = FabError::PadsUnbuildable(vec![UnbuildablePad {
        designator: Some(part.to_string()),
        ..r1_pad_3()
    }]);
    assert_eq!(refused, Some(BuildProblem::Refused(want)));
}
