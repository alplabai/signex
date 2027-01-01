use std::path::PathBuf;

use signex_output::fab::{FabError, FabOptions};
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::{
    BoardNote, FabOutput, FabOutputKinds, FabOutputsState, FabProblem, fab_options,
    write_fab_outputs,
};

fn board(outline: &[(f64, f64)]) -> PcbBoard {
    let mut board: PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": Uuid::nil() })).expect("a board");
    board.outline = outline.iter().map(|&(x, y)| Point::new(x, y)).collect();
    board
}

#[test]
fn a_new_dialog_writes_everything_named_after_the_board_beside_it() {
    let path = PathBuf::from("projects").join("main.snxpcb");
    let state = FabOutputsState::new(path, "main.snxpcb".into());
    assert_eq!(state.name, "main");
    assert_eq!(state.kinds, FabOutputKinds::default());
    assert_eq!(
        fab_options(&state.kinds, &state.name),
        FabOptions::all("main")
    );
    assert!(state.kinds.assembly_pdf, "the assembly PDF by default");
    assert!(!state.kinds.assembly_svg && !state.kinds.step, "asked for");
    assert_eq!(
        PathBuf::from(&state.folder),
        PathBuf::from("projects").join("fabrication")
    );
    assert!(state.can_generate(&state.kinds));
    assert!(state.notes().is_empty());
}

#[test]
fn generate_needs_a_kind_a_name_and_a_folder_and_no_write_in_flight() {
    let mut state = FabOutputsState::new(PathBuf::from("b.snxpcb"), "b".into());
    let mut kinds = FabOutputKinds::default();
    for kind in FabOutput::ALL {
        if kind.is_on(&kinds) {
            kind.toggle(&mut kinds);
        }
        assert!(!kind.is_on(&kinds));
    }
    assert!(!state.can_generate(&kinds), "no kind chosen");
    for kind in FabOutput::ALL {
        kind.toggle(&mut kinds);
        assert!(state.can_generate(&kinds), "{kind:?} alone is enough");
        kind.toggle(&mut kinds);
    }
    FabOutput::Drill.toggle(&mut kinds);
    assert!(state.can_generate(&kinds));
    state.folder = "  ".into();
    assert!(!state.can_generate(&kinds), "no folder");
    state.folder = "out".into();
    state.name = String::new();
    assert!(!state.can_generate(&kinds), "no name");
    state.name = "b".into();
    state.writing = Some(1);
    assert!(!state.can_generate(&kinds), "a write in flight");
}

#[test]
fn the_job_writes_every_file_and_creates_the_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("nested").join("out");
    let board = board(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
    let written = write_fab_outputs(&board, &FabOptions::all("b"), &folder).expect("written");
    assert_eq!(written.folder, folder);
    assert!(!written.files.is_empty());
    for name in &written.files {
        assert!(folder.join(name).is_file(), "{name}");
    }
}

#[test]
fn a_pour_and_a_solid_region_are_copper_in_the_gerber_with_no_note() {
    let tmp = tempfile::tempdir().unwrap();
    let mut board = board(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
    let zone = |id: u128,
                net: u32,
                name: &str,
                layer: &str,
                fill: &str,
                ring: &[(f64, f64)]|
     -> signex_types::pcb::Zone {
        let outline: Vec<_> = ring
            .iter()
            .map(|&(x, y)| serde_json::json!({"x": x, "y": y}))
            .collect();
        serde_json::from_value(serde_json::json!({
            "uuid": Uuid::from_u128(id), "net": net, "net_name": name, "layer": layer,
            "outline": outline, "fill_type": fill
        }))
        .expect("a zone")
    };
    let square = [(1.0, 1.0), (9.0, 1.0), (9.0, 9.0), (1.0, 9.0)];
    board.zones = vec![
        zone(0x80, 1, "GND", "TopCopper", "pour", &square),
        zone(0x81, 2, "VCC", "BottomCopper", "solid", &square),
    ];
    let written = write_fab_outputs(&board, &FabOptions::all("b"), tmp.path()).expect("written");
    assert!(written.notes.is_empty(), "{:?}", written.notes);
    let top = std::fs::read_to_string(tmp.path().join("b-copper-l1-top.gbr")).unwrap();
    assert!(top.contains("%TO.N,GND*%\nG36*"), "the pour's fill: {top}");
    let bottom = std::fs::read_to_string(tmp.path().join("b-copper-l2-bottom.gbr")).unwrap();
    assert!(
        bottom.contains("%TO.N,VCC*%\nG36*"),
        "the solid region: {bottom}"
    );
}

#[test]
fn a_refused_board_creates_no_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("out");
    let result = write_fab_outputs(&board(&[]), &FabOptions::all("b"), &folder);
    assert_eq!(result, Err(FabProblem::Refused(FabError::NoOutline)));
    assert!(!folder.exists());
}

