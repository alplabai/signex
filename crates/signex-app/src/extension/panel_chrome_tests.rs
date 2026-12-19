//! `PanelChrome::OwnHeader`: the host draws no title bar for the panel and
//! hands its view the controls of the place it is in (`header_controls`)
//! and a drag handle (`header_drag`). A view that leaves them out gets the
//! host's slim row, so no panel loses its close or its drag. `Host` is the
//! default and draws the title bar as before. The panel window's tests are
//! in `app/view/detached_panel.rs`, with these fixtures.

use iced::widget::{Column, Row, container};
use iced::{Alignment, Element, Length, Point, Size, Widget as _};

use super::panel_body_tests::{dock_with, grid, right_region};
use super::panel_controls::{ControlPlace, HeaderControls, HeaderUse, HostControl};
use super::points::{ExtensionPanelKind, PanelBodyMode, PanelChrome, Panels, RegisterError};
use super::*;
use crate::app::{Message, Signex};
use crate::dock::{DockArea, DockMessage, FloatingPanel, PanelPosition};
use crate::layout_probe::{lay_out_texts, messages_on_click_at};
use crate::panels::PanelKind;
use crate::task_driver::TaskDriver;

pub(crate) const KEY: &str = "ext.headed.chat";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_HISTORY;
/// The panel's own header text and its body line.
pub(crate) const HEADER: &str = "the panel's own header";
const BODY: &str = "the panel's body";
pub(crate) const REGION: Size = Size::new(300.0, 240.0);

/// What the panel's view does with what the host hands it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Draws {
    /// The controls at the end of its header, and the header as the drag.
    Everything,
    /// The controls, but not the drag.
    ControlsOnly,
    /// Neither.
    Nothing,
    /// Asks for the controls and throws them away.
    DroppedControls,
}

struct Body {
    draws: Draws,
}

impl ExtensionView for Body {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let title: Element<'a, ExtensionMsg> =
            container(signex_widgets::text(signex_i18n::UserText::new(HEADER)).boxed())
                .width(Length::Fill)
                .boxed();
        let mut row = Row::<Element<'a, ExtensionMsg>>::new()
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .push(title);
        match self.draws {
            Draws::Everything | Draws::ControlsOnly => row = row.push(cx.header_controls()),
            Draws::DroppedControls => drop(cx.header_controls()),
            Draws::Nothing => {}
        }
        let header = row.boxed();
        let header = if self.draws == Draws::Everything {
            cx.header_drag(header)
        } else {
            header
        };
        Column::<Element<'a, ExtensionMsg>>::new()
            .push(header)
            .push(signex_widgets::text(signex_i18n::UserText::new(BODY)).boxed())
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed()
    }
}

struct Headed {
    chrome: Option<PanelChrome>,
    draws: Draws,
}

impl Extension for Headed {
    fn name(&self) -> &str {
        "headed"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let added = points
            .panels
            .add(KEY, TITLE, PanelPosition::Right, Body { draws: self.draws })
            .expect("added");
        let added = added.with_body(PanelBodyMode::Fill);
        let added = match self.chrome {
            Some(chrome) => added.with_chrome(chrome),
            None => added,
        };
        points.panels.set(added).expect("set");
    }
}

pub(crate) fn host_with(
    chrome: Option<PanelChrome>,
    draws: Draws,
) -> (ExtensionHost, ExtensionPanelKind) {
    let host = ExtensionHost::install(vec![Box::new(Headed { chrome, draws })]).expect("installs");
    let kind = host.panel(KEY).expect("the panel");
    (host, kind)
}

pub(crate) fn own(draws: Draws) -> (ExtensionHost, ExtensionPanelKind) {
    host_with(Some(PanelChrome::OwnHeader), draws)
}

/// The panel's name, as the title bar and the tab write it.
pub(crate) fn name(app: &Signex) -> String {
    signex_i18n::t!(app.document_view.panel_ctx.i18n, TITLE).to_string()
}

pub(crate) fn count(texts: &[crate::layout_probe::LaidOutText], what: &str) -> usize {
    texts.iter().filter(|t| t.text == what).count()
}

/// Over the last 24 px button of a header row at the top of the panel.
pub(crate) fn last_button() -> Point {
    Point::new(REGION.width - 12.0, 12.0)
}

