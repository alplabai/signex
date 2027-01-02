//! The notebook tab opened from the schematic (#3090, #3091, #3092, mockup
//! row 197), driven through `Signex::update`: a badge click lands on its
//! block whether the tab was open or its read was still running, a block
//! that moved is found again and one that is gone says so, the block is
//! rung for two seconds, and the banner steps through the badge's blocks
//! and closes on Esc and on the first edit.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use iced::widget::text_editor::{Action, Edit};
use signex_notebook::{AnnotationKind, BadgeTarget, badge_of};

use super::NotebookMsg;
use super::landing::{FromSchematic, RING_TIME};
use super::tests::{app_in, app_with_notebook, notebook_file, send};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::panels::annotations::{NotebookFile, NotebookScan};

/// Two blocks about L1: the decision on file lines 9 to 11, the note on 13.
const FILE: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
#import \"@signex/notebook:0.1.0\": *\n\
= Power stage\n\
Intro one.\n\
Intro two.\n\
Intro three.\n\
#annotation(kind: \"decision\", id: \"DEC-001\", title: \"Pick L1\")[\n\
#component(\"L1\") is the inductor.\n\
]\n\
= Sensing\n\
#annotation(kind: \"note\", title: \"Warm\")[#component(\"L1\") runs warm]\n";

/// The decision's first line in the file and in the editor (under the
/// three-line header); the note's.
const DECISION_LINE: u32 = 9;
const DECISION_BODY_LINE: usize = 5;
const NOTE_BODY_LINE: usize = 9;

fn part() -> BadgeTarget {
    BadgeTarget::Part("L1".into())
}

/// The badges the schematic reads from `text`, as the notebook read gives
/// them, for `id`'s project.
fn read_badges(app: &mut Signex, id: ProjectId, dir: &Path, text: &str) {
    let (annotations, problems) = signex_notebook::scan(text);
    let scan = NotebookScan {
        folder_found: true,
        files: vec![NotebookFile {
            path: notebook_file(dir),
            label: "notebook/design.snxnbk".into(),
            annotations,
            problems,
            read_error: None,
        }],
        ..NotebookScan::default()
    };
    let project = app.document_state.project_by_id(id).expect("project");
    let target = (id, project.dir().to_path_buf());
    let state = &mut app.ui_state.annotations;
    state.badges = Arc::new(crate::app::notebook_references::notebook_badges_of(&scan));
    state.target = Some(target);
    state.scan = Some(Arc::new(scan));
}

/// A project whose notebook file on disk holds `on_disk`, its tab not
/// open, the badges read from `read`.
fn closed_tab(dir: &Path, on_disk: &str, read: &str) -> (Signex, ProjectId) {
    let path = notebook_file(dir);
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
    std::fs::write(&path, on_disk).expect("the notebook");
    let (mut app, id) = app_in(dir);
    read_badges(&mut app, id, dir, read);
    (app, id)
}

fn click_badge(app: &mut Signex) {
    let task = app.open_badge_in_notebook(&part());
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
}

fn cursor_line(app: &Signex, id: ProjectId) -> usize {
    app.ui_state.notebook_tabs[&id]
        .text
        .as_ref()
        .expect("text")
        .cursor()
        .0
}

fn from_schematic(app: &Signex, id: ProjectId) -> &FromSchematic {
    &app.ui_state.notebook_tabs[&id].from_schematic
}

#[test]
fn a_badge_click_with_the_tab_closed_lands_on_the_block_once_the_read_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = closed_tab(dir.path(), FILE, FILE);
    assert!(
        app.ui_state.notebook_tabs.get(&id).is_none(),
        "never opened"
    );

    click_badge(&mut app);

    assert_eq!(cursor_line(&app, id), DECISION_BODY_LINE, "not line 1");
    let ring = from_schematic(&app, id).ring.expect("the block is rung");
    assert_eq!((ring.lines.first, ring.lines.last), (DECISION_LINE, 11));
    assert!(from_schematic(&app, id).landing.is_none(), "landed");
}

#[test]
fn a_badge_click_with_the_tab_open_lands_on_the_block_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), FILE);
    read_badges(&mut app, id, dir.path(), FILE);
    assert_eq!(cursor_line(&app, id), 0);

    click_badge(&mut app);

    assert_eq!(cursor_line(&app, id), DECISION_BODY_LINE);
}

