//! #3094 and #3095, mockup row 196, driven through `Signex::update`: the
//! card's Show in source and Update all act on the tab (question 19), a
//! card opened from a References row has no anchor on the page, the card
//! sits level with its reference in the lane or over the page when the
//! window is narrow (question 16), the lane's Close is at its far side,
//! and the References panel is grouped (question 17).

use std::path::Path;
use std::sync::Arc;

use signex_notebook::{
    DesignIndex, DesignNet, DesignPart, PageRect, PinName, Reference, ResolvedReference,
};

use super::tests::{app_with_notebook, body, send};
use super::view::place::{CardPlace, LANE_EMS, card_place, over_page_top, preview_width};
use super::{NotebookMsg, SidePanel, ViewMode, Zoom};
use crate::app::notebook_references::of_text;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, Signex};
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::panels::annotations::NotebookScan;

/// R7 was renamed R17 (its stored id), U7 is gone, L1 and SW resolve.
/// File lines: the header is 1-8, `#import` 9, the heading 10.
const STALE: &str = "+++\nformat = \"snxnbk/1\"\n\n[[references]]\nkind = \"component\"\n\
    component = \"R7\"\nid = \"00000000-0000-0000-0000-000000000007\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Power stage\n\
    The divider #component(\"R7\") sets #net(\"SW\") through #component(\"L1\").\n\
    Again #component(\"R7\"); #component(\"U7\") was removed.\n";

/// The 0-based body line of U7's first use (file line 12).
const U7_BODY_LINE: usize = 3;

fn design() -> DesignIndex {
    let part = |designator: &str, id: u128, value: &str| DesignPart {
        designator: designator.into(),
        id: uuid::Uuid::from_u128(id),
        value: value.into(),
        description: String::new(),
        footprint: String::new(),
        sheet: "power.snxsch".into(),
        fitted_in: Vec::new(),
        variant_count: 0,
        pins: Vec::new(),
    };
    DesignIndex::new(
        vec![part("R17", 7, "100k"), part("L1", 1, "4.7µH")],
        vec![DesignNet {
            name: "SW".into(),
            pins: vec![PinName {
                component: "L1".into(),
                pin: "1".into(),
            }],
            sheets: vec!["power.snxsch".into()],
        }],
    )
}

/// The project's notebook read, as the read would land for `STALE`.
fn read_lands(app: &mut Signex, id: ProjectId, dir: &Path) {
    let path = dir.join("notebook").join("design.snxnbk");
    let (annotations, problems) = signex_notebook::scan(STALE);
    let scan = NotebookScan {
        folder_found: true,
        files: vec![crate::panels::annotations::NotebookFile {
            path: path.clone(),
            label: "notebook/design.snxnbk".into(),
            annotations,
            problems,
            read_error: None,
        }],
        design: Some(Arc::new(design())),
        references: vec![of_text(&path, STALE, &design())],
        ..NotebookScan::default()
    };
    let annotations = &mut app.ui_state.annotations;
    annotations.target = Some((id, dir.to_path_buf()));
    annotations.scan = Some(Arc::new(scan));
}

fn stale_tab() -> (tempfile::TempDir, Signex, ProjectId) {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), STALE);
    read_lands(&mut app, id, dir.path());
    (dir, app, id)
}

fn tab(app: &Signex, id: ProjectId) -> &super::NotebookTab {
    &app.ui_state.notebook_tabs[&id]
}

fn tab_mut(app: &mut Signex, id: ProjectId) -> &mut super::NotebookTab {
    app.ui_state.notebook_tabs.get_mut(&id).expect("the tab")
}

fn show_card(app: &mut Signex, id: ProjectId, name: &str) {
    send(
        app,
        NotebookMsg::ReferenceShown {
            project_id: id,
            reference: Some(Reference::Component(name.into())),
        },
    );
    assert!(tab(app, id).card.is_some(), "{name}'s card opens");
}

fn window() -> iced::Size {
    iced::Size::new(1600.0, 1000.0)
}

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

#[test]
fn show_in_source_moves_the_cursor_to_the_first_use_and_shows_the_source() {
    let (_dir, mut app, id) = stale_tab();
    show_card(&mut app, id, "U7");
    let pressed: Vec<NotebookMsg> =
        messages_on_click(app.view_notebook_tab(id), window(), "Show in source")
            .into_iter()
            .filter_map(|message| match message {
                Message::Project(ProjectMsg::Notebook(msg)) => Some(msg),
                _ => None,
            })
            .collect();
    assert!(
        pressed.iter().any(|msg| matches!(
            msg,
            NotebookMsg::ShowInSourcePressed { reference, .. }
                if *reference == Reference::Component("U7".into())
        )),
        "the card's button acts on the tab: {pressed:?}"
    );
    tab_mut(&mut app, id).view = ViewMode::Preview;
    send(
        &mut app,
        NotebookMsg::ShowInSourcePressed {
            project_id: id,
            reference: Reference::Component("U7".into()),
        },
    );
    let tab = tab(&app, id);
    assert_eq!(tab.text.as_ref().expect("text").cursor().0, U7_BODY_LINE);
    assert_eq!(tab.view, ViewMode::Split, "the source shows");
}