/// Over the button before the last one.
pub(crate) fn second_last_button() -> Point {
    Point::new(REGION.width - 36.0, 12.0)
}

/// Over the header's empty area.
pub(crate) fn empty_header() -> Point {
    Point::new(REGION.width / 2.0, 12.0)
}

/// Over the host's slim row, left of its buttons.
pub(crate) fn slim_row() -> Point {
    Point::new(8.0, 8.0)
}

/// Over the last button of the host's slim row.
pub(crate) fn slim_last_button() -> Point {
    let xs = crate::styles::Spacing::DEFAULT.xs;
    Point::new(REGION.width - xs - 4.0, xs + 4.0)
}

/// The host's answers to the controls among `sent`.
fn host_answers(sent: &[DockMessage]) -> Vec<Message> {
    sent.iter()
        .filter_map(|m| match m {
            DockMessage::Extension(message) => {
                message.payload::<HostControl>().map(HostControl::message)
            }
            _ => None,
        })
        .collect()
}

/// The messages of `sent` that are not the panel's controls: the host's own.
fn natives(sent: &[DockMessage]) -> Vec<DockMessage> {
    sent.iter()
        .filter(|m| !matches!(m, DockMessage::Extension(_)))
        .cloned()
        .collect()
}

fn blank_panels() -> Panels {
    let mut panels = Panels::for_tests(ExtensionId::new("headed").expect("valid name"));
    let body = Body {
        draws: Draws::Nothing,
    };
    panels
        .add(KEY, TITLE, PanelPosition::Right, body)
        .expect("added");
    panels
}

#[test]
fn the_default_chrome_is_the_hosts() {
    let (_, kind) = host_with(None, Draws::Nothing);
    assert_eq!(kind.chrome(), PanelChrome::Host);
    assert_eq!(PanelChrome::default(), PanelChrome::Host);
}

#[test]
fn set_registers_the_chrome_and_it_is_not_the_identity() {
    let mut panels = blank_panels();
    let added = panels.find(KEY).expect("added");
    assert_eq!(
        panels.set(added.with_chrome(PanelChrome::OwnHeader)),
        Ok(())
    );
    let found = panels.find(KEY).expect("still there");
    assert_eq!(found.chrome(), PanelChrome::OwnHeader);
    assert_eq!(found, added);
    let (host, kind) = own(Draws::Nothing);
    assert_eq!(kind.chrome(), PanelChrome::OwnHeader);
    assert_eq!(host.panels(), [kind]);
}

#[test]
fn set_with_a_chrome_still_refuses_a_key_that_was_not_added() {
    let mut panels = blank_panels();
    let mut other = Panels::for_tests(ExtensionId::new("headed").expect("valid name"));
    let body = Body {
        draws: Draws::Nothing,
    };
    let unknown = other
        .add("ext.headed.other", TITLE, PanelPosition::Right, body)
        .expect("added there");
    assert_eq!(
        panels.set(unknown.with_chrome(PanelChrome::OwnHeader)),
        Err(RegisterError::NotRegistered("ext.headed.other".to_owned()))
    );
    assert_eq!(
        panels.find(KEY).map(ExtensionPanelKind::chrome),
        Some(PanelChrome::Host)
    );
}

/// A copy of the kind taken before `set` draws the registered chrome.
#[test]
fn a_kind_copy_from_before_set_draws_the_registered_chrome() {
    let (host_own, _) = own(Draws::Nothing);
    let (_, plain) = host_with(None, Draws::Nothing);
    assert!(crate::dock::has_own_header(
        &host_own,
        PanelKind::Extension(plain)
    ));
    assert!(!crate::dock::has_own_header(&host_own, PanelKind::Projects));
}

