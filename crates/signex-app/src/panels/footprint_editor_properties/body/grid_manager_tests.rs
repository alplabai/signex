//! #3284: the footprint Grid Manager matches the board's: a caption that the
//! order is the priority, a ⋯ menu per row (the base grid: Properties only),
//! and the Origin and Properties fields under a row.

use super::tests::{app_with_eight_pads, panel_ctx, texts};
use crate::app::{Message, Signex};
use crate::layout_probe::LaidOutText;
use crate::panels::{FpGridMsg, PanelMsg};

fn grid(app: &mut Signex, msg: FpGridMsg) {
    let _ = app.update(Message::Dock(crate::dock::DockMessage::Panel(
        PanelMsg::FpEditorGrid(msg),
    )));
}

fn shown(app: &Signex) -> Vec<LaidOutText> {
    let mut fp = panel_ctx(app);
    fp.props_page = Some(crate::library::editor::footprint::state::FootprintPropsPage::SnapGrid);
    texts(app, &fp)
}

/// How many laid-out texts read exactly `label`; counted, because a word
/// like "Delete" may head another section too.
fn count(texts: &[LaidOutText], label: &str) -> usize {
    texts.iter().filter(|t| t.text == label).count()
}

const MENU: [&str; 6] = [
    "Color",
    "Origin",
    "Properties",
    "Move Up",
    "Move Down",
    "Delete",
];

#[test]
fn a_caption_says_the_order_is_the_priority() {
    let app = app_with_eight_pads();
    let texts = shown(&app);
    let caption = texts
        .iter()
        .find(|t| t.text.starts_with("Priority follows the order"))
        .unwrap_or_else(|| panic!("the caption is missing: {texts:#?}"));
    assert!(
        caption.text.contains("Drag a row by its handle"),
        "{caption:?}"
    );
    assert!(caption.text.contains("⋯ menu"), "{caption:?}");
}

#[test]
fn an_extra_grid_menu_has_color_origin_properties_moves_and_delete() {
    let mut app = app_with_eight_pads();
    grid(&mut app, FpGridMsg::Added);
    let closed = shown(&app);

    grid(&mut app, FpGridMsg::MenuToggled(0));
    let open = shown(&app);
    for label in MENU {
        assert_eq!(
            count(&open, label),
            count(&closed, label) + 1,
            "{label:?}: {open:#?}"
        );
    }

    grid(&mut app, FpGridMsg::MenuToggled(0));
    let again = shown(&app);
    for label in MENU {
        assert_eq!(count(&again, label), count(&closed, label), "{label:?}");
    }
}

#[test]
fn the_base_grid_menu_has_properties_only() {
    let mut app = app_with_eight_pads();
    grid(&mut app, FpGridMsg::Added);
    let closed = shown(&app);

    grid(&mut app, FpGridMsg::MenuToggled(1));
    let open = shown(&app);
    for label in MENU {
        let extra = usize::from(label == "Properties");
        assert_eq!(
            count(&open, label),
            count(&closed, label) + extra,
            "{label:?}: {open:#?}"
        );
    }
}

#[test]
fn origin_and_properties_show_their_fields_under_the_row() {
    let mut app = app_with_eight_pads();
    grid(&mut app, FpGridMsg::Added);
    let closed = shown(&app);

    grid(&mut app, FpGridMsg::OriginToggled(0));
    let origin = shown(&app);
    assert_eq!(count(&origin, "Origin X"), count(&closed, "Origin X") + 1);
    assert_eq!(count(&origin, "Origin Y"), count(&closed, "Origin Y") + 1);
    assert_eq!(
        count(&origin, "Display and multiplier…"),
        0,
        "Properties only"
    );

    grid(&mut app, FpGridMsg::OriginToggled(0));
    grid(&mut app, FpGridMsg::PropertiesToggled(0));
    let properties = shown(&app);
    assert_eq!(
        count(&properties, "Origin X"),
        count(&closed, "Origin X") + 1
    );
    assert_eq!(count(&properties, "Display and multiplier…"), 1);
}