#[test]
fn show_in_source_from_the_page_menu_moves_the_cursor_too() {
    let (_dir, mut app, id) = stale_tab();
    let r7 = Reference::Component("R7".into());
    tab_mut(&mut app, id).preview.menu = Some(signex_notebook::PageReference {
        reference: r7,
        rect: PageRect {
            page: 0,
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        },
    });
    send(
        &mut app,
        NotebookMsg::PageMenuPicked {
            project_id: id,
            action: signex_notebook::CardAction::ShowInSource,
        },
    );
    assert_eq!(
        tab(&app, id).text.as_ref().unwrap().cursor().0,
        2,
        "R7 first on line 11"
    );
    assert!(tab(&app, id).preview.menu.is_none());
}

#[test]
fn update_all_renames_in_the_tab_and_closes_the_card() {
    let (_dir, mut app, id) = stale_tab();
    show_card(&mut app, id, "R7");
    send(
        &mut app,
        NotebookMsg::UpdateAllStalePressed { project_id: id },
    );
    let text = body(&app, id);
    assert_eq!(text.matches("#component(\"R17\")").count(), 2, "{text}");
    assert!(!text.contains("#component(\"R7\")"), "{text}");
    assert!(
        text.contains("#component(\"U7\")"),
        "a deleted part waits: {text}"
    );
    assert!(tab(&app, id).card.is_none(), "the card closes");
}

fn anchor() -> PageRect {
    PageRect {
        page: 0,
        x: 72.0,
        y: 100.0,
        width: 30.0,
        height: 12.0,
    }
}

#[test]
fn a_card_from_a_references_row_has_no_anchor() {
    let (_dir, mut app, id) = stale_tab();
    tab_mut(&mut app, id).preview.card_anchor = Some(anchor());
    show_card(&mut app, id, "R7");
    assert!(tab(&app, id).preview.card_anchor.is_none());
    assert_eq!(
        card_place(tab(&app, id), 1600.0),
        CardPlace::InLane { top: 0.0 },
        "it sits at the lane's top"
    );
}

#[test]
fn an_anchored_card_is_level_with_its_reference_and_follows_the_scroll() {
    let (_dir, mut app, id) = stale_tab();
    show_card(&mut app, id, "R7");
    let t = tab_mut(&mut app, id);
    t.preview.card_anchor = Some(anchor());
    t.preview.zoom = Zoom::Percent(100);
    let CardPlace::InLane { top } = card_place(tab(&app, id), 1600.0) else {
        panic!("a wide window keeps the lane");
    };
    // 100 points at 100 % are 133 pixels, below the navigator.
    assert!((133.0..200.0).contains(&top), "{top}");
    tab_mut(&mut app, id).preview.scroll_y = 100.0;
    let CardPlace::InLane { top: scrolled } = card_place(tab(&app, id), 1600.0) else {
        panic!("still in the lane");
    };
    assert!((top - scrolled - 100.0).abs() < 0.01, "{top} {scrolled}");
    let other_page = PageRect {
        page: 1,
        ..anchor()
    };
    tab_mut(&mut app, id).preview.card_anchor = Some(other_page);
    assert_eq!(
        card_place(tab(&app, id), 1600.0),
        CardPlace::InLane { top: 0.0 },
        "an anchor on a page not shown places nothing"
    );
}

#[test]
fn a_preview_scroll_is_kept_for_the_card_place() {
    let (_dir, mut app, id) = stale_tab();
    send(
        &mut app,
        NotebookMsg::PreviewScrolled {
            project_id: id,
            x: 0.0,
            y: 40.0,
        },
    );
    assert_eq!(tab(&app, id).preview.scroll_y, 40.0);
}

#[test]
fn in_a_narrow_window_the_card_goes_over_the_page_below_its_reference() {
    let (_dir, mut app, id) = stale_tab();
    show_card(&mut app, id, "R7");
    let t = tab_mut(&mut app, id);
    t.preview.card_anchor = Some(anchor());
    t.preview.zoom = Zoom::Percent(100);
    assert_eq!(card_place(tab(&app, id), 900.0), CardPlace::OverPage);
    let under = over_page_top(tab(&app, id), 400.0);
    let CardPlace::InLane { top: level } = card_place(tab(&app, id), 1600.0) else {
        panic!("wide");
    };
    assert!(
        under > level,
        "below the reference, not level: {under} {level}"
    );
    // Laid out at that width, the card shows over the preview pane (the
    // lane does not open for it), inside the window.
    let narrow = iced::Size::new(900.0, 1000.0);
    let preview_left = narrow.width - preview_width(tab(&app, id), narrow.width, false);
    let texts = lay_out_texts(app.view_notebook_tab(id), narrow);
    let reason = texts
        .iter()
        .find(|t| plain(&t.text).contains("was renamed to R17"))
        .unwrap_or_else(|| panic!("the card shows: {texts:#?}"));
    assert!(
        reason.bounds.x >= preview_left - 1.0,
        "over the preview: {reason:?}"
    );
    assert!(reason.bounds.x + reason.bounds.width <= narrow.width + 0.5);
}