/// #4012: Generate refuses a board with a pour whose fill could not be
/// computed, writes nothing, and its line names the pour and the reason.
#[test]
fn a_pour_whose_fill_failed_refuses_generate_and_is_named() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("out");
    let mut board = board(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
    board.zones = vec![
        serde_json::from_value(serde_json::json!({
            "uuid": Uuid::from_u128(0x80), "net": 1, "layer": "TopCopper",
            "fill_type": "pour", "fill_mode": "hatched",
            "hatch_width": 0.000_001, "hatch_gap": 0.000_001,
            "outline": [{"x": 1.0, "y": 1.0}, {"x": 9.0, "y": 1.0}, {"x": 9.0, "y": 9.0}],
        }))
        .expect("a pour"),
    ];
    let result = write_fab_outputs(&board, &FabOptions::all("b"), &folder);
    let failed = pcb_geom::FailedFill {
        zone: Uuid::from_u128(0x80),
        why: pcb_geom::Unfilled::Hatch,
    };
    let problem = FabProblem::Refused(FabError::PourFillsFailed(vec![failed]));
    assert_eq!(result, Err(problem.clone()));
    assert!(!folder.exists());
    let i18n = signex_i18n::I18n::new(&signex_i18n::LanguagePref::Locale("en-US".into()));
    let line = super::problem_text(&problem, &i18n).into_string();
    assert!(line.contains(&Uuid::from_u128(0x80).to_string()), "{line}");
    assert!(line.contains("hatch"), "{line}");
}

#[test]
fn older_files_of_the_same_stem_are_reported_and_left_in_place() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().to_path_buf();
    let board = board(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
    let first = write_fab_outputs(&board, &FabOptions::all("b"), &folder).expect("written");
    assert!(first.stale.is_empty(), "{:?}", first.stale);
    std::fs::write(folder.join("b-copper-l3-inner2.gbr"), "old").unwrap();
    std::fs::write(folder.join("b-readme.txt"), "not a fabrication file").unwrap();
    std::fs::write(folder.join("other-pth.drl"), "another stem").unwrap();
    let options = FabOptions {
        centroid: false,
        ipc2581: false,
        odb: None,
        ..FabOptions::all("b")
    };
    let second = write_fab_outputs(&board, &options, &folder).expect("written");
    assert_eq!(
        second.stale,
        [
            "b-centroid.csv",
            "b-copper-l3-inner2.gbr",
            "b-ipc2581.xml",
            "b-odb.tar"
        ]
    );
    assert!(
        folder.join("b-copper-l3-inner2.gbr").is_file(),
        "never deleted"
    );
}

/// Only files are leftovers: a folder or a link with a leftover's name is
/// not one.
#[test]
fn a_folder_or_a_link_named_like_an_older_file_is_not_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("out");
    let board = board(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
    std::fs::create_dir_all(folder.join("b-folder.gbr")).unwrap();
    std::fs::write(folder.join("b-old.gbr"), "old").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(folder.join("b-old.gbr"), folder.join("b-link.gbr")).unwrap();

    let written = write_fab_outputs(&board, &FabOptions::all("b"), &folder).expect("written");

    assert_eq!(written.stale, ["b-old.gbr"]);
}