/// Caner (2026-12-02), one flag per kind: a click on L1's Note flag
/// lands on its note, not on the decision before it.
#[test]
fn a_flag_click_lands_on_the_first_block_of_its_kind() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), FILE);
    read_badges(&mut app, id, dir.path(), FILE);
    let badges = Arc::clone(&app.ui_state.annotations.badges);
    let at = badge_of(&badges, &part())
        .and_then(|badge| badge.first_block_of(AnnotationKind::Note))
        .expect("L1 has a note");
    assert_eq!(at, 1, "after the decision");

    let task = app.open_badge_block_in_notebook(&part(), at);
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the task settles");

    assert_eq!(cursor_line(&app, id), NOTE_BODY_LINE);
}

#[test]
fn open_in_notebook_with_the_tab_closed_waits_for_the_read_too() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = closed_tab(dir.path(), FILE, FILE);
    let task = app.open_notebook_at("design.snxnbk", DECISION_LINE);
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the task settles");
    assert_eq!(cursor_line(&app, id), DECISION_BODY_LINE);
    assert!(from_schematic(&app, id).origin.is_none(), "no badge banner");
}

#[test]
fn a_block_that_moved_on_disk_is_found_again_by_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let moved = FILE.replace("Intro one.\n", "Intro one.\nTwo lines\nwritten since.\n");
    let (mut app, id) = closed_tab(dir.path(), &moved, FILE);

    click_badge(&mut app);

    assert_eq!(cursor_line(&app, id), DECISION_BODY_LINE + 2);
}

#[test]
fn a_block_that_is_gone_opens_at_the_start_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let read = FILE.replace("Pick L1", "Vanished choice 3090");
    let gone = FILE.replace("id: \"DEC-001\", title: \"Pick L1\"", "title: \"Other\"");
    let (mut app, id) = closed_tab(dir.path(), &gone, &read);
    // The landing is applied in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();

    click_badge(&mut app);

    assert_eq!(cursor_line(&app, id), 0, "the first body line");
    assert!(from_schematic(&app, id).ring.is_none());
    assert_eq!(
        caught.count("Vanished choice 3090"),
        1,
        "Messages names the block"
    );
}

#[test]
fn the_ring_ends_two_seconds_after_the_landing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = closed_tab(dir.path(), FILE, FILE);
    click_badge(&mut app);
    let until = from_schematic(&app, id).ring.expect("rung").until;

    let early = until - RING_TIME / 2;
    send(
        &mut app,
        NotebookMsg::RingTicked {
            project_id: id,
            at: early,
        },
    );
    assert!(from_schematic(&app, id).ring.is_some(), "still rung");

    let late = until + Duration::from_millis(1);
    send(
        &mut app,
        NotebookMsg::RingTicked {
            project_id: id,
            at: late,
        },
    );
    assert!(from_schematic(&app, id).ring.is_none(), "the ring ended");
}

#[test]
fn next_block_steps_through_the_badges_blocks_and_back_to_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = closed_tab(dir.path(), FILE, FILE);
    click_badge(&mut app);
    let origin = from_schematic(&app, id).origin.clone().expect("the banner");
    assert_eq!(
        (origin.part.as_str(), origin.at, origin.blocks.len()),
        ("L1", 0, 2)
    );

    send(&mut app, NotebookMsg::OriginNextPressed { project_id: id });
    assert_eq!(
        from_schematic(&app, id).origin.as_ref().map(|o| o.at),
        Some(1)
    );
    assert_eq!(cursor_line(&app, id), NOTE_BODY_LINE);

    send(&mut app, NotebookMsg::OriginNextPressed { project_id: id });
    assert_eq!(
        from_schematic(&app, id).origin.as_ref().map(|o| o.at),
        Some(0)
    );
    assert_eq!(cursor_line(&app, id), DECISION_BODY_LINE);
}

#[test]
fn the_banner_names_the_part_and_its_buttons_send_their_messages() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = closed_tab(dir.path(), FILE, FILE);
    click_badge(&mut app);
    let window = iced::Size::new(1600.0, 1000.0);

    let texts: Vec<String> = lay_out_texts(app.view_notebook_tab(id), window)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert!(
        texts
            .iter()
            .any(|t| t.contains("Opened from the schematic at L1: block 1 of 2")),
        "{texts:?}"
    );
    let next = messages_on_click(app.view_notebook_tab(id), window, "Next block");
    assert!(
        next.iter().any(|m| matches!(
            m,
            Message::Project(crate::app::ProjectMsg::Notebook(
                NotebookMsg::OriginNextPressed { .. }
            ))
        )),
        "{next:?}"
    );
    let back = messages_on_click(app.view_notebook_tab(id), window, "Back to schematic");
    assert!(
        back.iter().any(|m| matches!(
            m,
            Message::Project(crate::app::ProjectMsg::Notebook(
                NotebookMsg::OriginBackPressed { .. }
            ))
        )),
        "{back:?}"
    );
}

