//! Which net each lane of a sheet's timing diagram stands for (#3522 W6):
//! the lanes as the drawing laid them out (or as the source names them
//! before a drawing lands; none while the stored source does not read,
//! as in ERC), the net names in scope, and the one rule,
//! `signex_net::link_lanes`. Properties, the canvas cross-probe and
//! `query_timing_diagrams` all read their links here. The drawn state is
//! keyed by sheet file and diagram id, as a copied sheet holds the same ids.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n::{Translatable, ids};
use signex_net::{LaneLink, NetNames, link_lanes, sheet_lane_nets};
use signex_output::timing::TimingDrawing;
use signex_types::schematic::SchTimingDiagram;

use crate::app::Signex;
use crate::app::state::{DocumentState, ProjectId};

/// The lanes of `diagram`, index and name, spacers included: none when its
/// stored source does not read, as ERC, the query and `bind_timing_lane`
/// see it, even while the canvas still shows the last good drawing (#3575
/// item 10); else from its drawing when one landed, else from its source.
pub(crate) fn lanes_of(
    diagram: &SchTimingDiagram,
    drawn: Option<&TimingDrawing>,
) -> Vec<(u32, String)> {
    let Ok(document) = signex_wavedrom::parse(&diagram.source) else {
        return Vec::new();
    };
    if let Some(drawn) = drawn {
        return drawn
            .lanes
            .iter()
            .map(|lane| (lane.index, lane.name.clone()))
            .collect();
    }
    document
        .lane_names()
        .into_iter()
        .map(|lane| (u32::try_from(lane.index).unwrap_or(u32::MAX), lane.name))
        .collect()
}

/// The links of `lanes` with `diagram`'s bindings in `nets`.
pub(crate) fn links_of(
    diagram: &SchTimingDiagram,
    lanes: &[(u32, String)],
    nets: &NetNames,
) -> Vec<LaneLink> {
    let lanes: Vec<(u32, &str)> = lanes.iter().map(|(i, n)| (*i, n.as_str())).collect();
    link_lanes(&lanes, &diagram.bindings, nets)
}

/// The open sheets the project `id` owns.
pub(super) fn owned_open_sheets(docs: &DocumentState, id: ProjectId) -> Vec<&Path> {
    let owners = docs.ownership_index();
    let owner = |path: &Path| owners.owner(&docs.projects, path).map(|p| p.id);
    let paths = docs.engines.keys().map(PathBuf::as_path);
    paths.filter(|&path| owner(path) == Some(id)).collect()
}

/// What the query and Properties say of a binding whose net no sheet read
/// names while `closed` sheets of the project are not read yet (#3575 S4,
/// #3626).
pub(crate) fn not_checked(closed: usize) -> Translatable {
    Translatable::new(ids::TIMING_LANES_NOT_CHECKED).arg("count", closed)
}

/// `signex_net::sheet_lane_nets` of each open sheet, by the engine revision
/// it was read at: building a sheet's netlist on every update would cost
/// what the panel and the probe ask for many times over.
pub(crate) type LaneNetCache = HashMap<PathBuf, (u64, Arc<Vec<String>>)>;

impl Signex {
    /// The net names a lane of the sheet at `path` may link to, the scope
    /// `signex_net::lane_net_scope` gives: the sheet's own, then every sheet
    /// of its project, each read by `signex_net::sheet_lane_nets`, the
    /// builder ERC reads too: an open one from its engine, a closed one as
    /// its read in a task left it (#3626); with the count of closed sheets
    /// not read yet (#3575 S4). The one scope of Properties, the
    /// cross-probe, the query and `bind_timing_lane`.
    pub(crate) fn lane_net_names(&self, path: &Path) -> NetNames {
        lane_net_names(self, path)
    }

    /// Read the lane nets of the open sheets whose revision moved; none
    /// while no open sheet holds a timing diagram. Run after every update.
    pub(super) fn sync_lane_net_cache(&mut self) {
        sync_lane_net_cache(self)
    }

    /// The drawing the canvas shows for `diagram` of the sheet at `sheet`,
    /// once one landed: a copied sheet holds the same ids.
    pub(crate) fn shown_timing_drawing(
        &self,
        sheet: &Path,
        diagram: uuid::Uuid,
    ) -> Option<&TimingDrawing> {
        shown_timing_drawing(self, sheet, diagram)
    }

    /// The lanes of `diagram` and their links, on the sheet at `path`.
    pub(crate) fn timing_lane_links(
        &self,
        path: &Path,
        diagram: &SchTimingDiagram,
    ) -> (Vec<(u32, String)>, Vec<LaneLink>) {
        timing_lane_links(self, path, diagram)
    }
}

fn lane_net_names(app: &Signex, path: &Path) -> NetNames {
    let docs = &app.document_state;
    let Some(engine) = docs.engines.get(path) else {
        return NetNames::default();
    };
    let cache = &app.ui_state.timing.lane_nets;
    let names_of = |at: &Path, engine: &signex_engine::Engine| {
        let held = cache.get(at).filter(|(rev, _)| *rev == engine.revision());
        match held {
            Some((_, names)) => Arc::clone(names),
            None => Arc::new(sheet_lane_nets(engine.document())),
        }
    };
    let sheet = names_of(path, engine);
    let Some(project) = docs.document_project(path) else {
        return NetNames::new(sheet.iter().cloned(), Vec::new());
    };
    let mut project_names: Vec<String> = Vec::new();
    let walk = app.project_walk(project);
    let mut unread = walk.closed.unread;
    for other in walk.open.iter().filter(|other| other.as_path() != path) {
        let Some(engine) = docs.engines.get(other) else {
            continue;
        };
        // In a headless run an open sheet outside its folders counts as
        // one that could not be read.
        if !docs.run_sheets.reads(other) {
            unread += 1;
            continue;
        }
        project_names.extend(names_of(other.as_path(), engine).iter().cloned());
    }
    project_names.extend(walk.closed.names().cloned());
    NetNames::new(sheet.iter().cloned(), project_names).with_closed_sheets(unread)
}

fn sync_lane_net_cache(app: &mut Signex) {
    let docs = &app.document_state;
    let cache = &mut app.ui_state.timing.lane_nets;
    let any = (docs.engines.values()).any(|e| e.document().timing_diagrams().next().is_some());
    if !any {
        cache.clear();
        return;
    }
    cache.retain(|path, _| docs.engines.contains_key(path));
    for (path, engine) in &docs.engines {
        let revision = engine.revision();
        if cache.get(path).is_some_and(|(held, _)| *held == revision) {
            continue;
        }
        let names = Arc::new(sheet_lane_nets(engine.document()));
        cache.insert(path.clone(), (revision, names));
    }
}

fn shown_timing_drawing<'app>(
    app: &'app Signex,
    sheet: &Path,
    diagram: uuid::Uuid,
) -> Option<&'app TimingDrawing> {
    app.ui_state.timing.renders.get(sheet, diagram)?.drawing()
}

fn timing_lane_links(
    app: &Signex,
    path: &Path,
    diagram: &SchTimingDiagram,
) -> (Vec<(u32, String)>, Vec<LaneLink>) {
    let lanes = lanes_of(diagram, app.shown_timing_drawing(path, diagram.uuid));
    let links = links_of(diagram, &lanes, &app.lane_net_names(path));
    (lanes, links)
}
