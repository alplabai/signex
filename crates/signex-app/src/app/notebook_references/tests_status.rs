//! #3470, mockup row 197: a sheet's status bar says how many notebook
//! blocks name the one selected part, and while the badges show, how many
//! parts and nets of the sheet carry one. Both, and Properties ▸ Design
//! notes, are for the sheets of the project the notebook was read for.

use std::path::PathBuf;
use std::sync::Arc;

use signex_i18n::{I18n, ids, t};
use signex_notebook::{BadgeTarget, badge_of};
use signex_types::schematic::{
    HAlign, Label, LabelType, Point, SchematicSheet, SelectedItem, SelectedKind, Symbol, VAlign,
};

use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::{add_project, app_workspace};
use crate::app::selection_request::SelectionRequest;
use crate::app::{Message, Signex, UiMsg};
use crate::dock::DockMessage;
use crate::panels::annotations::{NotebookFile, NotebookScan};
use crate::panels::{AnnotationsMsg, PanelMsg};
use crate::schematic_runtime::notebook_badges::NotebookBadges;
use crate::status_bar::NotebookReadout;
use crate::tab_bar::TabMessage;

const DIR: &str = "/w/notebook-status";
/// The folder of a second project, whose sheet has its own R7.
const OTHER_DIR: &str = "/w/notebook-status-other";
const R7: u128 = 0x0347_0007;
const C9: u128 = 0x0347_0009;

/// Three blocks name R7, one names the net +3V3; C9 has none.
const NOTEBOOK: &str = "#annotation(kind: \"calculation\", title: \"Output voltage\")[#component(\"R7\")]\n\
#annotation(kind: \"issue\", status: \"open\", title: \"Worst case\")[#pin(\"R7\", \"1\")]\n\
#annotation(kind: \"note\", title: \"Rail\")[#component(\"R7\") on #net(\"+3V3\")]\n";

fn symbol(id: u128, reference: &str, x: f64) -> Symbol {
    Symbol {
        uuid: uuid::Uuid::from_u128(id),
        lib_id: "Device:R".into(),
        reference: reference.into(),
        position: Point::new(x, 40.0),
        ..Default::default()
    }
}

fn label(text: &str, x: f64) -> Label {
    Label {
        uuid: uuid::Uuid::now_v7(),
        text: text.into(),
        position: Point::new(x, 60.0),
        rotation: 0.0,
        label_type: LabelType::Net,
        shape: String::new(),
        font_size: 1.27,
        font_family: None,
        style: Default::default(),
        justify: HAlign::Left,
        justify_v: VAlign::Bottom,
        unknown_columns: Default::default(),
        locked: false,
    }
}

/// The sheet with R7, C9 and two +3V3 labels open in the main window, the
/// project's notebook read with its badges on. The segment is not worked
/// out yet: an update, or [`Signex::sync_notebook_status`], does that.
fn app() -> (Signex, iced::window::Id) {
    let mut app = app_workspace(DIR, &["a.snxsch"]);
    let id = app.document_state.projects[0].id;
    let path = PathBuf::from(DIR).join("a.snxsch");
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".into(),
        symbols: vec![symbol(R7, "R7", 50.0), symbol(C9, "C9", 80.0)],
        labels: vec![label("+3V3", 50.0), label("+3V3", 90.0)],
        ..Default::default()
    };
    add_sheet_with(&mut app, &path, sheet);
    let (blocks, problems) = signex_notebook::scan(NOTEBOOK);
    assert!(problems.is_empty(), "{problems:?}");
    let badges = signex_notebook::badges([("design.snxnbk", blocks.as_slice())]);
    let state = &mut app.ui_state.annotations;
    state.target = Some((id, PathBuf::from(DIR)));
    // A read has landed, so an update reading the same project again keeps
    // the badges meanwhile.
    state.scan = Some(Arc::new(NotebookScan::default()));
    state.badge_marks = Arc::new(NotebookBadges::from_badges(&badges));
    state.badges = Arc::new(badges);
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    (app, window)
}

/// Select the part `id` on the canvas, as a click would, without an update.
fn select(app: &mut Signex, id: u128) {
    app.interaction_state.canvas.selected = vec![SelectedItem::new(
        uuid::Uuid::from_u128(id),
        SelectedKind::Symbol,
    )];
}

/// [`select`], then the segment worked out as the update after it does.
fn select_settled(app: &mut Signex, id: u128) {
    select(app, id);
    app.sync_notebook_status();
}

