//! A cross-probe from the Design Notebook tab (#3092, mockup row 197): the
//! part's sheet comes forward with everything but the part dimmed until Esc
//! or a click, the notebook goes on the back history, and Back returns to
//! the notebook where it was left; leaving the sheet ends the probe. A
//! Ctrl+click on a reference in the page opens its sheet with the part
//! selected and leaves the notebook tab open (#3212).

use std::collections::HashSet;

use signex_notebook::{CardAction, PagePoint, Reference};
use signex_types::schematic::SelectedKind;

use super::fixture::*;
use crate::app::notebook_references::NotebookReferenceMsg;
use crate::app::path_ops::settle_task;
use crate::app::state::ProjectId;
use crate::app::{InputMsg, Message, NetNavMsg, NotebookMsg};

/// The section the cursor is put in, line 6 of the file naming R2 (on mid).
const NOTEBOOK: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
#import \"@signex/notebook:0.1.0\": *\n\
= Power stage\n\
The divider #component(\"R2\") sets the rail.\n\
Another line.\n";
const R2_LINE: u32 = 6;
const R2_BODY_LINE: usize = 2;

/// The fixture's project with its notebook written and its tab in front.
fn with_notebook(p: &mut Project) -> ProjectId {
    with_notebook_text(p, NOTEBOOK, R2_LINE)
}

/// The fixture's project with `text` as its notebook, its tab in front and
/// the cursor on file line `line`.
fn with_notebook_text(p: &mut Project, text: &str, line: u32) -> ProjectId {
    let dir = p.root.parent().expect("the project folder").to_path_buf();
    let path = dir.join("notebook").join("design.snxnbk");
    std::fs::create_dir_all(path.parent().expect("notebook/")).expect("the folder");
    std::fs::write(&path, text).expect("the notebook");
    let id = p.app.document_state.projects[0].id;
    notebook(p, NotebookMsg::OpenRequested { project: Some(id) });
    notebook(
        p,
        NotebookMsg::LinePicked {
            project_id: id,
            line,
        },
    );
    id
}

fn notebook(p: &mut Project, msg: NotebookMsg) {
    let task = p.app.update(Message::from(msg));
    settle_task(&mut p.app, task);
}

fn cross_probe(p: &mut Project, part: &str) {
    let task = p
        .app
        .handle_notebook_reference_message(NotebookReferenceMsg::CardActionPicked {
            reference: Reference::Component(part.into()),
            action: CardAction::CrossProbe,
        });
    settle_task(&mut p.app, task);
}

fn notebook_in_front(p: &Project) -> Option<ProjectId> {
    let docs = &p.app.document_state;
    docs.tabs.get(docs.active_tab)?.kind.as_notebook()
}

fn probe_bright(p: &Project) -> Option<HashSet<uuid::Uuid>> {
    p.app.interaction_state.canvas.probe_focus().cloned()
}

fn cursor_line(p: &Project, id: ProjectId) -> usize {
    p.app.ui_state.notebook_tabs[&id]
        .text
        .as_ref()
        .expect("text")
        .cursor()
        .0
}

#[test]
fn a_cross_probe_from_the_notebook_dims_all_but_the_part_until_esc() {
    let mut p = project();
    let project_id = with_notebook(&mut p);
    assert_eq!(notebook_in_front(&p), Some(project_id));

    cross_probe(&mut p, "R2");

    assert_eq!(p.active(), Some(p.mid.clone()));
    assert_eq!(probe_bright(&p), Some(HashSet::from([id(MID_R2)])));
    let probe = p.app.probe_in_view().expect("the strip shows");
    assert_eq!(probe.section.as_deref(), Some("Power stage"));

    let _ = p
        .app
        .update(Message::Input(InputMsg::EscapePressed { window: None }));

    assert_eq!(probe_bright(&p), None, "Esc ends the dim");
    assert!(
        p.app.probe_in_view().is_some(),
        "the strip stays on the sheet"
    );
}

