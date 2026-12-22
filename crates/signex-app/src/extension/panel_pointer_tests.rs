//! #4151: an extension panel's body reports the pointer, the panel under it
//! being the one keys go to. The whole area between the bars is the body,
//! below a short scrolled content too; the title bar and the tab strip are
//! not.

use iced::widget::Space;
use iced::{Element, Point, Size, Widget as _};

use super::panel_body_tests::{dock_with, grid, right_region};
use super::panel_chrome_tests::REGION;
use super::points::ExtensionPanelKind;
use super::*;
use crate::app::Signex;
use crate::dock::{DockArea, DockMessage, FloatingPanel, PanelPosition};
use crate::kit::metrics::PANEL_TITLE_HEIGHT;
use crate::layout_probe::messages_for_moves;
use crate::panels::PanelKind;

const KEY: &str = "ext.pointer.notes";
const TITLE: MessageId = signex_i18n::ids::PANELS_KIND_HISTORY;

/// A body with no rows: everything under the title bar is empty body.
struct Empty;

impl ExtensionView for Empty {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }
}

struct Pointer;

impl Extension for Pointer {
    fn name(&self) -> &str {
        "pointer"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .panels
            .add(KEY, TITLE, PanelPosition::Right, Empty)
            .expect("the panel");
    }
}

fn host() -> (ExtensionHost, ExtensionPanelKind) {
    let host = ExtensionHost::install(vec![Box::new(Pointer)]).expect("installs");
    let kind = host.panel(KEY).expect("the panel");
    (host, kind)
}

/// The pointer messages among `sent`, in order.
fn pointer(sent: &[DockMessage]) -> Vec<(&'static str, &'static str)> {
    sent.iter()
        .filter_map(|message| match message {
            DockMessage::ExtensionPanelPointerEntered(key) => Some(("entered", *key)),
            DockMessage::ExtensionPanelPointerLeft(key) => Some(("left", *key)),
            _ => None,
        })
        .collect()
}

/// Over the title text.
fn title_bar() -> Point {
    Point::new(40.0, PANEL_TITLE_HEIGHT / 2.0)
}

/// Over the first tab of the strip at the region's foot.
fn tab() -> Point {
    Point::new(30.0, REGION.height - 4.0)
}

/// In the body, well below its empty content.
fn body() -> Point {
    Point::new(REGION.width / 2.0, REGION.height / 2.0)
}

fn moves_over_the_dock(points: &[Point]) -> Vec<(&'static str, &'static str)> {
    let (app, _boot) = Signex::new();
    let (host, kind) = host();
    let dock = dock_with(kind);
    pointer(&messages_for_moves(
        right_region(&dock, &app, &host),
        REGION,
        points,
    ))
}

#[test]
fn the_docked_body_reports_the_pointer_entering_and_leaving() {
    assert_eq!(
        moves_over_the_dock(&[body(), title_bar()]),
        [("entered", KEY), ("left", KEY)]
    );
    assert_eq!(
        moves_over_the_dock(&[body(), tab()]),
        [("entered", KEY), ("left", KEY)]
    );
}

#[test]
fn the_title_bar_and_the_tab_are_not_the_body() {
    assert!(moves_over_the_dock(&[title_bar()]).is_empty());
    assert!(moves_over_the_dock(&[tab()]).is_empty());
    assert!(moves_over_the_dock(&[title_bar(), tab()]).is_empty());
}

/// A floating card reports the pointer over its body too.
#[test]
fn a_floating_body_reports_the_pointer() {
    let (app, _boot) = Signex::new();
    let (host, kind) = host();
    let mut dock = DockArea::new();
    dock.floating.push(FloatingPanel {
        kind: PanelKind::Extension(kind),
        x: 0.0,
        y: 0.0,
        width: REGION.width,
        height: REGION.height,
        dragging: false,
    });
    let card = dock
        .view_floating_panel(0, &app.document_view.panel_ctx, &app.library, &host, grid())
        .expect("the card");
    let size = Size::new(REGION.width, REGION.height + PANEL_TITLE_HEIGHT);
    let sent = messages_for_moves(card, size, &[body(), title_bar()]);
    assert_eq!(pointer(&sent), [("entered", KEY), ("left", KEY)]);
}
