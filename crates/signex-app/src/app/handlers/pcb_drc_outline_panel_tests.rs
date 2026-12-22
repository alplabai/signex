//! #4095: a board with no outline and a real copper violation, through the
//! messages the DRC panel and the status bar send. Run DRC keeps the copper
//! findings, adds the missing-outline finding and says the edge rules were
//! not checked; waiving that finding hides it as any waived row is hidden,
//! and leaves the copper findings and the unchecked edge rules in place.

use std::path::PathBuf;

use signex_drc_dsl::fixture::BaseRule;
use signex_types::pcb::{NetDef, PcbBoard, Point, Segment};
use uuid::Uuid;

use crate::app::command::queries::check_drc_tests::drc_serial;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex, StatusBarRequest};
use crate::dock::DockMessage;
use crate::panels::{DrcPanelMsg, DrcRow, PanelKind, PanelMsg};
use crate::status_bar::{BoardCounter, BoardPopoverKind};

const BOARD: &str = "board.snxpcb";
const FINDING_RULE: &str = "builtin::missing_board_outline";
const PART_RULE: &str = "builtin::part_outside_board";
/// The copper findings' rules, sorted.
const COPPER_RULES: [&str; 2] = ["builtin::clearance", "builtin::short"];
/// The Messages line of the gap, up to the rules it names.
const GAP_LINE: &str = "DRC: the board has no outline, so these edge rules were not checked: ";
/// The DRC panel's notice of the gap.
const PANEL_NOTICE: &str = "The board has no outline, so its edge rules were not checked;";
/// The status bar DRC popover's note of the gap.
const POPOVER_NOTE: &str = "The board has no outline, so its edge rules were not checked";

fn track(n: u128, net: u32, a: (f64, f64), b: (f64, f64)) -> Segment {
    Segment {
        uuid: Uuid::from_u128(n),
        start: Point::new(a.0, a.1),
        end: Point::new(b.0, b.1),
        width: 0.25,
        layer: "TopCopper".into(),
        net,
        unknown_columns: Default::default(),
        attributes: Default::default(),
        locked: false,
    }
}

/// No outline; GND and VCC 0.1 mm apart (a clearance), AUX across GND (a
/// short), and the two parts of the courtyard fixture, clear of each other,
/// for the part-outside-board rule to have something to check.
fn board() -> PcbBoard {
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.outline.clear();
    board.nets = [(1, "GND"), (2, "VCC"), (4, "AUX")]
        .into_iter()
        .map(|(number, name)| NetDef {
            number,
            name: name.into(),
        })
        .collect();
    board.segments = vec![
        track(0x0004_0951, 1, (0.0, 0.0), (10.0, 0.0)),
        track(0x0004_0952, 2, (0.0, 0.35), (10.0, 0.35)),
        track(0x0004_0954, 4, (5.0, -0.1), (5.0, -5.0)),
    ];
    board.footprints = BaseRule::Courtyard.board(false).footprints;
    board
}

/// The board open in its tab, in the project, shown in the main window.
fn board_app(dir: &tempfile::TempDir) -> (Signex, PathBuf, iced::window::Id) {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    // The built-in severities, whatever the shared test prefs hold.
    app.document_state.machine_rules.drc = Default::default();
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    let path = dir.path().join(BOARD);
    app.open_pcb_tab(path.clone(), BOARD.into(), board());
    (app, path, main)
}

fn panel(app: &mut Signex, msg: PanelMsg) -> iced::Task<Message> {
    app.update(Message::Dock(DockMessage::Panel(msg)))
}

/// The panel's Run DRC pressed and settled; the Messages lines it wrote.
fn press_run_drc(app: &mut Signex) -> Vec<String> {
    let _ = crate::diagnostics::init_logging();
    let since = crate::diagnostics::newest_entry_id().unwrap_or(0);
    let task = panel(app, PanelMsg::RunDrc);
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the run lands");
    (crate::diagnostics::recent_entries().into_iter())
        .filter(|e| e.id > since)
        .map(|e| plain(&e.message))
        .collect()
}

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// The rows the DRC panel lists under its filter (waived rows only with
/// Show waived ticked).
fn rows(app: &Signex) -> Vec<DrcRow> {
    let panel = app.pcb_drc_panel().expect("a board in view");
    let filter = panel.filter;
    (panel.rows.into_iter())
        .filter(|row| filter.shows(row))
        .collect()
}

/// The rules of `rows`, sorted.
fn rules(rows: &[DrcRow]) -> Vec<&str> {
    let mut rules: Vec<&str> = rows.iter().map(|r| r.rule.as_str()).collect();
    rules.sort_unstable();
    rules
}