/// #4564: the part's sheet is still being saved, so it does not open. The
/// notebook stays in front, no visit of it is recorded, and a later open of
/// the sheet is not dimmed by a probe nobody waits for.
#[test]
fn a_cross_probe_to_a_sheet_being_saved_leaves_the_history_and_no_probe() {
    let mut p = project();
    let project_id = with_notebook(&mut p);
    let mid = p.mid.clone();
    p.save_closed_mid();
    let back = |p: &Project| {
        let history = &p.app.document_view.net_nav.history;
        history.peek(false).map(std::path::Path::to_path_buf)
    };
    let before = back(&p);
    assert!(before.is_some());
    let left_at = |p: &Project| {
        p.app.ui_state.notebook_tabs[&project_id]
            .from_schematic
            .left_at
    };
    assert!(left_at(&p).is_none());

    cross_probe(&mut p, "R2");

    assert!(!p.has_tab(&mid));
    assert!(left_at(&p).is_none(), "the notebook was not left");
    assert_eq!(notebook_in_front(&p), Some(project_id));
    assert_eq!(back(&p), before);
    assert!(p.app.ui_state.annotations.probe.is_none());

    p.end_save();
    cross_probe(&mut p, "R2");
    assert_eq!(p.active(), Some(mid));
    assert!(p.app.probe_in_view().is_some());
}

/// #3470 (row 197): the strip names the section that holds the probed
/// reference, not the section the cursor is in.
#[test]
fn the_strip_names_the_section_of_the_reference_not_of_the_cursor() {
    const TWO_SECTIONS: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
#import \"@signex/notebook:0.1.0\": *\n\
= Power stage\n\
The divider #component(\"R2\") sets the rail.\n\
= Earlier readings\n\
Nothing probed here.\n";
    let mut p = project();
    let _id = with_notebook_text(&mut p, TWO_SECTIONS, 8);

    cross_probe(&mut p, "R2");

    let probe = p.app.probe_in_view().expect("the strip shows");
    assert_eq!(probe.section.as_deref(), Some("Power stage"));
}

/// #3217: the dim is the PCB "dim others" amount, and a saved new amount
/// redraws the probe in place, with no new probe.
#[test]
fn a_cross_probe_dims_by_the_dim_others_amount_and_follows_a_saved_change() {
    use crate::app::PreferencesMsg;
    use crate::preferences::PrefMsg;
    let mut p = project();
    let _id = with_notebook(&mut p);
    p.app.ui_state.pcb_dim_others_percent = 30;
    p.app.ui_state.preferences_draft_pcb_dim_others_percent = 30;

    cross_probe(&mut p, "R2");

    let dim = |p: &Project| {
        let focus = p.app.interaction_state.canvas.focus_set(false);
        focus.map(|f| (f.contains(&id(MID_R2)), f.dim_alpha))
    };
    let (bright, alpha) = dim(&p).expect("the probe dims");
    assert!(bright, "the probed part stays bright");
    assert!((alpha - 0.7).abs() < 1e-6, "30 % leaves 0.7, got {alpha}");

    let prefs = |msg| Message::Preferences(PreferencesMsg::Inner(msg));
    let _ = p.app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = p.app.update(prefs(PrefMsg::DraftPcbDimOthersPercent(80)));
    let _ = p.app.update(prefs(PrefMsg::Save));

    assert_eq!(probe_bright(&p), Some(HashSet::from([id(MID_R2)])));
    let (_, alpha) = dim(&p).expect("still dimmed");
    assert!((alpha - 0.2).abs() < 1e-6, "80 % leaves 0.2, got {alpha}");
}

#[test]
fn a_cross_probe_from_another_tab_dims_nothing() {
    let mut p = project();
    let _id = with_notebook(&mut p);
    p.focus(&p.root.clone());

    cross_probe(&mut p, "R2");

    assert_eq!(p.active(), Some(p.mid.clone()));
    assert_eq!(probe_bright(&p), None);
    assert!(p.app.probe_in_view().is_none());
}