/// The bar's texts, without Fluent's isolation marks.
fn bar_texts(app: &Signex, window: iced::window::Id) -> Vec<String> {
    crate::layout_probe::lay_out_texts(app.view_status_bar(window), iced::Size::new(1800.0, 40.0))
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

const SUMMARY: &str = "Notebook badges on · 1 part and 1 net carry notes on this sheet";
const SELECTED_R7: &str = "Selected R7 · 3 notebook blocks";

#[test]
fn the_bar_counts_the_selected_parts_blocks_and_the_sheets_badges() {
    let (mut app, window) = app();
    select_settled(&mut app, R7);
    let texts = bar_texts(&app, window);
    for expected in [SELECTED_R7, SUMMARY] {
        assert!(
            texts.iter().any(|t| t == expected),
            "no {expected:?}: {texts:?}"
        );
    }
}

#[test]
fn a_part_the_notebook_does_not_name_leaves_only_the_summary() {
    let (mut app, window) = app();
    select_settled(&mut app, C9);
    let texts = bar_texts(&app, window);
    assert!(texts.iter().any(|t| t == SUMMARY), "{texts:?}");
    assert!(
        !texts.iter().any(|t| t.contains("notebook block")),
        "{texts:?}"
    );
}

#[test]
fn hidden_badges_leave_the_summary_out() {
    let (mut app, window) = app();
    app.ui_state.annotations.badges_hidden = true;
    select_settled(&mut app, R7);
    let texts = bar_texts(&app, window);
    assert!(texts.iter().any(|t| t == SELECTED_R7), "{texts:?}");
    assert!(!texts.iter().any(|t| t == SUMMARY), "{texts:?}");

    app.interaction_state.canvas.selected.clear();
    app.sync_notebook_status();
    assert!(app.status_notebook(window).is_none(), "nothing to say");
}

/// A read project with no notebook has no badges: its sheets' bars carry
/// no "0 parts and 0 nets" summary.
#[test]
fn a_project_with_no_notebook_has_no_summary() {
    let (mut app, window) = app();
    let state = &mut app.ui_state.annotations;
    state.badges = Arc::default();
    state.badge_marks = Arc::default();
    app.sync_notebook_status();
    assert!(app.status_notebook(window).is_none());
    let texts = bar_texts(&app, window);
    assert!(
        !texts.iter().any(|t| t.contains("Notebook badges on")),
        "{texts:?}"
    );
}

/// A sheet none of whose parts or nets carry a badge has no summary.
#[test]
fn a_sheet_with_no_badged_part_or_net_has_no_summary() {
    let (mut app, window) = app();
    let (blocks, _) = signex_notebook::scan(
        "#annotation(kind: \"note\", title: \"Elsewhere\")[#component(\"U1\")]\n",
    );
    let badges = signex_notebook::badges([("design.snxnbk", blocks.as_slice())]);
    let state = &mut app.ui_state.annotations;
    state.badge_marks = Arc::new(NotebookBadges::from_badges(&badges));
    state.badges = Arc::new(badges);
    app.sync_notebook_status();
    assert!(app.status_notebook(window).is_none());
}

/// The badges are of the project the notebook read was for: a sheet of
/// another project says nothing, even with a part of the same designator
/// selected.
#[test]
fn a_sheet_of_another_project_says_nothing() {
    let (mut app, window) = app();
    let other = crate::app::ProjectId::test_id(9_999);
    app.ui_state.annotations.target = Some((other, PathBuf::from("/w/other")));
    select_settled(&mut app, R7);
    assert!(app.status_notebook(window).is_none());
}

/// The blocks Properties ▸ Design notes lists for the part shown as `R7`.
fn design_notes_of_r7(app: &Signex) -> usize {
    let badges = &app.document_view.panel_ctx.notebook_badges;
    badge_of(badges, &BadgeTarget::Part("R7".into())).map_or(0, |badge| badge.blocks.len())
}

/// Switch the main window to tab `index` and select all on its sheet.
fn select_all_on_tab(app: &mut Signex, window: iced::window::Id, index: usize) {
    let _ = app.update(Message::Tab {
        window_id: window,
        msg: TabMessage::Select(index),
    });
    let _ = app.update(Message::Selection(SelectionRequest::SelectAll));
}

/// Properties ▸ Design notes lists the read project's blocks only on that
/// project's sheets: a part of another project's sheet that has the same
/// designator shows none. The switch to that sheet is the tab switch
/// alone: the update around it would also move the notebook read to the
/// other project, which clears the badges on its own.
#[test]
fn design_notes_list_the_read_projects_blocks_only_on_its_sheets() {
    let (mut app, window) = app();
    app.repaint_notebook_badges();
    add_project(&mut app, OTHER_DIR, &["b.snxsch"]);
    let other_r7 = 0x0347_0107;
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".into(),
        symbols: vec![symbol(other_r7, "R7", 50.0)],
        ..Default::default()
    };
    add_sheet_with(&mut app, &PathBuf::from(OTHER_DIR).join("b.snxsch"), sheet);

    select_all_on_tab(&mut app, window, 0);
    assert_eq!(design_notes_of_r7(&app), 3, "the read project's R7");

    app.document_state.active_tab = 1;
    app.sync_active_tab();
    let r7 = SelectedItem::new(uuid::Uuid::from_u128(other_r7), SelectedKind::Symbol);
    app.replace_selection(vec![r7]);
    assert_eq!(
        app.document_view.panel_ctx.selected_uuid,
        Some(uuid::Uuid::from_u128(other_r7)),
        "the other project's R7 is selected"
    );
    assert!(
        app.ui_state.annotations.target.as_ref().map(|t| t.0)
            == Some(app.document_state.projects[0].id),
        "the read is still the first project's"
    );
    assert_eq!(design_notes_of_r7(&app), 0, "not the read project's blocks");
}

