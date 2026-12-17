//! #2727 (Caner 2026-12-16): a Guides section under the Grid Manager on the
//! Snap & Grid page, one Grid Manager row per guide with its direction, its
//! position and a box that shows or hides it; direction and position are
//! read-only there.

use super::tests::{app_with_eight_pads, body, has, panel_ctx, texts, top_of};
use crate::app::{FootprintContent, FootprintDocument, Message, Signex};
use crate::layout_probe::{
    lay_out_inputs, lay_out_overlay_texts, messages_on_click_at, messages_on_overlay_click,
};
use crate::library::editor::footprint::snap::{SnapKind, snap_cursor};
use crate::panels::{FootprintEditorPanelContext, FootprintPropsPage, FpGuideMsg, PanelMsg};

const DOCK: iced::Size = iced::Size::new(300.0, 4000.0);

fn panel(app: &mut Signex, msg: PanelMsg) {
    let _ = app.update(Message::Dock(crate::dock::DockMessage::Panel(msg)));
}

/// A vertical guide at 12.5 and a horizontal one at 4.
fn app_with_two_guides() -> Signex {
    let mut app = app_with_eight_pads();
    panel(&mut app, PanelMsg::FpEditorGuideAddVertical);
    panel(
        &mut app,
        PanelMsg::FpEditorGuideSetPosition(0, "12.5".into()),
    );
    panel(&mut app, PanelMsg::FpEditorGuideAddHorizontal);
    panel(&mut app, PanelMsg::FpEditorGuideSetPosition(1, "4".into()));
    app
}

fn snap_grid_page(app: &Signex) -> FootprintEditorPanelContext {
    let mut fp = panel_ctx(app);
    fp.props_page = Some(FootprintPropsPage::SnapGrid);
    fp
}

fn editor(app: &Signex) -> &FootprintDocument {
    let editor = app.document_state.footprint_editors.values().next();
    editor.expect("the footprint editor")
}

#[test]
fn the_guides_sit_under_the_grid_manager_with_direction_and_position() {
    let app = app_with_two_guides();
    let fp = snap_grid_page(&app);
    let shown = texts(&app, &fp);
    for label in [
        "GUIDES",
        "Direction",
        "Position",
        "Vertical",
        "Horizontal",
        "12.500",
        "4.000",
    ] {
        assert!(has(&shown, label), "{label:?} missing: {shown:#?}");
    }
    assert!(top_of(&shown, "GRID MANAGER") < top_of(&shown, "GUIDES"));
    assert!(top_of(&shown, "GUIDES") < top_of(&shown, "Vertical"));
    assert!(top_of(&shown, "Vertical") < top_of(&shown, "Horizontal"));
    // Direction and position are read-only: no field holds them.
    let inputs = lay_out_inputs(body(&app, &fp), DOCK);
    for value in ["12.500", "12.5", "4.000", "4"] {
        assert!(
            !inputs.iter().any(|i| i.text == value),
            "{value:?} is editable: {inputs:#?}"
        );
    }
}

#[test]
fn with_no_guide_the_section_says_so() {
    let app = app_with_eight_pads();
    let shown = texts(&app, &snap_grid_page(&app));
    assert!(has(&shown, "GUIDES"), "{shown:#?}");
    assert!(has(&shown, "No guides"), "{shown:#?}");
    assert!(!has(&shown, "Direction"), "{shown:#?}");
}