#[test]
fn back_returns_to_the_notebook_at_the_line_page_and_scroll_it_was_left_at() {
    let mut p = project();
    let id = with_notebook(&mut p);
    notebook(
        &mut p,
        NotebookMsg::PreviewScrolled {
            project_id: id,
            x: 0.0,
            y: 40.0,
        },
    );
    cross_probe(&mut p, "R2");
    let notebook_path = p.app.document_state.notebooks[&id].path.clone();
    assert_eq!(
        p.app.document_view.net_nav.history.peek(false),
        Some(notebook_path.as_path()),
        "the notebook is the step back"
    );
    // The notebook's cursor moves meanwhile; Back puts it where it was left.
    notebook(
        &mut p,
        NotebookMsg::LinePicked {
            project_id: id,
            line: 5,
        },
    );

    p.send_opening(NetNavMsg::SheetBackRequested);

    assert_eq!(notebook_in_front(&p), Some(id));
    assert_eq!(cursor_line(&p, id), R2_BODY_LINE);
    let tab = &p.app.ui_state.notebook_tabs[&id];
    assert!(tab.preview.held, "the page it was left on is held");
    assert!(tab.from_schematic.left_at.is_none(), "used up");
    assert!(
        p.app.ui_state.annotations.probe.is_none(),
        "the sheet was left"
    );

    p.send_opening(NetNavMsg::SheetForwardRequested);
    assert_eq!(
        p.active(),
        Some(p.mid.clone()),
        "forward goes to the sheet again"
    );
}

#[test]
fn the_strips_back_to_notebook_returns_to_the_notebook() {
    let mut p = project();
    let id = with_notebook(&mut p);
    cross_probe(&mut p, "R2");

    let task = p
        .app
        .handle_notebook_reference_message(NotebookReferenceMsg::BackToNotebookPressed);
    settle_task(&mut p.app, task);

    assert_eq!(notebook_in_front(&p), Some(id));
    assert_eq!(cursor_line(&p, id), R2_BODY_LINE);
}

#[test]
fn leaving_the_sheet_ends_the_probe() {
    let mut p = project();
    let _id = with_notebook(&mut p);
    cross_probe(&mut p, "R2");
    assert!(probe_bright(&p).is_some());

    p.focus(&p.root.clone());

    assert!(p.app.ui_state.annotations.probe.is_none());
    assert_eq!(probe_bright(&p), None);
}

/// Put the pointer on `part` in the notebook's preview page.
fn point_at(p: &mut Project, id: ProjectId, part: &str) {
    let tab = &p.app.ui_state.notebook_tabs[&id];
    let compiled = tab
        .compile
        .last_good
        .as_ref()
        .and_then(|good| good.notebook.clone())
        .expect("the notebook compiled");
    let found = compiled
        .references_on(0)
        .into_iter()
        .find(|found| found.reference == Reference::Component(part.into()))
        .expect("the part prints on page 1");
    let at = PagePoint {
        page: 0,
        x: found.rect.x + found.rect.width / 2.0,
        y: found.rect.y + found.rect.height / 2.0,
    };
    notebook(
        p,
        NotebookMsg::PageHovered {
            project_id: id,
            at: Some(at),
        },
    );
}

#[test]
fn ctrl_click_on_a_reference_opens_its_sheet_with_it_selected() {
    // The hover wait's timer is made in iced's tokio runtime.
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");
    let _in_runtime = runtime.enter();
    let mut p = project();
    let project_id = with_notebook(&mut p);
    point_at(&mut p, project_id, "R2");
    p.app.ui_state.notebook_tabs.command_held = true;

    notebook(&mut p, NotebookMsg::PageClicked { project_id });

    assert_eq!(p.active(), Some(p.mid.clone()), "R2's sheet is in front");
    let picked: Vec<_> = p.selected().iter().map(|i| (i.uuid, i.kind)).collect();
    assert_eq!(picked, [(id(MID_R2), SelectedKind::Symbol)]);
    let tabs = &p.app.document_state.tabs;
    assert!(
        tabs.iter()
            .any(|tab| tab.kind.as_notebook() == Some(project_id)),
        "the notebook tab stays open"
    );
    assert!(
        tabs.iter().any(|tab| tab.path == p.mid),
        "the sheet has a tab"
    );
    assert_eq!(probe_bright(&p), None, "no probe dims the sheet");
}

#[test]
fn a_plain_click_on_a_reference_keeps_the_notebook_in_front() {
    let runtime = tokio::runtime::Runtime::new().expect("a tokio runtime");
    let _in_runtime = runtime.enter();
    let mut p = project();
    let id = with_notebook(&mut p);
    point_at(&mut p, id, "R2");

    notebook(&mut p, NotebookMsg::PageClicked { project_id: id });

    assert_eq!(notebook_in_front(&p), Some(id));
}