/// #3470 (row 197): the banner names the id of the block it opened at; a
/// block with no id is counted only. The decision is written as a typed
/// `#decision(...)` block: the generic `#annotation(kind: ...)` form keeps
/// no id.
#[test]
fn the_banner_names_the_block_id_it_opened_at() {
    let dir = tempfile::tempdir().unwrap();
    let typed = FILE.replace("#annotation(kind: \"decision\", ", "#decision(");
    assert_ne!(typed, FILE, "the decision is typed");
    let (mut app, id) = closed_tab(dir.path(), &typed, &typed);
    click_badge(&mut app);
    let window = iced::Size::new(1600.0, 1000.0);
    let banner = |app: &Signex| -> Vec<String> {
        lay_out_texts(app.view_notebook_tab(id), window)
            .into_iter()
            .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
            .filter(|t| t.starts_with("Opened from the schematic"))
            .collect()
    };
    assert_eq!(
        banner(&app),
        ["Opened from the schematic at L1: block 1 of 2 (DEC-001)"]
    );

    send(&mut app, NotebookMsg::OriginNextPressed { project_id: id });
    assert_eq!(
        banner(&app),
        ["Opened from the schematic at L1: block 2 of 2"]
    );
}

#[test]
fn the_banner_closes_on_esc_and_on_the_first_edit() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = closed_tab(dir.path(), FILE, FILE);
    click_badge(&mut app);
    send(&mut app, NotebookMsg::EscapePressed { project_id: id });
    assert!(from_schematic(&app, id).origin.is_none(), "Esc");

    click_badge(&mut app);
    assert!(from_schematic(&app, id).origin.is_some());
    // A cursor move keeps it; an edit closes it.
    send(
        &mut app,
        NotebookMsg::TextActed {
            project_id: id,
            action: Action::Move(iced::widget::text_editor::Motion::Right),
        },
    );
    assert!(from_schematic(&app, id).origin.is_some(), "a move keeps it");
    send(
        &mut app,
        NotebookMsg::TextActed {
            project_id: id,
            action: Action::Edit(Edit::Insert('x')),
        },
    );
    assert!(
        from_schematic(&app, id).origin.is_none(),
        "an edit closes it"
    );
}

#[test]
fn back_to_schematic_closes_the_banner() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = closed_tab(dir.path(), FILE, FILE);
    click_badge(&mut app);
    send(&mut app, NotebookMsg::OriginBackPressed { project_id: id });
    assert!(from_schematic(&app, id).origin.is_none());
}

/// #4564: the sheet is still being saved, so the notebook stays in front and
/// the banner keeps the way back.
#[test]
fn back_to_a_sheet_being_saved_keeps_the_banner_until_it_opens() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = closed_tab(dir.path(), FILE, FILE);
    click_badge(&mut app);
    crate::app::runtime::sheet_tree_tests::write_sheet(dir.path(), "main.snxsch", &[]);
    let sheet = dir.path().join("main.snxsch");
    let tab = app.ui_state.notebook_tabs.get_mut(&id).expect("its tab");
    let origin = tab.from_schematic.origin.as_mut().expect("the banner");
    origin.sheet = Some(sheet.clone());
    let origin = origin.clone();
    let _writing = (app.document_state.document_saves).begin(sheet.clone(), Vec::new());

    send(&mut app, NotebookMsg::OriginBackPressed { project_id: id });
    assert!(!app.has_tab_for(&sheet));
    assert_eq!(from_schematic(&app, id).origin.as_ref(), Some(&origin));

    app.document_state.document_saves.finish(&sheet);
    send(&mut app, NotebookMsg::OriginBackPressed { project_id: id });
    assert!(app.has_tab_for(&sheet));
    assert!(from_schematic(&app, id).origin.is_none());
}

#[test]
fn a_badge_click_clears_the_hovered_badge_and_no_card_shows_off_a_sheet() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = closed_tab(dir.path(), FILE, FILE);
    app.ui_state.annotations.hovered_badge = Some(part());

    click_badge(&mut app);

    assert!(app.ui_state.annotations.hovered_badge.is_none(), "cleared");
    // Even with a badge held, the notebook tab in front draws no card.
    app.ui_state.annotations.hovered_badge = Some(part());
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    assert!(app.view_notebook_badge_card(main).is_none());
    // A tab switch clears it too.
    app.sync_active_tab();
    assert!(
        app.ui_state.annotations.hovered_badge.is_none(),
        "tab switch"
    );
    assert!(app.ui_state.notebook_tabs.contains_key(&id));
}