/// The texts the DRC panel shows.
fn panel_texts(app: &Signex) -> Vec<String> {
    let view = crate::panels::view_panel(PanelKind::Drc, &app.document_view.panel_ctx);
    (crate::layout_probe::lay_out_texts(view, iced::Size::new(1400.0, 2000.0)).into_iter())
        .map(|t| plain(&t.text))
        .collect()
}

/// The texts of the status bar's DRC popover, opened by its counter if it
/// is not open.
fn popover_texts(app: &mut Signex, main: iced::window::Id) -> Vec<String> {
    let open = app.ui_state.board_status.popover.as_ref();
    if !open.is_some_and(|p| p.window == main && p.kind == BoardPopoverKind::Drc) {
        let request = StatusBarRequest::BoardCounterClicked {
            window: None,
            counter: BoardCounter::Drc,
        };
        let _ = app.update(Signex::status_bar_message(main, None, request));
    }
    let card = app.board_popover_card(main).expect("the DRC popover");
    (crate::layout_probe::lay_out_texts(card, iced::Size::new(1600.0, 900.0)).into_iter())
        .map(|t| plain(&t.text))
        .collect()
}

#[test]
fn a_waived_missing_outline_keeps_the_copper_finding_and_the_unchecked_edge_rules_in_the_panel() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _path, main) = board_app(&dir);

    // Run DRC: the copper findings and the outline finding are rows, and the
    // panel, the popover and Messages say the edge rules were not checked.
    let messages = press_run_drc(&mut app);
    let gap = (messages.iter())
        .find(|line| line.starts_with(GAP_LINE))
        .unwrap_or_else(|| panic!("no gap line: {messages:?}"));
    assert!(gap.contains(PART_RULE), "{gap}");
    let listed = rows(&app);
    for rule in COPPER_RULES.into_iter().chain([FINDING_RULE]) {
        assert!(rules(&listed).contains(&rule), "{rule}: {listed:?}");
    }
    let outline = (listed.iter())
        .find(|r| r.rule == FINDING_RULE)
        .expect("the outline row")
        .key
        .clone();
    let texts = panel_texts(&app);
    assert!(texts.iter().any(|t| t == PANEL_NOTICE), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "No violations."), "{texts:?}");
    let popover = popover_texts(&mut app, main);
    assert!(popover.iter().any(|t| t == POPOVER_NOTE), "{popover:?}");

    // Waive the outline finding from its row, as the panel's form does.
    let _ = panel(&mut app, PanelMsg::Drc(DrcPanelMsg::WaiveStarted(outline)));
    let _ = panel(
        &mut app,
        PanelMsg::WaiverIdentityResolved(Some("A. Designer".into())),
    );
    let reason = iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Paste(
        std::sync::Arc::new("outline comes later".to_string()),
    ));
    let _ = panel(&mut app, PanelMsg::Drc(DrcPanelMsg::ReasonActed(reason)));
    let _ = panel(&mut app, PanelMsg::Drc(DrcPanelMsg::WaiveConfirmed));
    let shown = app.drc_results_json();
    assert_eq!(shown["waived"], 1, "{shown}");

    // The copper rows stay, the outline row is hidden as a waived row is,
    // and the gap is still said in the panel and the popover.
    let listed = rows(&app);
    assert_eq!(rules(&listed), COPPER_RULES, "{listed:?}");
    let texts = panel_texts(&app);
    assert!(texts.iter().any(|t| t == PANEL_NOTICE), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "No violations."), "{texts:?}");
    let popover = popover_texts(&mut app, main);
    assert!(popover.iter().any(|t| t == POPOVER_NOTE), "{popover:?}");

    // Show waived: the outline row is back, carrying its waiver.
    let _ = panel(
        &mut app,
        PanelMsg::Drc(DrcPanelMsg::WaivedShownToggled(true)),
    );
    let listed = rows(&app);
    let waived = (listed.iter())
        .find(|r| r.rule == FINDING_RULE)
        .unwrap_or_else(|| panic!("the waived outline row: {listed:?}"));
    assert_eq!(waived.waiver.as_deref(), Some("outline comes later"));
    for rule in COPPER_RULES {
        let row = listed.iter().find(|r| r.rule == rule).expect(rule);
        assert_eq!(row.waiver, None, "{rule}");
    }
    let texts = panel_texts(&app);
    assert!(texts.iter().any(|t| t == PANEL_NOTICE), "{texts:?}");
}
