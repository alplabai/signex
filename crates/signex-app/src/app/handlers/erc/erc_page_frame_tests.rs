//! #3435: the page frame a real ERC run records for a sheet it read from
//! disk. A finding on a closed sheet shows its Y from that sheet's own page
//! origin and paper height (#2034), and only the run's recorded frame knows
//! them: no engine holds the sheet. Run ERC is sent through `update`, and its
//! finished run lands through `update` too.

use std::path::{Path, PathBuf};

use signex_erc::{LocationSpace, RuleKind};
use signex_types::format::SnxSchematic;
use signex_types::schematic::{
    HAlign, Label, LabelType, PageOrigin, Point, VAlign, paper_height_mm,
};
use uuid::Uuid;

use crate::app::handlers::document_files::restore_commit_tests::collect_messages;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};
use crate::app::{ErcMsg, Message, Signex};

/// Where the closed child's orphan hierarchical label sits, stored mm.
const CHILD_AT: (f64, f64) = (150.0, 120.0);
/// Not the paper a new sheet gets, so the frame's height is the child's own.
const CHILD_PAPER: &str = "A3";

/// `top.snxsch` is open and active with a sheet symbol for `child.snxsch`;
/// the child is only on disk, on `CHILD_PAPER` with its page counted from
/// `origin`, and holds a hierarchical label the parent does not expose, at
/// `CHILD_AT`.
fn parent_with_a_closed_child(origin: PageOrigin) -> (Signex, PathBuf) {
    let dir = std::env::temp_dir().join(format!("signex-erc-page-frame-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).expect("tempdir");
    let mut child = sheet_with_net("R_CHILD", "CHILD_NET", &[]);
    child.paper_size = CHILD_PAPER.to_string();
    child.page.origin = origin;
    child.labels.push(Label {
        justify: HAlign::default(),
        justify_v: VAlign::default(),
        ..Label::new(
            "ORPHAN",
            Point::new(CHILD_AT.0, CHILD_AT.1),
            LabelType::Hierarchical,
        )
    });
    let text = SnxSchematic::new(child).write_string().expect("serialize");
    std::fs::write(dir.join("child.snxsch"), text).expect("write child");

    let mut app = app_workspace(&dir.to_string_lossy(), &["top.snxsch"]);
    let top = dir.join("top.snxsch");
    let mut parent = sheet_with_net("R_TOP", "TOP_NET", &["child.snxsch"]);
    parent.child_sheets[0].position = Point::new(10.0, 10.0);
    parent.child_sheets[0].size = (30.0, 30.0);
    open_with(&mut app.document_state, &top, parent);
    app.document_state.active_path = Some(top);
    (app, dir)
}

/// Run ERC as F8 does, and every message its tasks return through `update`.
pub(super) fn run_erc(app: &mut Signex) {
    let task = app.update(Message::Erc(ErcMsg::Run));
    for message in collect_messages(task) {
        let _not_run = app.update(message);
    }
}

/// The Y the ERC panel shows for the child's orphan label.
fn shown_child_y(app: &Signex, child: &Path) -> f64 {
    let filed = app
        .document_state
        .erc
        .violations_by_path
        .get(child)
        .into_iter()
        .flatten()
        .filter(|v| v.builtin_kind() == Some(RuleKind::BadHierSheetPin))
        .map(|v| v.location_space)
        .collect::<Vec<_>>();
    assert_eq!(
        filed,
        [LocationSpace::ThisSheet],
        "the label's finding is filed on the child in its own space"
    );
    app.build_erc_diagnostic_entries()
        .into_iter()
        .find(|e| {
            e.sheet_path == child
                && e.rule_kind == Some(RuleKind::BadHierSheetPin)
                && (e.world_x - CHILD_AT.0).abs() < 1e-6
                && (e.world_y - CHILD_AT.1).abs() < 1e-6
        })
        .expect("the panel lists the child's label")
        .shown_y
}

/// The default Lower Left origin counts Y up from the bottom of the child's
/// own paper: the frame the run read from the file, not the stored Y and
/// not a new sheet's paper.
#[test]
fn a_closed_sheet_finding_shows_y_from_the_paper_the_run_read() {
    let (mut app, dir) = parent_with_a_closed_child(PageOrigin::LowerLeft);
    let child = dir.join("child.snxsch");
    run_erc(&mut app);
    let shown = shown_child_y(&app, &child);
    let paper = app.document_state.erc.page_frames.get(&child).copied();
    std::fs::remove_dir_all(&dir).ok();

    let height = paper_height_mm(CHILD_PAPER);
    assert_ne!(
        height,
        paper_height_mm(&signex_types::schematic::SchematicSheet::default().paper_size),
        "the fixture's paper differs from a new sheet's"
    );
    assert_eq!(paper, Some((PageOrigin::LowerLeft, height)), "the frame");
    assert_eq!(shown, height - CHILD_AT.1);
    assert_ne!(shown, CHILD_AT.1, "not the stored Y");
}

/// Upper Left shows the stored Y: the run read the child's own origin.
#[test]
fn a_closed_sheet_finding_shows_y_from_the_origin_the_run_read() {
    let (mut app, dir) = parent_with_a_closed_child(PageOrigin::UpperLeft);
    let child = dir.join("child.snxsch");
    run_erc(&mut app);
    let shown = shown_child_y(&app, &child);
    let paper = app.document_state.erc.page_frames.get(&child).copied();
    std::fs::remove_dir_all(&dir).ok();

    let height = paper_height_mm(CHILD_PAPER);
    assert_eq!(paper, Some((PageOrigin::UpperLeft, height)), "the frame");
    assert_eq!(shown, CHILD_AT.1);
}