/// The selection-blocks text of `window`'s kept notebook segment, without
/// Fluent's isolation marks.
fn kept_selection(app: &Signex, window: iced::window::Id) -> Option<String> {
    let kept = app.ui_state.annotations.status_bars.get(&window)?;
    let selection = kept.readout.as_ref()?.selection.clone()?;
    Some(
        selection
            .into_string()
            .replace(['\u{2068}', '\u{2069}'], ""),
    )
}

/// #3946: the bar draws the segment kept in the Model; laying it out does
/// not work it out again.
#[test]
fn the_bar_draws_the_kept_notebook_segment() {
    let (mut app, window) = app();
    select_settled(&mut app, R7);
    let i18n = I18n::en_us();
    let kept = (app.ui_state.annotations.status_bars.get_mut(&window)).expect("worked out");
    kept.readout = Some(NotebookReadout {
        selection: Some(t!(
            i18n, ids::NOTEBOOK_STATUS_SELECTION_BLOCKS,
            "name" => "Q99", "count" => 42
        )),
        badges: None,
    });
    let texts = bar_texts(&app, window);
    assert!(
        texts
            .iter()
            .any(|t| t == "Selected Q99 · 42 notebook blocks"),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|t| t == SELECTED_R7), "{texts:?}");
}

/// #3946: a selection made through `update` works the segment out again.
#[test]
fn a_selection_change_works_the_segment_out_again() {
    let (mut app, window) = app();
    select(&mut app, R7);
    let _ = app.update(Message::Selection(SelectionRequest::StoreSlot { slot: 0 }));
    select(&mut app, C9);
    let _ = app.update(Message::Selection(SelectionRequest::StoreSlot { slot: 1 }));
    assert_eq!(kept_selection(&app, window), None, "C9 has no blocks");

    let _ = app.update(Message::Selection(SelectionRequest::RecallSlot { slot: 0 }));
    assert_eq!(kept_selection(&app, window).as_deref(), Some(SELECTED_R7));
    let _ = app.update(Message::Selection(SelectionRequest::RecallSlot { slot: 1 }));
    assert_eq!(kept_selection(&app, window), None, "C9 again");
}

/// #3946: a notebook read that lands works the segment out again.
#[test]
fn a_notebook_read_that_lands_works_the_segment_out_again() {
    let (mut app, window) = app();
    select(&mut app, R7);
    let _ = app.update(Message::noop());
    assert_eq!(kept_selection(&app, window).as_deref(), Some(SELECTED_R7));

    let text = "#annotation(kind: \"note\", title: \"Rail\")[#component(\"R7\")]\n";
    let (annotations, problems) = signex_notebook::scan(text);
    let scan = NotebookScan {
        folder_found: true,
        files: vec![NotebookFile {
            path: PathBuf::from(DIR).join("notebook/design.snxnbk"),
            label: "notebook/design.snxnbk".into(),
            annotations,
            problems,
            read_error: None,
        }],
        ..NotebookScan::default()
    };
    let generation = app.ui_state.annotations.generation;
    let landed = AnnotationsMsg::Scanned {
        generation,
        result: Arc::new(Ok(scan)),
    };
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::Annotations(
        landed,
    ))));
    assert_eq!(
        kept_selection(&app, window).as_deref(),
        Some("Selected R7 · 1 notebook block")
    );
}

/// #3470: a language switch works the segment out again in the new
/// language; nothing else about the sheet changed.
#[test]
fn a_language_switch_works_the_segment_out_again() {
    let (mut app, window) = app();
    select(&mut app, R7);
    let _ = app.update(Message::noop());
    assert_eq!(kept_selection(&app, window).as_deref(), Some(SELECTED_R7));

    let pseudo = signex_i18n::LanguagePref::Locale("en-XA".to_owned());
    let _ = app.update(Message::Ui(UiMsg::LanguageChanged(pseudo)));
    let kept = kept_selection(&app, window).expect("still R7's blocks");
    assert_ne!(kept, SELECTED_R7, "in the new language");
    assert!(kept.contains("R7"), "{kept}");
}
