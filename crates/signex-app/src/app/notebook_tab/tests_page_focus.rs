//! The page's references from the keyboard (#3212) and a card over the
//! page kept clear of equations (#3218), mockup row 196, driven through
//! `Signex::update`: a click gives the page the keyboard and a key in the
//! editor takes it back; Tab and Shift+Tab move through the references in
//! reading order across pages, each opening its card; the context-menu
//! key opens the focused reference's menu; in a narrow window the card of
//! a reference just above a display equation does not cover it.

use std::path::Path;
use std::sync::Arc;

use iced::widget::text_editor::{Action, Motion};
use signex_notebook::{Area, DesignIndex, DesignNet, DesignPart, PinName, Reference};

use super::tests::{app_with_notebook, send};
use super::view::place::{
    CARD_HEIGHT_EMS, CardPlace, LANE_EMS, OverPage, card_place, equations_on_pane, over_page_spot,
    over_page_top, preview_width,
};
use super::{NotebookMsg, Zoom};
use crate::app::Signex;
use crate::app::notebook_references::of_text;
use crate::app::state::ProjectId;
use crate::panels::annotations::NotebookScan;
use crate::styles::{Spacing, TypeScale};

/// Page 1: R7 and +3V3 on a line, R8 just above a display equation; page
/// 2: R20.
const TWO_PAGES: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
    #import \"@signex/notebook:0.1.0\": *\n\
    = Power stage\n\
    The divider #component(\"R7\") sets #net(\"+3V3\").\n\
    \n\
    The set point of #component(\"R8\") is\n\
    $ V_\"out\" = V_\"ref\" (1 + R_1 / R_2) $\n\
    #pagebreak()\n\
    = Sensing\n\
    The sense resistor #component(\"R20\") reads it.\n";

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

fn design() -> DesignIndex {
    let part = |designator: &str, id: u128| DesignPart {
        designator: designator.into(),
        id: uuid::Uuid::from_u128(id),
        value: "10k".into(),
        description: String::new(),
        footprint: String::new(),
        sheet: "power.snxsch".into(),
        fitted_in: Vec::new(),
        variant_count: 0,
        pins: Vec::new(),
    };
    DesignIndex::new(
        vec![part("R7", 7), part("R8", 8), part("R20", 20)],
        vec![DesignNet {
            name: "+3V3".into(),
            pins: vec![PinName {
                component: "R7".into(),
                pin: "1".into(),
            }],
            sheets: vec!["power.snxsch".into()],
        }],
    )
}

/// The notebook open with its project's read landed, so cards open.
fn focus_tab() -> (tempfile::TempDir, Signex, ProjectId) {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), TWO_PAGES);
    read_lands(&mut app, id, dir.path());
    (dir, app, id)
}

fn read_lands(app: &mut Signex, id: ProjectId, dir: &Path) {
    let path = dir.join("notebook").join("design.snxnbk");
    let (annotations, problems) = signex_notebook::scan(TWO_PAGES);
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
        references: vec![of_text(&path, TWO_PAGES, &design())],
        ..NotebookScan::default()
    };
    let annotations = &mut app.ui_state.annotations;
    annotations.target = Some((id, dir.to_path_buf()));
    annotations.scan = Some(Arc::new(scan));
}

fn tab(app: &Signex, id: ProjectId) -> &super::NotebookTab {
    &app.ui_state.notebook_tabs[&id]
}

fn tab_mut(app: &mut Signex, id: ProjectId) -> &mut super::NotebookTab {
    app.ui_state.notebook_tabs.get_mut(&id).expect("the tab")
}

fn focused(app: &Signex, id: ProjectId) -> Option<String> {
    let focus = tab(app, id).preview.focus.as_ref()?;
    Some(focus.reference.name())
}

fn step(app: &mut Signex, id: ProjectId, forward: bool) -> Option<String> {
    send(
        app,
        NotebookMsg::ReferenceFocusStepped {
            project_id: id,
            forward,
        },
    );
    focused(app, id)
}

#[test]
fn a_click_on_the_page_gives_it_the_keys_and_an_editor_key_takes_them_back() {
    let (_dir, mut app, id) = focus_tab();
    assert!(!tab(&app, id).preview.has_keys);
    send(&mut app, NotebookMsg::PageClicked { project_id: id });
    assert!(tab(&app, id).preview.has_keys);
    assert_eq!(step(&mut app, id, true).as_deref(), Some("R7"));
    send(
        &mut app,
        NotebookMsg::TextActed {
            project_id: id,
            action: Action::Move(Motion::Right),
        },
    );
    assert!(!tab(&app, id).preview.has_keys);
    assert!(tab(&app, id).preview.focus.is_none(), "the ring goes");
}