#[test]
fn a_set_with_notes_or_stale_files_is_a_warning_in_messages() {
    let i18n = signex_i18n::I18n::new(&signex_i18n::LanguagePref::Locale("en-US".into()));
    let clean = super::FabWritten {
        files: vec!["b-job.gbrjob".into()],
        folder: PathBuf::from("out"),
        notes: Vec::new(),
        board_notes: Vec::new(),
        stale: Vec::new(),
        drc: super::tests_dialog::passed_drc(),
    };
    let (line, is_warning) = super::written_message(&clean, &i18n);
    assert!(!is_warning, "{line}");
    let model = super::FabWritten {
        board_notes: vec![BoardNote::ModelUnread {
            source: "lib:fp@1".into(),
            why: "not found".into(),
        }],
        ..clean.clone()
    };
    let (line, is_warning) = super::written_message(&model, &i18n);
    assert!(is_warning, "{line}");
    assert!(line.contains("lib:fp@1"), "{line}");
    let zones = super::FabWritten {
        notes: vec![signex_output::fab::FabNote::ZonesNotFilled { count: 2 }],
        ..clean.clone()
    };
    let (line, is_warning) = super::written_message(&zones, &i18n);
    assert!(is_warning);
    assert!(line.contains(&super::note_text(zones.notes[0].clone(), &i18n).into_string()));
    let stale = super::FabWritten {
        stale: vec!["b-npth.drl".into()],
        ..clean
    };
    let (line, is_warning) = super::written_message(&stale, &i18n);
    assert!(is_warning);
    assert!(line.contains("b-npth.drl"), "{line}");
}

/// #4259: the board's own design rule check is said with every set: in
/// the banner when it passed, as a warning note and a warning Messages line
/// when it failed or did not run.
#[test]
fn the_design_rule_check_status_is_said_and_warns_unless_it_passed() {
    use signex_types::output_job::{CheckedDrc, DrcCounts, DrcStatus};
    let i18n = signex_i18n::I18n::en_us();
    let plain = |s: String| s.replace(['\u{2068}', '\u{2069}'], "");
    let passed = super::FabWritten {
        files: vec!["b-job.gbrjob".into()],
        folder: PathBuf::from("out"),
        notes: Vec::new(),
        board_notes: Vec::new(),
        stale: Vec::new(),
        drc: super::tests_dialog::passed_drc(),
    };
    let (line, is_warning) = super::written_message(&passed, &i18n);
    assert!(!is_warning, "{line}");
    assert!(plain(line).contains("design rule check passed"));
    assert!(super::outcome_notes(&passed, &i18n).is_empty(), "no note");

    let DrcStatus::Checked(CheckedDrc { rules, .. }) = super::tests_dialog::passed_drc() else {
        unreachable!("a check")
    };
    let counts = DrcCounts {
        errors: 3,
        warnings: 1,
        not_checked: 2,
        waived: 4,
    };
    let failing = super::FabWritten {
        drc: DrcStatus::Checked(CheckedDrc {
            counts,
            rules: rules.clone(),
        }),
        ..passed.clone()
    };
    let (line, is_warning) = super::written_message(&failing, &i18n);
    assert!(is_warning, "{line}");
    let line = plain(line);
    for said in [
        "failed",
        "3 error",
        "1 warning",
        "2 item",
        "4 finding(s) waived",
    ] {
        assert!(line.contains(said), "{said}: {line}");
    }
    let notes = super::outcome_notes(&failing, &i18n);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].0, super::NoteSeverity::Warning);

    // #4536 review points 1 and 3: every error waived still passes, and the
    // dialog and Messages say the waived count and what passed means.
    let waived = DrcCounts {
        waived: 2,
        ..DrcCounts::default()
    };
    let all_waived = super::FabWritten {
        drc: DrcStatus::Checked(CheckedDrc {
            counts: waived,
            rules,
        }),
        ..passed.clone()
    };
    let (line, is_warning) = super::written_message(&all_waived, &i18n);
    assert!(!is_warning, "{line}");
    let line = plain(line);
    for said in [
        "design rule check passed",
        "no errors in the rules this version evaluated",
        "2 finding(s) waived",
    ] {
        assert!(line.contains(said), "{said}: {line}");
    }
    let banner = super::drc_text(&all_waived, &i18n).expect("a job file");
    assert!(
        plain(banner.into_string()).contains("2 finding(s) waived"),
        "the dialog says it"
    );

    let unchecked = super::FabWritten {
        drc: DrcStatus::NotChecked,
        ..passed
    };
    let (line, is_warning) = super::written_message(&unchecked, &i18n);
    assert!(is_warning, "{line}");
    assert!(plain(line).contains("not checked"));
    assert_eq!(super::outcome_notes(&unchecked, &i18n).len(), 1);
}

