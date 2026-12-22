//! #4152: an extension panel registered with a preferred width opens its
//! side dock at it while the side has no width of the person's own; a
//! saved width wins, a layout reset brings the preference back, and a side
//! with no such panel keeps the default. The preference is never stored.

use iced::widget::Space;
use iced::{Element, Widget as _};

use super::points::ExtensionPanelKind;
use super::*;
use crate::app::Signex;
use crate::dock::{DEFAULT_RIGHT_DOCK_WIDTH, DockArea, DockLayoutSnapshot, PanelPosition};
use crate::panels::PanelKind;
use crate::styles::TextScale;
use crate::workspace_layouts::BuiltinLayout;

const CHAT: &str = "ext.wide.chat";
const LOG: &str = "ext.wide.log";
const NOTES: &str = "ext.wide.notes";
const TITLE: MessageId = signex_i18n::ids::PANELS_KIND_HISTORY;
/// What the chat panel asks, in body text sizes.
const CHAT_EM: f32 = 40.0;
/// What the log panel asks: narrower than the chat.
const LOG_EM: f32 = 30.0;

struct Blank;

impl ExtensionView for Blank {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }
}

/// A chat panel asking `CHAT_EM`, a log asking `LOG_EM` and notes asking
/// nothing, all opening on the right.
struct Wide;

impl Extension for Wide {
    fn name(&self) -> &str {
        "wide"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        for (key, em) in [(CHAT, Some(CHAT_EM)), (LOG, Some(LOG_EM)), (NOTES, None)] {
            let kind = points
                .panels
                .add(key, TITLE, PanelPosition::Right, Blank)
                .expect("added");
            if let Some(em) = em {
                points
                    .panels
                    .set(kind.with_preferred_width_em(em))
                    .expect("set");
            }
        }
    }
}

fn host() -> ExtensionHost {
    ExtensionHost::install(vec![Box::new(Wide)]).expect("installs")
}

fn panel(host: &ExtensionHost, key: &str) -> PanelKind {
    PanelKind::Extension(host.panel(key).expect("registered"))
}

/// The width the `side` dock of `dock` opens at, at `scale`.
fn opening(dock: &DockArea, host: &ExtensionHost, side: PanelPosition, scale: TextScale) -> f32 {
    dock.opening_width(side, |kind| host.preferred_dock_width(kind, scale))
}

fn right(dock: &DockArea, host: &ExtensionHost) -> f32 {
    opening(dock, host, PanelPosition::Right, TextScale::DEFAULT)
}

fn chat_px() -> f32 {
    CHAT_EM * TextScale::DEFAULT.base()
}

#[test]
fn the_default_asks_no_width() {
    let host = host();
    let notes = host.panel(NOTES).expect("registered");
    assert_eq!(notes.preferred_width_em(), None);
    let chat: ExtensionPanelKind = host.panel(CHAT).expect("registered");
    assert_eq!(chat.preferred_width_em(), Some(CHAT_EM));
    assert_eq!(chat, chat.with_preferred_width_em(1.0), "not identity");
}

#[test]
fn a_lone_opted_in_panel_with_no_saved_width_opens_at_its_width() {
    let host = host();
    let mut dock = DockArea::new();
    dock.add_panel(PanelPosition::Right, panel(&host, CHAT));
    assert_eq!(right(&dock, &host), chat_px());
    // Never stored: the layout keeps the default.
    let stored = DockLayoutSnapshot::capture(&dock);
    assert_eq!(stored.right.width, Some(DEFAULT_RIGHT_DOCK_WIDTH as u32));
}

#[test]
fn a_saved_width_beats_the_preference() {
    let host = host();
    let mut dock = DockArea::new();
    dock.add_panel(PanelPosition::Right, panel(&host, CHAT));
    dock.set_preferred_width(PanelPosition::Right, 360.0);
    assert_eq!(right(&dock, &host), 360.0);
}