/// The box on a guide's row hides it through `update`: the canvas draws
/// and snaps to enabled guides only.
#[test]
fn the_box_on_a_guide_row_hides_and_shows_it() {
    let mut app = app_with_two_guides();
    let fp = snap_grid_page(&app);
    let row_y = texts(&app, &fp)
        .into_iter()
        .find(|t| t.text == "Vertical")
        .expect("the vertical guide's row")
        .bounds
        .center_y();
    // Sweep the row, so the test does not pin the box's column.
    let clicked: Vec<PanelMsg> = (0u16..100)
        .map(|i| iced::Point::new(f32::from(i) * 3.0, row_y))
        .flat_map(|at| messages_on_click_at(body(&app, &fp), DOCK, None, at))
        .collect();
    let toggles: Vec<&PanelMsg> = clicked
        .iter()
        .filter(|m| matches!(m, PanelMsg::FpEditorGuideToggle(_)))
        .collect();
    assert!(!toggles.is_empty(), "the row has no box: {clicked:?}");
    assert!(
        toggles
            .iter()
            .all(|m| matches!(m, PanelMsg::FpEditorGuideToggle(0))),
        "{toggles:?}"
    );

    let near_guide = (12.3, 5.234);
    let snap = |app: &Signex| {
        snap_cursor(
            near_guide,
            None,
            &editor(app).gui.state,
            &FootprintContent::empty(),
            None,
        )
        .kind
    };
    assert_eq!(snap(&app), SnapKind::Guide);

    panel(&mut app, PanelMsg::FpEditorGuideToggle(0));
    assert!(!editor(&app).gui.state.guides[0].enabled);
    assert!(
        editor(&app).gui.state.guides[1].enabled,
        "the other guide stays"
    );
    assert!(!panel_ctx(&app).guides[0].enabled, "the row reads it");
    assert_ne!(snap(&app), SnapKind::Guide, "a hidden guide takes no snap");
    // The row stays listed, greyed, so it can be shown again.
    assert!(has(&texts(&app, &snap_grid_page(&app)), "12.500"));

    panel(&mut app, PanelMsg::FpEditorGuideToggle(0));
    assert!(editor(&app).gui.state.guides[0].enabled);
    assert_eq!(snap(&app), SnapKind::Guide);
}

fn overlay_texts(app: &Signex) -> Vec<String> {
    let fp = snap_grid_page(app);
    let laid = lay_out_overlay_texts(body(app, &fp), DOCK);
    laid.into_iter().map(|t| t.text).collect()
}

/// #2727 (Caner 2026-12-16, mockup row 236): the Guides header's + opens
/// Vertical and Horizontal floating over the list, which stays where it
/// was; a pick arms the guide and closes the menu.
#[test]
fn the_plus_opens_a_menu_over_the_list_and_a_pick_arms_the_guide() {
    let mut app = app_with_two_guides();
    let closed = texts(&app, &snap_grid_page(&app));
    let header_y = top_of(&closed, "GUIDES");
    let plus = closed
        .iter()
        .find(|t| t.text == "+" && (t.bounds.y - header_y).abs() < 12.0)
        .unwrap_or_else(|| panic!("no + on the Guides header: {closed:#?}"));
    let pressed = messages_on_click_at(
        body(&app, &snap_grid_page(&app)),
        DOCK,
        None,
        plus.bounds.center(),
    );
    let sent = |msgs: &[PanelMsg], want: FpGuideMsg| {
        msgs.iter()
            .any(|m| matches!(m, PanelMsg::FpEditorGuide(got) if *got == want))
    };
    assert!(sent(&pressed[..], FpGuideMsg::MenuToggled), "{pressed:?}");
    assert!(overlay_texts(&app).is_empty(), "the menu starts closed");

    panel(&mut app, PanelMsg::FpEditorGuide(FpGuideMsg::MenuToggled));
    let menu = overlay_texts(&app);
    assert_eq!(menu, vec!["Vertical", "Horizontal"], "{menu:?}");
    let open = texts(&app, &snap_grid_page(&app));
    for row in ["12.500", "4.000"] {
        assert_eq!(top_of(&open, row), top_of(&closed, row), "{row} moved");
    }

    let fp = snap_grid_page(&app);
    let laid = lay_out_overlay_texts(body(&app, &fp), DOCK);
    let picked = messages_on_overlay_click(body(&app, &fp), DOCK, "Horizontal", &laid);
    assert!(
        sent(&picked[..], FpGuideMsg::HorizontalPicked),
        "{picked:?}"
    );
    panel(
        &mut app,
        PanelMsg::FpEditorGuide(FpGuideMsg::HorizontalPicked),
    );
    assert!(overlay_texts(&app).is_empty(), "a pick closes the menu");
    let add = editor(&app).gui.state.guide_add;
    // The horizontal direction, as a Horizontal pick arms it.
    let mut probe = add;
    probe.apply(FpGuideMsg::HorizontalPicked);
    let horizontal = probe.armed.expect("a pick arms a direction");
    assert_eq!(add.armed, Some(horizontal));
    assert_eq!(editor(&app).gui.state.guides.len(), 2, "a pick only arms");
}