/// #4259: Generate's job states the board's last check as
/// `last_drc_status` gives it: the check while the board is as it saw it.
#[test]
fn generate_states_the_board_last_check() {
    use crate::app::handlers::last_drc_status;
    use crate::app::handlers::pcb_drc_status_tests::{app_with_board, checked, clearance};
    use signex_types::output_job::DrcStatus;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), "board.snxpcb", true);
    let state = super::FabOutputsState::new(path.clone(), "board".into());
    let board = app
        .document_state
        .pcb_board(&path)
        .expect("the board")
        .clone();
    let job = app.generate_job(&state, state.kinds, (board.clone(), Default::default()));
    assert_eq!(job.drc, DrcStatus::NotChecked, "never checked");

    checked(&mut app, &path, vec![clearance(1)]);
    let job = app.generate_job(&state, state.kinds, (board, Default::default()));

    assert!(matches!(job.drc, DrcStatus::Checked(_)), "{:?}", job.drc);
    assert_eq!(job.drc, last_drc_status(&app, &path));
}

/// #4259: a set of assembly documents only writes no job file, so it says
/// nothing of the design rule check and is no warning for it.
#[test]
fn a_set_with_no_job_file_says_nothing_of_the_check() {
    use signex_types::output_job::DrcStatus;
    let i18n = signex_i18n::I18n::en_us();
    let documents = super::FabWritten {
        files: vec!["b-assembly.pdf".into(), "b.step".into()],
        folder: PathBuf::from("out"),
        notes: Vec::new(),
        board_notes: Vec::new(),
        stale: Vec::new(),
        drc: DrcStatus::NotChecked,
    };
    let (line, is_warning) = super::written_message(&documents, &i18n);
    assert!(!is_warning, "{line}");
    assert!(!line.contains("design rule check"), "{line}");
    assert!(!line.contains("not checked"), "{line}");
    assert!(super::outcome_notes(&documents, &i18n).is_empty());
    assert!(super::drc_text(&documents, &i18n).is_none());
    assert!(documents.stated_drc().is_none());
}

#[test]
fn the_odb_box_picks_the_folder_or_the_archive_and_unticked_writes_none() {
    let mut kinds = FabOutputKinds::default();
    let form = |k: &FabOutputKinds| fab_options(k, "b").odb;
    assert_eq!(form(&kinds), Some(signex_output::fab::OdbForm::Archive));
    kinds.odb_folder = true;
    assert_eq!(form(&kinds), Some(signex_output::fab::OdbForm::Directory));
    FabOutput::Odb.toggle(&mut kinds);
    assert_eq!(form(&kinds), None);
}