/// A dock rebuilt from a shipped built-in stores the default width, and a
/// drag's own width does not carry into it.
#[test]
fn a_dock_rebuilt_from_a_built_in_has_no_width_of_its_own() {
    let host = host();
    let shipped = crate::workspace_layouts::builtins::shipped_dock(BuiltinLayout::Schematic);
    let mut dragged = crate::fonts::dock_from_snapshot(&shipped);
    dragged.add_panel(PanelPosition::Right, panel(&host, CHAT));
    dragged.set_dragged_width(PanelPosition::Right, DEFAULT_RIGHT_DOCK_WIDTH);
    assert_eq!(
        right(&dragged, &host),
        DEFAULT_RIGHT_DOCK_WIDTH,
        "dragged to the default"
    );

    let mut rebuilt = crate::fonts::dock_from_snapshot(&shipped);
    rebuilt.add_panel(PanelPosition::Right, panel(&host, CHAT));
    assert_eq!(right(&rebuilt, &host), chat_px());
}

#[test]
fn a_side_with_no_opted_in_panel_keeps_the_default() {
    let host = host();
    let mut dock = DockArea::new();
    dock.add_panel(PanelPosition::Right, PanelKind::Properties);
    dock.add_panel(PanelPosition::Right, panel(&host, NOTES));
    assert_eq!(right(&dock, &host), DEFAULT_RIGHT_DOCK_WIDTH);
    assert_eq!(DEFAULT_RIGHT_DOCK_WIDTH, 320.0);
    // An opted-in panel on the other side leaves this one alone.
    dock.add_panel(PanelPosition::Left, panel(&host, CHAT));
    assert_eq!(right(&dock, &host), DEFAULT_RIGHT_DOCK_WIDTH);
    let left = opening(&dock, &host, PanelPosition::Left, TextScale::DEFAULT);
    assert_eq!(left, chat_px());
}

/// Panels asking different widths share a side at the widest; the width
/// follows the text size.
#[test]
fn a_shared_side_opens_at_the_widest_and_follows_the_text_size() {
    let host = host();
    let mut dock = DockArea::new();
    dock.add_panel(PanelPosition::Right, PanelKind::Properties);
    dock.add_panel(PanelPosition::Right, panel(&host, LOG));
    assert_eq!(right(&dock, &host), LOG_EM * TextScale::DEFAULT.base());
    dock.add_panel(PanelPosition::Right, panel(&host, CHAT));
    assert_eq!(right(&dock, &host), chat_px());
    let large = TextScale::from_base(16.0);
    let at_16 = opening(&dock, &host, PanelPosition::Right, large);
    assert_eq!(at_16, CHAT_EM * 16.0);
}

/// The stored right dock: Properties and the chat panel, at `width`.
fn saved(width: u32) -> serde_json::Value {
    serde_json::json!({
        "dock": {
            "left": { "panels": ["projects"], "collapsed": false, "width": 240 },
            "right": { "panels": ["properties", CHAT], "collapsed": false, "width": width },
            "bottom": { "panels": ["messages"], "collapsed": false },
        }
    })
}

/// The app booted from `prefs` with the extension installed, in a window
/// wide enough that no side is fitted down.
fn booted(prefs: &serde_json::Value) -> Box<Signex> {
    let (mut app, _boot) = Signex::new_boxed_from(Some(prefs));
    app.install_extensions(host());
    app.ui_state.first_run_tour_open = false;
    app.ui_state.window_size = (2560.0, 1440.0);
    let _ = app.update(crate::app::Message::noop());
    app
}

/// The window shows the side at the asked width, and a saved layout that
/// held the default writes back byte for byte what it held.
#[test]
fn the_window_opens_the_side_at_the_width_and_never_saves_it() {
    let prefs = saved(320);
    let app = booted(&prefs);
    let px = CHAT_EM * app.ui_state.text_scale.base();
    assert_eq!(app.ui_state.right_width, px);
    let stored = DockLayoutSnapshot::capture(&app.document_view.dock);
    assert_eq!(
        crate::fonts::region_to_json(&stored.right),
        prefs["dock"]["right"]
    );
}

#[test]
fn the_window_keeps_a_saved_width() {
    let app = booted(&saved(360));
    assert_eq!(app.ui_state.right_width, 360.0);
}

