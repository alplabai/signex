//! #3395: the net label's Net Class picker follows the selection the moment
//! it changes. A box select or a click that picks a label shows the picker
//! with no other message after it, and so does the style job's answer when it
//! lands on a label already selected.

use std::path::PathBuf;
use std::sync::Arc;

use signex_types::schematic::{Point, SelectedItem, SelectedKind};
use uuid::Uuid;

use super::class_picker::child_label_selected_with;
use crate::app::{Message, Signex, UiMsg};
use crate::canvas::{BoxDirection, CanvasEvent};

/// The child's `LOCAL` label moved to the far end of its wire, clear of the
/// part at the origin; the style job has answered and nothing is selected.
fn label_alone(dir: &str) -> (Signex, Uuid) {
    let (mut app, label, _) = child_label_selected_with(dir, |child| {
        child.labels[0].position = Point::new(10.0, 0.0);
    });
    let path = PathBuf::from(dir).join("child.snxsch");
    let sheet = app.document_state.engines[&path].document().clone();
    app.interaction_state
        .active_canvas_mut()
        .set_render_cache(Some(
            crate::schematic_runtime::SchematicRenderCache::from_sheet(&sheet),
        ));
    app.interaction_state.active_canvas_mut().selected.clear();
    app.update_selection_info();
    app.sync_label_class_pick();
    assert!(picked_net(&app).is_none(), "nothing selected, no picker");
    (app, label)
}

fn picked_net(app: &Signex) -> Option<String> {
    app.document_view
        .panel_ctx
        .net_classes
        .label
        .as_ref()
        .map(|pick| pick.net.clone())
}

fn selected(app: &Signex) -> Vec<SelectedItem> {
    app.interaction_state.active_canvas().selected.clone()
}

#[test]
fn a_box_select_of_a_label_shows_its_net_class_picker() {
    let (mut app, label) = label_alone("/w/pick-sync-box");

    // A crossing box over the label's text, clear of the wire that ends at
    // x = 10: a window box would have to take the wire too, since the
    // label's box reaches left of its anchor.
    let _ = app.update(Message::CanvasEvent(CanvasEvent::BoxSelect {
        x1: 13.0,
        y1: -1.0,
        x2: 10.5,
        y2: 1.0,
        direction: BoxDirection::RightToLeft,
    }));

    assert_eq!(
        selected(&app),
        [SelectedItem::new(label, SelectedKind::Label)]
    );
    assert_eq!(picked_net(&app).as_deref(), Some("/LOCAL"));
}

#[test]
fn a_click_on_a_label_shows_its_net_class_picker() {
    let (mut app, label) = label_alone("/w/pick-sync-click");
    let want = [SelectedItem::new(label, SelectedKind::Label)];

    // The first point on the label's text that the click picks; the check
    // reads the state the picking click left, with no message after it.
    let hit = [-0.9, -0.5, -0.2, 0.2, 0.5, 0.9]
        .into_iter()
        .flat_map(|y| [11.0, 12.0, 13.0].map(|x| (x, y)))
        .find(|&(x, y)| {
            let _ = app.update(Message::CanvasEvent(CanvasEvent::Clicked {
                world_x: x,
                world_y: y,
            }));
            selected(&app) == want
        });

    assert!(hit.is_some(), "no click on the label's text picked it");
    assert_eq!(picked_net(&app).as_deref(), Some("/LOCAL"));
}

#[test]
fn the_style_answer_landing_on_a_selected_label_shows_its_picker() {
    let (mut app, label) = label_alone("/w/pick-sync-answer");
    // The label is selected before the style job has named its net.
    app.ui_state.net_class_styles = Default::default();
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(label, SelectedKind::Label)];
    app.update_selection_info();
    app.sync_label_class_pick();
    assert!(picked_net(&app).is_none(), "the net is not known yet");
    let job = app.plan_net_class_refresh().expect("a style job is owed");
    let answer = job.run();

    let _ = app.update(Message::Ui(UiMsg::NetClassStylesResolved(Arc::new(Ok(
        answer,
    )))));

    assert_eq!(picked_net(&app).as_deref(), Some("/LOCAL"));
}