fn menu_msg(m: crate::app::notebook_references::NotebookReferenceMsg) -> Message {
    Message::Dock(crate::dock::DockMessage::Panel(
        crate::panels::PanelMsg::NotebookReferences(m),
    ))
}

/// The badge-menu event `message` carries, if it is one.
fn menu_event(
    message: Option<Message>,
) -> Option<crate::app::notebook_references::NotebookReferenceMsg> {
    match message? {
        Message::Dock(crate::dock::DockMessage::Panel(
            crate::panels::PanelMsg::NotebookReferences(m),
        )) => Some(m),
        _ => None,
    }
}

fn open_menu(app: &mut Signex) {
    app.ui_state.annotations.badge_menu = Some(crate::app::notebook_references::BadgeMenu {
        target: part(),
        at: (100.0, 100.0),
        row: 0,
    });
}

fn key(named: iced::keyboard::key::Named) -> iced::keyboard::Event {
    iced::keyboard::Event::KeyPressed {
        key: iced::keyboard::Key::Named(named),
        modified_key: iced::keyboard::Key::Named(named),
        physical_key: iced::keyboard::key::Physical::Unidentified(
            iced::keyboard::key::NativeCode::Unidentified,
        ),
        location: iced::keyboard::Location::Standard,
        modifiers: iced::keyboard::Modifiers::default(),
        text: None,
        repeat: false,
    }
}

/// #3211: the Alt+click menu of a badge with two blocks has a row each;
/// each row opens the notebook at its own block, with the banner on it.
#[test]
fn each_row_of_the_badge_menu_opens_its_own_block() {
    use crate::app::notebook_references::NotebookReferenceMsg as M;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = closed_tab(dir.path(), FILE, FILE);
    let badge = signex_notebook::badge_of(&app.ui_state.annotations.badges, &part())
        .expect("L1's badge")
        .clone();
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
    let menu =
        crate::app::notebook_references::badge_menu_list(&badge, 0, &app.ui_state.i18n, &tokens);
    let texts: Vec<String> = lay_out_texts(menu, iced::Size::new(400.0, 400.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect();
    assert!(texts.iter().any(|t| t.contains("Pick L1")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("Warm")), "{texts:?}");
    assert!(
        texts.iter().any(|t| t.contains("L1 · 2 blocks")),
        "{texts:?}"
    );

    for (row, line) in [(1, NOTE_BODY_LINE), (0, DECISION_BODY_LINE)] {
        open_menu(&mut app);
        let task = app.update(menu_msg(M::BadgeMenuRowPicked { row }));
        crate::task_driver::TaskDriver::new()
            .settle(&mut app, task)
            .expect("the task settles");
        assert_eq!(cursor_line(&app, id), line, "row {row}");
        let origin = from_schematic(&app, id).origin.clone().expect("the banner");
        assert_eq!((origin.at, origin.blocks.len()), (row, 2));
        assert!(app.ui_state.annotations.badge_menu.is_none(), "closed");
    }
}

/// #3211: arrows move through the rows and wrap, Enter opens the row, Esc
/// closes; with no menu open the keys are left alone.
#[test]
fn the_badge_menu_answers_arrows_enter_and_esc() {
    use crate::app::notebook_references::NotebookReferenceMsg as M;
    use iced::keyboard::key::Named;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _id) = closed_tab(dir.path(), FILE, FILE);
    assert!(
        app.notebook_badge_menu_key(&key(Named::ArrowDown))
            .is_none()
    );
    open_menu(&mut app);

    let down = app.notebook_badge_menu_key(&key(Named::ArrowDown));
    assert!(matches!(
        menu_event(down),
        Some(M::BadgeMenuStepped { forward: true })
    ));
    let _ = app.update(menu_msg(M::BadgeMenuStepped { forward: true }));
    let row = |app: &Signex| app.ui_state.annotations.badge_menu.as_ref().map(|m| m.row);
    assert_eq!(row(&app), Some(1));
    let _ = app.update(menu_msg(M::BadgeMenuStepped { forward: true }));
    assert_eq!(row(&app), Some(0), "wraps after the last row");
    let _ = app.update(menu_msg(M::BadgeMenuStepped { forward: false }));
    assert_eq!(row(&app), Some(1), "and before the first");
    assert_eq!(
        menu_event(app.notebook_badge_menu_key(&key(Named::Enter))),
        Some(M::BadgeMenuRowPicked { row: 1 })
    );

    let esc = menu_event(app.notebook_badge_menu_key(&key(Named::Escape)));
    assert_eq!(esc, Some(M::BadgeMenuDismissed));
    let _ = app.update(menu_msg(M::BadgeMenuDismissed));
    assert!(app.ui_state.annotations.badge_menu.is_none());
}
