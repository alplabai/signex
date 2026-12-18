//! A net named, not pointed at (#3522, mockup #m231): a timing lane stands
//! for a net by its name, so hovering it previews that net and clicking it
//! highlights it on every sheet, and with Cross Select Mode on on the board
//! too. The net is the project index's net of that name; nothing here
//! decides which net a lane stands for (`signex_net::link_lanes` does).

use std::path::Path;

use iced::Task;

use crate::app::state::ProjectId;
use crate::app::state::net_nav::{NetHighlight, ProjectNetData};

use super::super::super::*;
use super::highlight::bright_elements;
use super::index_job::IndexLookup;
use super::messages;

/// The index's net called `name`.
fn net_named(data: &ProjectNetData, name: &str) -> Option<usize> {
    (0..data.index.net_count()).find(|&net| data.index.net(net).is_some_and(|n| n.name == name))
}

/// What a named net draws bright, as the highlight keeps it.
fn named_highlight(project: ProjectId, data: &ProjectNetData, name: &str) -> Option<NetHighlight> {
    let net = net_named(data, name)?;
    Some(NetHighlight {
        project,
        name: name.to_string(),
        anchor: data.index.anchor_of(net)?,
        cursor: None,
        elements: bright_elements(data, net),
    })
}

/// The facts the probe line says about a named net: its pins as
/// `designator pin`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NamedNetPins {
    pub pins: Vec<String>,
}

impl Signex {
    /// Preview net `name` of the project of `sheet` while the pointer rests
    /// on a lane, drawn like the highlight; `None` clears it. Reads the
    /// index in hand and never starts a build: hovering must stay cheap.
    /// The net's pins, when the index knows it.
    pub(crate) fn preview_net_named(
        &mut self,
        sheet: &Path,
        name: Option<&str>,
    ) -> Option<NamedNetPins> {
        preview_net_named(self, sheet, name)
    }

    /// Highlight net `name` of the project of `sheet` on every sheet, as a
    /// Net Inspector row does, and with Cross Select Mode on on the
    /// project's board by the same name. An index still building is
    /// started; the click is not kept for it.
    pub(crate) fn highlight_net_named(&mut self, sheet: &Path, name: &str) -> Task<Message> {
        highlight_net_named(self, sheet, name)
    }

    /// The project's board keeps net `name` bright, when it is open.
    fn highlight_board_net_named(&mut self, sheet: &Path, name: &str) {
        highlight_board_net_named(self, sheet, name)
    }
}

fn preview_net_named(app: &mut Signex, sheet: &Path, name: Option<&str>) -> Option<NamedNetPins> {
    let project = app.project_of_sheet(sheet);
    let data = project.and_then(|p| app.document_view.net_nav.index.latest(p));
    let (preview, pins) = match (project, data, name) {
        (Some(project), Some(data), Some(name)) => {
            let pins = net_named(&data, name)
                .and_then(|net| data.index.hover(net, &data.classes))
                .map(|hover| NamedNetPins {
                    pins: hover
                        .pins
                        .iter()
                        .map(|p| format!("{} {}", p.reference, p.pin))
                        .collect(),
                });
            (named_highlight(project, &data, name), pins)
        }
        _ => (None, None),
    };
    let nav = &mut app.document_view.net_nav;
    let same = match (&nav.lane_preview, &preview) {
        (None, None) => true,
        (Some(a), Some(b)) => a.project == b.project && a.name == b.name,
        _ => false,
    };
    if !same {
        nav.lane_preview = preview;
        app.sync_net_highlight_to_canvases();
    }
    pins
}

fn highlight_net_named(app: &mut Signex, sheet: &Path, name: &str) -> Task<Message> {
    let Some(project) = app.project_of_sheet(sheet) else {
        crate::diagnostics::log_info(messages::no_project("net highlight"));
        return Task::none();
    };
    app.document_view.net_nav.index.clear_failed(project);
    let data = match app.net_index_lookup(project) {
        IndexLookup::Ready(data) => data,
        IndexLookup::Building(build) => return build,
        IndexLookup::Unavailable => {
            crate::diagnostics::log_warning(messages::index_unavailable());
            return Task::none();
        }
    };
    match net_named(&data, name).and_then(|net| Some((net, data.index.anchor_of(net)?))) {
        Some((net, anchor)) => {
            app.set_net_highlight(project, &data, net, name.to_string(), anchor);
        }
        None => crate::diagnostics::log_info(messages::on_no_net()),
    }
    if app.interaction_state.cross_select.enabled {
        app.highlight_board_net_named(sheet, name);
    }
    Task::none()
}

fn highlight_board_net_named(app: &mut Signex, sheet: &Path, name: &str) {
    let board = app
        .document_state
        .document_project(sheet)
        .and_then(Signex::project_board);
    if let Some(board) = board {
        app.highlight_length_member(&board, name);
    }
}

/// The preview drawn instead of the highlight while a lane is hovered.
pub(crate) fn shown_highlight(
    nav: &crate::app::state::net_nav::NetNavState,
) -> Option<&NetHighlight> {
    nav.lane_preview.as_ref().or(nav.highlight.as_ref())
}
