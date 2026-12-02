//! The footprint Properties pages (mockup row 124, Caner 2026-12-02): the
//! Footprint, Snap & Grid and Sketch pages each show alone, the page opens by
//! mode until one is picked, a click picks and the tab remembers it, and the
//! header carries the DOF count.

use super::tests::{app_with_eight_pads, body, has, panel_ctx, texts, top_of};
use crate::layout_probe::{lay_out_texts, messages_on_click_at};
use crate::panels::{FootprintModeKind, FootprintPropsPage, PanelMsg};

const DOCK: iced::Size = iced::Size::new(300.0, 4000.0);

/// The Footprint page holds the footprint's own sections and the 3D model,
/// and nothing of the other pages.
#[test]
fn the_footprint_page_shows_its_sections_and_no_other_page() {
    let app = app_with_eight_pads();
    let mut fp = panel_ctx(&app);
    fp.mode_kind = FootprintModeKind::Pads;
    // Expansion sits under the Courtyard switch; switched off it is greyed
    // and inert, which hides its text from the layout probe.
    fp.auto_fit_courtyard = true;
    let texts = texts(&app, &fp);
    for label in [
        "Footprint",
        "8 pads",
        "Snap & Grid",
        "Sketch",
        "Name",
        "Description",
        "Designator",
        "default",
        "Type",
        "Height (mm)",
        "Version",
        "Units",
        "COURTYARD & SILKSCREEN",
        "Expansion",
        "0.25 mm",
        "3D MODEL",
    ] {
        assert!(has(&texts, label), "{label:?} missing: {texts:#?}");
    }
    for label in ["SNAP OPTIONS", "GRID MANAGER", "SKETCH SOLVE", "Settings"] {
        assert!(!has(&texts, label), "{label:?} shown: {texts:#?}");
    }
    // The page switch sits under the header and above the page.
    assert!(top_of(&texts, "8 pads") < top_of(&texts, "Snap & Grid"));
    assert!(top_of(&texts, "Snap & Grid") < top_of(&texts, "Name"));
    assert!(top_of(&texts, "Name") < top_of(&texts, "COURTYARD & SILKSCREEN"));
    assert!(top_of(&texts, "COURTYARD & SILKSCREEN") < top_of(&texts, "3D MODEL"));
}

/// The Snap & Grid page holds Snap Options and the Grid Manager, the Sketch
/// page the sketch sections; each shows alone.
#[test]
fn the_snap_and_sketch_pages_each_show_alone() {
    let app = app_with_eight_pads();
    let mut fp = panel_ctx(&app);
    fp.props_page = Some(FootprintPropsPage::SnapGrid);
    let snap = texts(&app, &fp);
    assert!(has(&snap, "SNAP OPTIONS") && has(&snap, "GRID MANAGER"));
    assert!(top_of(&snap, "SNAP OPTIONS") < top_of(&snap, "GRID MANAGER"));
    for label in ["COURTYARD & SILKSCREEN", "3D MODEL", "SKETCH SOLVE"] {
        assert!(!has(&snap, label), "{label:?} on Snap & Grid: {snap:#?}");
    }

    fp.props_page = Some(FootprintPropsPage::Sketch);
    let sketch = texts(&app, &fp);
    assert!(has(&sketch, "SKETCH SOLVE"), "{sketch:#?}");
    for label in [
        "COURTYARD & SILKSCREEN",
        "3D MODEL",
        "SNAP OPTIONS",
        "GRID MANAGER",
    ] {
        assert!(!has(&sketch, label), "{label:?} on Sketch: {sketch:#?}");
    }
}

/// Before a page is picked the panel follows the mode; a picked page wins.
#[test]
fn the_page_opens_by_mode_until_one_is_picked() {
    let app = app_with_eight_pads();
    let mut fp = panel_ctx(&app);
    fp.props_page = None;
    fp.mode_kind = FootprintModeKind::Pads;
    assert_eq!(super::shown_page(&fp), FootprintPropsPage::Footprint);
    fp.mode_kind = FootprintModeKind::Sketch;
    assert_eq!(super::shown_page(&fp), FootprintPropsPage::Sketch);
    fp.props_page = Some(FootprintPropsPage::SnapGrid);
    assert_eq!(super::shown_page(&fp), FootprintPropsPage::SnapGrid);
}

/// Clicking a page label asks for that page, and the choice is kept on the
/// editor tab through `update`.
#[test]
fn a_page_click_picks_the_page_and_the_tab_remembers_it() {
    let mut app = app_with_eight_pads();
    let fp = panel_ctx(&app);
    let snap = lay_out_texts(body(&app, &fp), DOCK)
        .into_iter()
        .find(|t| t.text == "Snap & Grid")
        .expect("the Snap & Grid page label")
        .bounds
        .center();
    let on = messages_on_click_at(body(&app, &fp), DOCK, None, snap);
    assert!(
        on.iter().any(|m| matches!(
            m,
            PanelMsg::FpEditorSetPropsPage(FootprintPropsPage::SnapGrid)
        )),
        "{on:?}"
    );
    let _ = app.update(crate::app::Message::Dock(crate::dock::DockMessage::Panel(
        PanelMsg::FpEditorSetPropsPage(FootprintPropsPage::SnapGrid),
    )));
    let kept = app
        .document_view
        .panel_ctx
        .footprint_editor
        .as_deref()
        .and_then(|fp| fp.props_page);
    assert_eq!(kept, Some(FootprintPropsPage::SnapGrid));
}

/// The header carries the DOF count beside the solve state.
#[test]
fn the_header_names_the_solve_state_and_its_dof() {
    use crate::styles::PillTone;
    let app = app_with_eight_pads();
    let mut fp = panel_ctx(&app);
    fp.sketch_state.tone = PillTone::Info;
    fp.sketch_state.label = signex_i18n::ids::EDITORS_SKETCH_UNDER_CONSTRAINED;
    fp.sketch_state.dof = Some(crate::panels::SketchDof::Under { dof: 2 });
    let shown = texts(&app, &fp);
    assert!(
        shown.iter().any(|t| t.text.ends_with("· DOF 2")),
        "{shown:#?}"
    );
    fp.sketch_state.dof = Some(crate::panels::SketchDof::Over { conflicts: 1 });
    let shown = texts(&app, &fp);
    assert!(!shown.iter().any(|t| t.text.contains("DOF")), "{shown:#?}");
}