/// The host sees what the view drew of what it was handed, by the messages
/// of the controls that are in the element the view returned.
#[test]
fn the_host_sees_what_the_view_drew_of_the_controls() {
    let app = Signex::new().0;
    let ctx = &app.document_view.panel_ctx;
    let place = ControlPlace::Floating { index: 0 };
    let drawn = |draws| {
        let (host, kind) = own(draws);
        let spec = HeaderControls {
            place,
            theme: ctx.theme_id,
        };
        let cx = ViewContext::new(&ctx.tokens, &ctx.i18n);
        let (element, used) = host.view_panel_with(kind, cx, Some(spec));
        drop(element);
        used
    };
    assert!(drawn(Draws::Everything).covers(place));
    assert!(
        !drawn(Draws::ControlsOnly).covers(place),
        "a floating card needs the drag too"
    );
    assert!(!drawn(Draws::Nothing).covers(place));
    assert!(
        !drawn(Draws::DroppedControls).covers(place),
        "asked for, not drawn"
    );
    assert_eq!(drawn(Draws::DroppedControls), HeaderUse::default());
    // Docked, there is no drag to need.
    let docked = ControlPlace::Docked {
        position: PanelPosition::Right,
        index: 0,
    };
    assert!(drawn(Draws::ControlsOnly).covers(docked));
    assert!(!drawn(Draws::Nothing).covers(docked));
}

/// A view of a panel the host draws the header of is handed nothing.
#[test]
fn a_view_of_a_host_header_panel_is_handed_nothing() {
    let app = Signex::new().0;
    let ctx = &app.document_view.panel_ctx;
    let (host, kind) = host_with(None, Draws::Everything);
    let cx = ViewContext::new(&ctx.tokens, &ctx.i18n);
    let (element, used) = host.view_panel_with(kind, cx, None);
    assert_eq!(used, HeaderUse::default());
    assert_eq!(count(&lay_out_texts(element, REGION), HEADER), 1);
}

/// Docked, the host's title bar names the panel (and so does the tab); with
/// the panel's own header the name is on the tab only.
#[test]
fn a_docked_panel_with_its_own_header_has_no_title_bar() {
    let (app, _boot) = Signex::new();
    let title = name(&app);
    let drawn = |chrome| {
        let (host, kind) = host_with(chrome, Draws::Everything);
        let dock = dock_with(kind);
        let texts = lay_out_texts(right_region(&dock, &app, &host), REGION);
        assert_eq!(count(&texts, HEADER), 1, "{texts:#?}");
        count(&texts, &title)
    };
    let host_names = drawn(None);
    let own_names = drawn(Some(PanelChrome::OwnHeader));
    assert_eq!(
        host_names,
        own_names + 1,
        "host {host_names}, own {own_names}"
    );
}

fn docked_click(draws: Draws, at: Point) -> Vec<DockMessage> {
    let (app, _boot) = Signex::new();
    let (host, kind) = own(draws);
    let dock = dock_with(kind);
    messages_on_click_at(right_region(&dock, &app, &host), REGION, None, at)
}

/// Docked, collapse and close are in the panel's header.
#[test]
fn a_docked_own_header_has_collapse_and_close_in_it() {
    let sent = docked_click(Draws::ControlsOnly, last_button());
    assert!(
        matches!(
            host_answers(&sent).as_slice(),
            [Message::Dock(DockMessage::ClosePanel(
                PanelPosition::Right,
                0
            ))]
        ),
        "{sent:?}"
    );
    assert!(natives(&sent).is_empty(), "the host drew no row of its own");
    let sent = docked_click(Draws::ControlsOnly, second_last_button());
    assert!(
        matches!(
            host_answers(&sent).as_slice(),
            [Message::Dock(DockMessage::ToggleCollapse(
                PanelPosition::Right
            ))]
        ),
        "{sent:?}"
    );
}

/// The host answers a control it handed out: routed, it comes back as the
/// message of the button.
#[test]
fn the_host_answers_the_close_it_handed_out() {
    let (mut app, _boot) = Signex::new();
    let (host, kind) = own(Draws::ControlsOnly);
    app.install_extensions(host);
    let dock = dock_with(kind);
    let sent = messages_on_click_at(
        right_region(&dock, &app, app.extensions()),
        REGION,
        None,
        last_button(),
    );
    let Some(DockMessage::Extension(control)) = sent
        .into_iter()
        .find(|m| matches!(m, DockMessage::Extension(_)))
    else {
        panic!("no control was pressed");
    };
    let task = app.route_extension_message(control);
    let outputs = TaskDriver::new().outputs(task).expect("the task runs");
    assert!(
        matches!(
            outputs.as_slice(),
            [Message::Dock(DockMessage::ClosePanel(
                PanelPosition::Right,
                0
            ))]
        ),
        "{outputs:?}"
    );
}