#[test]
fn tab_follows_reading_order_onto_the_next_page_and_opens_each_card() {
    let (_dir, mut app, id) = focus_tab();
    send(&mut app, NotebookMsg::PageClicked { project_id: id });
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(step(&mut app, id, true).expect("a reference"));
        let t = tab(&app, id);
        let focus = t.preview.focus.clone().expect("focused");
        assert_eq!(t.page, focus.rect.page, "its page shows");
        if focus.reference != Reference::Net("+3V3".into()) {
            assert!(t.card.is_some(), "{}'s card opens", seen.last().unwrap());
            assert_eq!(t.preview.card_anchor, Some(focus.rect), "level with it");
        }
    }
    assert_eq!(seen, ["R7", "+3V3", "R8", "R20"]);
    assert!(tab(&app, id).preview.held, "the page Tab turned to stays");
    // Past the last it wraps to the first, and Shift+Tab goes back.
    assert_eq!(step(&mut app, id, true).as_deref(), Some("R7"));
    assert_eq!(tab(&app, id).page, 0);
    assert_eq!(step(&mut app, id, false).as_deref(), Some("R20"));
    assert_eq!(step(&mut app, id, false).as_deref(), Some("R8"));
}

#[test]
fn the_context_menu_key_opens_the_focused_references_menu() {
    let (_dir, mut app, id) = focus_tab();
    send(&mut app, NotebookMsg::PageClicked { project_id: id });
    send(
        &mut app,
        NotebookMsg::FocusedReferenceMenuRequested { project_id: id },
    );
    assert!(tab(&app, id).preview.menu.is_none(), "nothing focused yet");
    step(&mut app, id, true);
    send(
        &mut app,
        NotebookMsg::FocusedReferenceMenuRequested { project_id: id },
    );
    let menu = tab(&app, id).preview.menu.clone().expect("the menu opens");
    assert_eq!(menu.reference, Reference::Component("R7".into()));
}

/// The card of `name`, opened from its place on `page` (shown) at Fit
/// width.
fn anchored_card(app: &mut Signex, id: ProjectId, name: &str, page: usize) {
    send(
        app,
        NotebookMsg::ReferenceShown {
            project_id: id,
            reference: Some(Reference::Component(name.into())),
        },
    );
    assert!(tab(app, id).card.is_some(), "{name}'s card opens");
    let notebook = tab(app, id)
        .compile
        .last_good
        .as_ref()
        .and_then(|good| good.notebook.clone())
        .expect("pages");
    let found = notebook
        .references_on(page)
        .into_iter()
        .find(|found| found.reference == Reference::Component(name.into()))
        .expect("on its page");
    let t = tab_mut(app, id);
    t.preview.card_anchor = Some(found.rect);
    // The whole page across the narrow pane, the centred equation under
    // the card.
    t.preview.zoom = Zoom::FitWidth;
}

fn card_area(at: OverPage, preview: f32) -> Area {
    Area {
        x: f64::from(at.left),
        y: f64::from(at.top),
        width: f64::from((preview - SP.m * 2.0).clamp(0.0, TS.body * LANE_EMS)),
        height: f64::from(TS.body * CARD_HEIGHT_EMS),
    }
}

#[test]
fn in_a_narrow_window_a_card_above_an_equation_moves_clear_of_it() {
    let (_dir, mut app, id) = focus_tab();
    anchored_card(&mut app, id, "R8", 0);
    assert_eq!(card_place(tab(&app, id), 900.0), CardPlace::OverPage);
    let preview = preview_width(tab(&app, id), 900.0, false);
    let equations = equations_on_pane(tab(&app, id), preview);
    assert_eq!(equations.len(), 1, "{equations:?}");
    let default = OverPage {
        left: SP.m,
        top: over_page_top(tab(&app, id), preview),
    };
    assert!(
        card_area(default, preview).overlaps(&equations[0]),
        "below R8 the card would cover the equation: {default:?} {equations:?}"
    );
    let placed = over_page_spot(tab(&app, id), preview, 1000.0);
    assert!(
        !card_area(placed, preview).overlaps(&equations[0]),
        "{placed:?} {equations:?}"
    );
    assert!(placed.top >= 0.0 && placed.top + TS.body * CARD_HEIGHT_EMS <= 1000.0);
}

#[test]
fn a_card_with_no_equation_near_stays_below_its_reference() {
    let (_dir, mut app, id) = focus_tab();
    send(
        &mut app,
        NotebookMsg::PagePicked {
            project_id: id,
            page: 1,
        },
    );
    anchored_card(&mut app, id, "R20", 1);
    let preview = preview_width(tab(&app, id), 900.0, false);
    assert!(equations_on_pane(tab(&app, id), preview).is_empty());
    let default = OverPage {
        left: SP.m,
        top: over_page_top(tab(&app, id), preview),
    };
    assert!(default.top > 0.0, "under its reference");
    assert_eq!(over_page_spot(tab(&app, id), preview, 1000.0), default);
}
