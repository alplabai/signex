//! `PanelChrome::OwnHeader`: the panel gives its header content with
//! `ViewContext::own_header` and the host lays the one header row out: the
//! content, then the controls of the place (collapse and close, close, Dock
//! back and close), with the row as the drag handle where the panel can be
//! moved. A panel that gives no header gets the host's title row. The panel
//! window's tests are in `app/view/detached_panel.rs`, with these fixtures.

use iced::widget::{Column, Row, Space};
use iced::{Alignment, Element, Length, Point, Size, Widget as _};
use signex_types::theme::ThemeId;
use signex_widgets::button;

use super::panel_body_tests::{dock_with, grid, right_region};
use super::points::{ExtensionPanelKind, PanelBodyMode, PanelChrome, Panels, RegisterError};
use super::*;
use crate::app::Signex;
use crate::dock::{DockArea, DockMessage, FloatingPanel, PanelPosition};
use crate::kit::metrics::{ICON_BUTTON_GAP, ICON_BUTTON_SIZE, PANEL_TITLE_HEIGHT};
use crate::layout_probe::{lay_out_frames, lay_out_texts, messages_on_click_at};
use crate::panels::PanelKind;

pub(crate) const KEY: &str = "ext.headed.chat";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_HISTORY;
/// The panel's own header text, its button and its body line.
pub(crate) const HEADER: &str = "Chat";
pub(crate) const PRESS: &str = "Press";
pub(crate) const BODY: &str = "the panel's body";
pub(crate) const REGION: Size = Size::new(300.0, 240.0);

/// What the panel's header holds, if it gives one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Gives {
    /// A title and a button of its own, short of the row's end.
    Header,
    /// A title, then two kit icon buttons at the content's end.
    IconsHeader,
    /// No header: the host draws its title row.
    NoHeader,
}

/// What the button of the content sends.
#[derive(Debug)]
pub(crate) struct Pressed;

struct Body {
    gives: Gives,
}

fn owner() -> ExtensionId {
    ExtensionId::new("headed").expect("valid name")
}

fn text<'a>(what: &'static str) -> Element<'a, ExtensionMsg> {
    signex_widgets::text(signex_i18n::UserText::new(what)).boxed()
}

impl ExtensionView for Body {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Column::<Element<'a, ExtensionMsg>>::new()
            .push(text(BODY))
            .width(Length::Fill)
            .height(Length::Fill)
            .boxed()
    }

    fn view_with_header<'a>(
        &'a self,
        cx: ViewContext<'a>,
    ) -> (Option<PanelHeader<'a>>, Element<'a, ExtensionMsg>) {
        let mut row = Row::<Element<'a, ExtensionMsg>>::new()
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .push(text(HEADER));
        match self.gives {
            Gives::NoHeader => return (None, self.view(cx)),
            Gives::Header => {
                let press = button(text(PRESS)).on_press(ExtensionMsg::new(owner(), Pressed));
                row = row.push(press.boxed());
            }
            Gives::IconsHeader => {
                row = row.push(Space::new().width(Length::Fill).boxed());
                for _ in 0..2 {
                    row = row.push(crate::kit::icon_button(
                        cx.tokens,
                        crate::icons::icon_chrome_arrow_up(ThemeId::GraphiteLight),
                        Some(ExtensionMsg::new(owner(), Pressed)),
                    ));
                }
            }
        }
        (Some(cx.own_header(row.boxed())), self.view(cx))
    }
}

struct Headed {
    chrome: Option<PanelChrome>,
    gives: Gives,
}