/// Installing the extensions fits the docks, so the first frame already
/// shows the asked width.
#[test]
fn the_first_frame_shows_the_asked_width() {
    let (mut app, _boot) = Signex::new_boxed_from(Some(&saved(320)));
    app.ui_state.window_size = (2560.0, 1440.0);
    app.install_extensions(host());
    let px = CHAT_EM * app.ui_state.text_scale.base();
    assert_eq!(app.ui_state.right_width, px);
}

fn send(app: &mut Signex, message: crate::app::UiMsg) {
    let _ = app.update(crate::app::Message::Ui(message));
}

/// Drag the right dock's splitter from `from` through `to` (window x).
fn drag_right(app: &mut Signex, from: f32, to: &[f32]) {
    let main = app.ui_state.main_window_id.expect("main window");
    send(
        app,
        crate::app::UiMsg::DragStart(crate::app::DragTarget::RightPanel),
    );
    send(app, crate::app::UiMsg::DragMove(from, 400.0));
    for x in to {
        send(app, crate::app::UiMsg::DragMove(*x, 400.0));
    }
    send(app, crate::app::UiMsg::DragEnd(main));
}

/// A drag that lands on the default width rests there: it is the person's
/// own, during the drag and after the release, and it is what is stored.
#[test]
fn a_drag_to_the_default_width_rests_there() {
    let mut app = booted(&saved(320));
    let px = CHAT_EM * app.ui_state.text_scale.base();
    assert_eq!(app.ui_state.right_width, px, "fixture: the asked width");
    let main = app.ui_state.main_window_id.expect("main window");
    send(
        &mut app,
        crate::app::UiMsg::DragStart(crate::app::DragTarget::RightPanel),
    );
    send(&mut app, crate::app::UiMsg::DragMove(2000.0, 400.0));
    send(
        &mut app,
        crate::app::UiMsg::DragMove(2000.0 + px - 330.0, 400.0),
    );
    assert_eq!(app.ui_state.right_width, 330.0, "during the drag");
    send(
        &mut app,
        crate::app::UiMsg::DragMove(2000.0 + px - 320.0, 400.0),
    );
    assert_eq!(app.ui_state.right_width, 320.0, "at the default");
    send(&mut app, crate::app::UiMsg::DragEnd(main));
    let _ = app.update(crate::app::Message::noop());
    assert_eq!(app.ui_state.right_width, 320.0, "after the release");
    let stored = DockLayoutSnapshot::capture(&app.document_view.dock);
    assert_eq!(stored.right.width, Some(320));
}

/// A workspace-layouts store that writes nowhere.
struct NoWrites;

impl crate::workspace_layouts::WorkspaceLayoutsStore for NoWrites {
    fn write(&self, _value: &serde_json::Value) -> Result<(), String> {
        Ok(())
    }
}

/// Window ▸ Layouts applying a built-in after a drag: the dragged width
/// goes with the old dock, and the chat panel opened again gets its width.
#[test]
fn a_layout_reset_brings_the_preference_back() {
    use crate::workspace_layouts::{LayoutId, WorkspaceLayoutMsg};
    let mut app = booted(&saved(320));
    app.ui_state.workspace_layouts.store = std::sync::Arc::new(NoWrites);
    let px = CHAT_EM * app.ui_state.text_scale.base();
    drag_right(&mut app, 2000.0, &[2000.0 + px - 360.0]);
    assert_eq!(app.ui_state.right_width, 360.0, "fixture: dragged");

    let apply = WorkspaceLayoutMsg::ApplyRequested(LayoutId::Builtin(BuiltinLayout::Schematic));
    let _ = app.update(apply.into());
    let chat = app.extensions().panel(CHAT).expect("registered");
    let _ = app.update(chat.open_message());
    assert_eq!(app.ui_state.right_width, px);
    let stored = DockLayoutSnapshot::capture(&app.document_view.dock);
    assert_eq!(stored.right.width, Some(DEFAULT_RIGHT_DOCK_WIDTH as u32));
}