/// A docked panel that leaves its controls out gets the slim row, with the
/// close in it; one that drew them has none.
#[test]
fn a_docked_panel_that_leaves_the_controls_out_gets_the_hosts_slim_row() {
    let has_slim_close = |draws| {
        natives(&docked_click(draws, slim_last_button()))
            .iter()
            .any(|m| matches!(m, DockMessage::ClosePanel(PanelPosition::Right, 0)))
    };
    assert!(has_slim_close(Draws::Nothing), "the slim row has the close");
    assert!(has_slim_close(Draws::DroppedControls));
    assert!(
        !has_slim_close(Draws::ControlsOnly),
        "the panel's own controls are there"
    );
}

fn floating(kind: ExtensionPanelKind) -> DockArea {
    let mut dock = DockArea::new();
    dock.floating.push(FloatingPanel {
        kind: PanelKind::Extension(kind),
        x: 0.0,
        y: 0.0,
        width: REGION.width,
        height: REGION.height,
        dragging: false,
    });
    dock
}

const CARD: Size = Size::new(REGION.width, REGION.height + 28.0);

fn float_click(chrome: Option<PanelChrome>, draws: Draws, at: Point) -> Vec<DockMessage> {
    let (app, _boot) = Signex::new();
    let (host, kind) = host_with(chrome, draws);
    let dock = floating(kind);
    let ctx = &app.document_view.panel_ctx;
    let card = dock
        .view_floating_panel(0, ctx, &app.library, &host, grid())
        .expect("the card");
    messages_on_click_at(card, CARD, None, at)
}

/// A floating panel with its own header has no title text; Host has.
#[test]
fn a_floating_panel_with_its_own_header_has_no_title_bar() {
    let (app, _boot) = Signex::new();
    let title = name(&app);
    let names = |chrome| {
        let (host, kind) = host_with(chrome, Draws::Everything);
        let dock = floating(kind);
        let ctx = &app.document_view.panel_ctx;
        let card = dock
            .view_floating_panel(0, ctx, &app.library, &host, grid())
            .expect("the card");
        count(&lay_out_texts(card, CARD), &title)
    };
    assert_eq!((names(None), names(Some(PanelChrome::OwnHeader))), (1, 0));
}

#[test]
fn a_floating_own_header_has_the_close_and_drags_from_its_empty_area() {
    let own_header = Some(PanelChrome::OwnHeader);
    let sent = float_click(own_header, Draws::Everything, last_button());
    assert!(
        matches!(
            host_answers(&sent).as_slice(),
            [Message::Dock(DockMessage::DockFloating(0))]
        ),
        "{sent:?}"
    );
    assert!(natives(&sent).is_empty(), "{sent:?}");
    let sent = float_click(own_header, Draws::Everything, empty_header());
    assert!(
        host_answers(&sent)
            .iter()
            .any(|m| matches!(m, Message::Dock(DockMessage::StartDragFloating(0)))),
        "{sent:?}"
    );
    assert!(natives(&sent).is_empty(), "{sent:?}");
}

/// Without the drag handle, or without the controls, the card gets the
/// slim row: the close and the drag are the host's own then.
#[test]
fn a_floating_panel_that_leaves_the_header_wiring_out_gets_the_slim_row() {
    let own_header = Some(PanelChrome::OwnHeader);
    for draws in [Draws::Nothing, Draws::ControlsOnly, Draws::DroppedControls] {
        let sent = natives(&float_click(own_header, draws, slim_row()));
        assert!(
            sent.iter()
                .any(|m| matches!(m, DockMessage::StartDragFloating(0))),
            "{draws:?}: no drag from the slim row"
        );
        let sent = natives(&float_click(own_header, draws, slim_last_button()));
        assert!(
            sent.iter()
                .any(|m| matches!(m, DockMessage::DockFloating(0))),
            "{draws:?}: no close in the slim row"
        );
    }
    // The control: with everything drawn the slim row is not there.
    let sent = float_click(own_header, Draws::Everything, slim_row());
    assert!(natives(&sent).is_empty(), "{sent:?}");
}