impl Extension for Headed {
    fn name(&self) -> &str {
        "headed"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let added = points
            .panels
            .add(KEY, TITLE, PanelPosition::Right, Body { gives: self.gives })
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
    gives: Gives,
) -> (ExtensionHost, ExtensionPanelKind) {
    let host = ExtensionHost::install(vec![Box::new(Headed { chrome, gives })]).expect("installs");
    let kind = host.panel(KEY).expect("the panel");
    (host, kind)
}

pub(crate) fn own(gives: Gives) -> (ExtensionHost, ExtensionPanelKind) {
    host_with(Some(PanelChrome::OwnHeader), gives)
}

/// The panel's name, as the title bar and the tab write it.
pub(crate) fn name(app: &Signex) -> String {
    signex_i18n::t!(app.document_view.panel_ctx.i18n, TITLE).to_string()
}

pub(crate) fn count(texts: &[crate::layout_probe::LaidOutText], what: &str) -> usize {
    texts.iter().filter(|t| t.text == what).count()
}

/// The middle of the one bar's height.
const BAR_Y: f32 = PANEL_TITLE_HEIGHT / 2.0;

/// Over the last 24 px control of a docked or floating bar: it ends a small
/// space short of the edge.
pub(crate) fn last_control() -> Point {
    let s = crate::styles::Spacing::DEFAULT.s;
    Point::new(REGION.width - s - ICON_BUTTON_SIZE / 2.0, BAR_Y)
}

/// Over the control before it (collapse, docked).
pub(crate) fn second_last_control() -> Point {
    let s = crate::styles::Spacing::DEFAULT.s;
    Point::new(REGION.width - s - ICON_BUTTON_SIZE * 1.5, BAR_Y)
}

/// Over the header's empty area, past the content and short of the controls.
pub(crate) fn empty_header() -> Point {
    Point::new(170.0, BAR_Y)
}

/// The messages of `sent` that are the content's button: its payload.
pub(crate) fn pressed(sent: &[DockMessage]) -> usize {
    sent.iter()
        .filter(|m| matches!(m, DockMessage::Extension(e) if e.payload::<Pressed>().is_some()))
        .count()
}

fn blank_panels() -> Panels {
    let mut panels = Panels::for_tests(owner());
    let body = Body {
        gives: Gives::NoHeader,
    };
    panels
        .add(KEY, TITLE, PanelPosition::Right, body)
        .expect("added");
    panels
}

#[test]
fn the_default_chrome_is_the_hosts() {
    let (_, kind) = host_with(None, Gives::Header);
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
    let (host, kind) = own(Gives::Header);
    assert_eq!(kind.chrome(), PanelChrome::OwnHeader);
    assert_eq!(host.panels(), [kind]);
}

#[test]
fn set_with_a_chrome_still_refuses_a_key_that_was_not_added() {
    let mut panels = blank_panels();
    let mut other = Panels::for_tests(owner());
    let body = Body {
        gives: Gives::NoHeader,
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
    let (host_own, _) = own(Gives::Header);
    let (_, plain) = host_with(None, Gives::Header);
    assert!(crate::dock::has_own_header(
        &host_own,
        PanelKind::Extension(plain)
    ));
    assert!(!crate::dock::has_own_header(&host_own, PanelKind::Projects));
}

/// A Host panel is drawn by `view`: its header content is never asked for.
#[test]
fn a_host_panel_is_drawn_by_view_with_the_hosts_title_row() {
    let (app, _boot) = Signex::new();
    let title = name(&app);
    let (host, kind) = host_with(None, Gives::Header);
    let dock = dock_with(kind);
    let texts = lay_out_texts(right_region(&dock, &app, &host), REGION);
    assert_eq!(count(&texts, HEADER), 0, "{texts:#?}");
    assert_eq!(count(&texts, BODY), 1);
    // The title bar and the tab.
    assert_eq!(count(&texts, &title), 2, "{texts:#?}");
}

/// Docked: one row, the panel's content in it, no host title; the body
/// starts where a title bar's would end.
#[test]
fn a_docked_own_header_is_one_row_with_the_content_and_no_title() {
    let (app, _boot) = Signex::new();
    let title = name(&app);
    let drawn = |chrome, gives| {
        let (host, kind) = host_with(chrome, gives);
        let dock = dock_with(kind);
        lay_out_texts(right_region(&dock, &app, &host), REGION)
    };
    let own = drawn(Some(PanelChrome::OwnHeader), Gives::Header);
    let host = drawn(None, Gives::Header);
    assert_eq!(count(&own, HEADER), 1, "{own:#?}");
    assert_eq!(count(&own, &title), 1, "the tab only: {own:#?}");
    assert_eq!(count(&host, &title), 2);
    let header = crate::layout_probe::find(&own, HEADER);
    assert!(header.bounds.y + header.bounds.height <= PANEL_TITLE_HEIGHT);
    let body = |texts: &[crate::layout_probe::LaidOutText]| {
        crate::layout_probe::find(texts, BODY).bounds.y
    };
    assert!(
        (body(&own) - body(&host)).abs() < 0.5,
        "one row, as high as the title bar: {} vs {}",
        body(&own),
        body(&host)
    );
}

fn docked_click(gives: Gives, at: Point) -> Vec<DockMessage> {
    let (app, _boot) = Signex::new();
    let (host, kind) = own(gives);
    let dock = dock_with(kind);
    messages_on_click_at(right_region(&dock, &app, &host), REGION, None, at)
}

/// Where the content's button is: over its label.
fn press_label(gives: Gives) -> Vec<DockMessage> {
    let (app, _boot) = Signex::new();
    let (host, kind) = own(gives);
    let dock = dock_with(kind);
    crate::layout_probe::messages_on_click(right_region(&dock, &app, &host), REGION, PRESS)
}

/// Docked: collapse and close are in the row, and the content's button
/// keeps its press.
#[test]
fn a_docked_own_header_has_collapse_and_close_and_the_contents_button() {
    let sent = docked_click(Gives::Header, last_control());
    assert!(
        matches!(
            sent.as_slice(),
            [DockMessage::ClosePanel(PanelPosition::Right, 0)]
        ),
        "{sent:?}"
    );
    let sent = docked_click(Gives::Header, second_last_control());
    assert!(
        matches!(
            sent.as_slice(),
            [DockMessage::ToggleCollapse(PanelPosition::Right)]
        ),
        "{sent:?}"
    );
    let sent = press_label(Gives::Header);
    assert_eq!(pressed(&sent), 1, "{sent:?}");
    assert_eq!(sent.len(), 1, "only the button: {sent:?}");
}

/// A panel that gives no header gets the host's title row.
#[test]
fn an_own_header_panel_that_gives_no_header_gets_the_title_row() {
    let (app, _boot) = Signex::new();
    let title = name(&app);
    let (host, kind) = own(Gives::NoHeader);
    let dock = dock_with(kind);
    let texts = lay_out_texts(right_region(&dock, &app, &host), REGION);
    assert_eq!(count(&texts, HEADER), 0);
    assert_eq!(count(&texts, &title), 2, "title bar and tab: {texts:#?}");
    let (host, kind) = own(Gives::NoHeader);
    let card = floating(kind);
    let texts = lay_out_texts(
        card.view_floating_panel(0, &app.document_view.panel_ctx, &app.library, &host, grid())
            .expect("the card"),
        CARD,
    );
    assert_eq!(count(&texts, &title), 1, "{texts:#?}");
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

const CARD: Size = Size::new(REGION.width, REGION.height + PANEL_TITLE_HEIGHT);

fn float_card<'a>(
    app: &'a Signex,
    dock: &'a DockArea,
    host: &'a ExtensionHost,
) -> Element<'a, DockMessage> {
    dock.view_floating_panel(0, &app.document_view.panel_ctx, &app.library, host, grid())
        .expect("the card")
}

fn float_click(chrome: Option<PanelChrome>, gives: Gives, at: Point) -> Vec<DockMessage> {
    let (app, _boot) = Signex::new();
    let (host, kind) = host_with(chrome, gives);
    let dock = floating(kind);
    messages_on_click_at(float_card(&app, &dock, &host), CARD, None, at)
}

/// Floating: one row with the content and no title; the close is in it,
/// the empty area drags and the content's button does not.
#[test]
fn a_floating_own_header_is_one_row_that_closes_and_drags() {
    let (app, _boot) = Signex::new();
    let title = name(&app);
    let own_header = Some(PanelChrome::OwnHeader);
    let names = |chrome| {
        let (host, kind) = host_with(chrome, Gives::Header);
        let dock = floating(kind);
        count(&lay_out_texts(float_card(&app, &dock, &host), CARD), &title)
    };
    assert_eq!((names(None), names(own_header)), (1, 0));

    let sent = float_click(own_header, Gives::Header, last_control());
    assert!(
        matches!(sent.as_slice(), [DockMessage::DockFloating(0)]),
        "{sent:?}"
    );
    let sent = float_click(own_header, Gives::Header, empty_header());
    assert!(
        sent.iter()
            .any(|m| matches!(m, DockMessage::StartDragFloating(0))),
        "{sent:?}"
    );
    // The content's button keeps its press and starts no drag.
    let (host, kind) = own(Gives::Header);
    let dock = floating(kind);
    let sent = crate::layout_probe::messages_on_click(float_card(&app, &dock, &host), CARD, PRESS);
    assert_eq!(pressed(&sent), 1, "{sent:?}");
    assert!(
        !sent
            .iter()
            .any(|m| matches!(m, DockMessage::StartDragFloating(_))),
        "{sent:?}"
    );
}

/// A release on the row ends a drag that runs, and only then, on a card
/// with its own header and on a titled one; the close sends only itself.
#[test]
fn a_release_on_the_floating_row_ends_a_running_drag() {
    let (app, _boot) = Signex::new();
    for chrome in [Some(PanelChrome::OwnHeader), None] {
        let click = |dragging, at| {
            let (host, kind) = host_with(chrome, Gives::Header);
            let mut dock = floating(kind);
            dock.floating[0].dragging = dragging;
            messages_on_click_at(float_card(&app, &dock, &host), CARD, None, at)
        };
        let ends = |dragging| {
            click(dragging, empty_header())
                .iter()
                .filter(|m| matches!(m, DockMessage::FloatingDragEnd(0)))
                .count()
        };
        assert_eq!((ends(true), ends(false)), (1, 0), "{chrome:?}");
        let sent = click(false, last_control());
        assert!(
            matches!(sent.as_slice(), [DockMessage::DockFloating(0)]),
            "{chrome:?}: {sent:?}"
        );
    }
}

/// The host's controls are the kit's own icon buttons, at the kit's icon
/// gap from the content's: the content's last two icons and the host's
/// first two are four equal squares in one run.
#[test]
fn the_hosts_controls_follow_the_contents_icons_at_the_kits_gap() {
    let (app, _boot) = Signex::new();
    let (host, kind) = own(Gives::IconsHeader);
    let dock = dock_with(kind);
    let frames = lay_out_frames(right_region(&dock, &app, &host), REGION);
    let mut icons: Vec<_> = frames
        .into_iter()
        .filter(|f| {
            (f.width - ICON_BUTTON_SIZE).abs() < 0.01
                && (f.height - ICON_BUTTON_SIZE).abs() < 0.01
                && f.y < PANEL_TITLE_HEIGHT
        })
        .collect();
    icons.sort_by(|a, b| a.x.total_cmp(&b.x));
    // An icon button and the face inside it share one square.
    icons.dedup_by(|a, b| (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() < 0.01);
    assert_eq!(
        icons.len(),
        4,
        "two of the content, collapse and close: {icons:?}"
    );
    for pair in icons.windows(2) {
        let gap = pair[1].x - (pair[0].x + pair[0].width);
        assert!(
            (gap - ICON_BUTTON_GAP).abs() < 0.01,
            "gap {gap} between {pair:?}"
        );
    }
}