#[test]
fn the_lane_close_sits_at_the_lane_far_side() {
    let (_dir, mut app, id) = stale_tab();
    show_card(&mut app, id, "R7");
    let texts = lay_out_texts(app.view_notebook_tab(id), window());
    let close = texts
        .iter()
        .filter(|t| t.text == "Close")
        .max_by(|a, b| a.bounds.x.total_cmp(&b.bounds.x))
        .expect("the lane's Close");
    let lane_left = window().width - crate::styles::TypeScale::DEFAULT.body * LANE_EMS;
    assert!(
        close.bounds.x > lane_left + (window().width - lane_left) / 2.0,
        "Close is on the right half of the lane: {close:?}"
    );
    let next = texts
        .iter()
        .find(|t| t.text == "Next page")
        .expect("the navigator");
    assert!(
        next.bounds.x + next.bounds.width <= lane_left,
        "Next page stays in the preview"
    );
}

#[test]
fn the_references_panel_groups_stale_parts_and_nets_with_their_details() {
    let (_dir, mut app, id) = stale_tab();
    send(
        &mut app,
        NotebookMsg::PanelPicked {
            project_id: id,
            panel: SidePanel::References,
        },
    );
    let texts: Vec<String> = lay_out_texts(app.view_notebook_tab(id), window())
        .into_iter()
        .map(|t| plain(&t.text))
        .collect();
    let at = |wanted: &str| {
        texts
            .iter()
            .position(|t| t == wanted)
            .unwrap_or_else(|| panic!("no {wanted:?}: {texts:#?}"))
    };
    let (stale, parts, nets) = (at("Stale · 2"), at("Parts · 1"), at("Nets · 1"));
    assert!(stale < parts && parts < nets, "Stale, Parts, Nets in order");
    assert!(at("now R17") > stale && at("now R17") < parts);
    assert!(at("not in the design") < parts);
    assert!(at("4.7µH · 1 use") > parts);
    assert!(at("1 pin · 1 use") > nets);
}

#[test]
fn a_stale_report_entry_has_two_uses_for_r7() {
    // The fixture as the panel and Update all read it.
    let report = of_text(Path::new("/p/notebook/design.snxnbk"), STALE, &design()).report;
    let r7: &ResolvedReference = report
        .get(&Reference::Component("R7".into()))
        .expect("R7 is used");
    assert!(r7.is_stale());
    assert_eq!(r7.uses(), 2);
    assert_eq!(report.stale_count(), 2);
}

/// The uses of R7 the shown page of the last good compile prints.
fn r7_on_shown_page(app: &Signex, id: ProjectId) -> usize {
    let t = tab(app, id);
    let notebook = (t.compile.last_good.as_ref())
        .and_then(|good| good.notebook.clone())
        .expect("pages");
    (notebook.references_on(t.page).into_iter())
        .filter(|found| found.reference == Reference::Component("R7".into()))
        .count()
}

/// #3470: a stale card's "In this page" is counted when the card is set
/// and again when a good compile lands with a changed page; the lane
/// shows the kept count and does not walk the page itself.
#[test]
fn a_stale_cards_uses_on_the_page_are_counted_when_the_card_or_compile_changes() {
    use iced::widget::text_editor::{Action, Edit, Motion};

    let (_dir, mut app, id) = stale_tab();
    assert_eq!(tab(&app, id).card_on_page, None, "no card yet");
    show_card(&mut app, id, "R7");
    assert_eq!(r7_on_shown_page(&app, id), 2, "the fixture prints two");
    assert_eq!(tab(&app, id).card_on_page, Some(2), "counted as it opens");

    // A third use typed at the end: the compile that lands prints three.
    let typed = |action| NotebookMsg::TextActed {
        project_id: id,
        action,
    };
    send(&mut app, typed(Action::Move(Motion::DocumentEnd)));
    let third = Arc::new("Once more #component(\"R7\").\n".to_string());
    send(&mut app, typed(Action::Edit(Edit::Paste(third))));
    assert!(tab(&app, id).card.is_some(), "the card stays open");
    assert_eq!(r7_on_shown_page(&app, id), 3, "the new compile landed");
    assert_eq!(tab(&app, id).card_on_page, Some(3), "counted as it lands");

    // The lane draws the kept count, not one of its own.
    tab_mut(&mut app, id).card_on_page = Some(9);
    let texts = lay_out_texts(app.view_notebook_tab(id), window());
    assert!(
        texts.iter().any(|t| plain(&t.text) == "9 of 2 uses"),
        "{texts:#?}"
    );
}