#[test]
fn only_the_documents_ticked_is_not_a_fabrication_set() {
    let mut kinds = FabOutputKinds::default();
    for kind in FabOutput::ALL {
        if kind.is_on(&kinds) {
            kind.toggle(&mut kinds);
        }
    }
    FabOutput::Step.toggle(&mut kinds);
    assert!(!kinds.has_fab_files());
    FabOutput::Ipc2581.toggle(&mut kinds);
    assert!(kinds.has_fab_files());
}

/// #2883: a copper drawing the conversion refuses is left out of the
/// Gerber, and the Messages line names it, its layer and why.
#[test]
fn a_copper_drawing_left_out_of_the_gerber_is_named_in_messages() {
    let tmp = tempfile::tempdir().unwrap();
    let mut board = board(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
    let drawing = |id: u128, kind: &str, rim_x: f64| signex_types::pcb::BoardGraphic {
        uuid: Uuid::from_u128(id),
        graphic_type: kind.into(),
        layer: "TopCopper".into(),
        width: 0.2,
        start: Some(Point::new(2.0, 2.0)),
        end: Some(Point::new(rim_x, 2.0)),
        center: Some(Point::new(5.0, 5.0)),
        radius: 1.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        locked: false,
        end_cap: Default::default(),
        filled: false,
    };
    board.graphics.push(drawing(0x90, "line", 8.0));
    board.graphics.push(drawing(0x91, "circle", f64::NAN));
    let options = FabOptions {
        drill: false,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: None,
        ..FabOptions::all("b")
    };
    let written = write_fab_outputs(&board, &options, tmp.path()).expect("written");
    let top = std::fs::read_to_string(tmp.path().join("b-copper-l1-top.gbr")).unwrap();
    assert!(
        top.contains("X8000000Y-2000000D01*"),
        "the good line: {top}"
    );
    assert!(
        !top.lines().any(|l| l.contains('I') && l.ends_with("D01*")),
        "no circle: {top}"
    );
    let i18n = signex_i18n::I18n::new(&signex_i18n::LanguagePref::Locale("en-US".into()));
    let (line, is_warning) = super::written_message(&written, &i18n);
    assert!(is_warning, "{line}");
    let id = Uuid::from_u128(0x91).to_string();
    let layer = crate::pcb_canvas::layer_style::copper_name(
        &i18n,
        &board.copper_order(),
        signex_types::pcb_layer::CopperLayer::Top,
    )
    .into_string();
    assert_eq!(layer, "L1 (Top)", "#2569: the note names the stack layer");
    for part in [
        "The copper circle",
        id.as_str(),
        layer.as_str(),
        "graphic.radius",
    ] {
        assert!(line.contains(part), "{part} in {line}");
    }
    assert!(!line.contains(&Uuid::from_u128(0x90).to_string()), "{line}");
}

/// #2912: a footprint's copper drawing left out of the copper is named in
/// the export warnings by its footprint's designator, its place among the
/// drawings (the `<footprint>/graphic/<n>` id the DRC uses) and its layer.
#[test]
fn a_footprint_copper_drawing_left_out_is_named_in_the_export_warnings() {
    use signex_output::fab::{DrawnCopperFault, FabNote};
    use signex_types::pcb_layer::CopperLayer;

    let i18n = signex_i18n::I18n::new(&signex_i18n::LanguagePref::Locale("en-US".into()));
    let footprint = Uuid::from_u128(0x2912);
    let note = FabNote::FootprintCopperSkipped {
        designator: "AE1".into(),
        footprint,
        index: 2,
        layer: CopperLayer::Top,
        number: 1,
        fault: DrawnCopperFault::MissingPoints,
    };
    let text = super::note_text(note, &i18n)
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "");
    let id = format!("{footprint}/graphic/2");
    for part in [
        "Copper drawing 2 of footprint AE1",
        id.as_str(),
        "L1 (Top)",
        "was left out of the copper: it lacks the points its shape needs.",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
}
