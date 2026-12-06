//! Which net each lane of a sheet's timing diagram stands for (#3522 W6):
//! the lanes as the drawing laid them out (or as the source names them
//! before a drawing lands; none while the stored source does not read,
//! as in ERC), the net names in scope, and the one rule,
//! `signex_net::link_lanes`. Properties, the canvas cross-probe and
//! `query_timing_diagrams` all read their links here. The drawn state is
//! keyed by sheet file and diagram id, as a copied sheet holds the same ids.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n::{Translatable, ids};
use signex_net::{LaneLink, NetNames, link_lanes, sheet_lane_nets};
use signex_output::timing::TimingDrawing;
use signex_types::schematic::SchTimingDiagram;

use crate::app::Signex;
use crate::app::project_sheets::{project_pages, resolve_child_reference_quiet};
use crate::app::sheet_hierarchy::normalised_key;
use crate::app::state::project_case::fold_of;
use crate::app::state::{DocumentState, LoadedProject};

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

/// How many sheets of `project` have no engine: the pages its `.snxprj`
/// lists and the children its open sheets (`open`) name, matched by folded
/// key. Nothing is read from disk, so a closed sheet's own children are not
/// counted; the count is zero only when every sheet of the project is open.
fn closed_sheets(docs: &DocumentState, project: &LoadedProject, open: &[&Path]) -> usize {
    let fold = fold_of(Some(project));
    let mut sheets: HashSet<String> = (project_pages(Some(project)).iter())
        .map(|page| normalised_key(page, fold))
        .collect();
    for path in open {
        let Some(engine) = docs.engines.get(*path) else {
            continue;
        };
        let dir = path.parent().unwrap_or_else(|| Path::new(""));
        let children = engine.document().child_sheets.iter();
        sheets.extend(
            children
                .filter_map(|child| resolve_child_reference_quiet(dir, &child.filename).ok())
                .map(|child| normalised_key(&child, fold)),
        );
    }
    for path in docs.engines.keys() {
        sheets.remove(&normalised_key(path, fold));
    }
    sheets.len()
}

/// What the query and Properties say of a binding whose net the open sheets
/// lack while `closed` sheets of the project are closed (#3575 S4).
pub(crate) fn not_checked(closed: usize) -> Translatable {
    Translatable::new(ids::TIMING_LANES_NOT_CHECKED).arg("count", closed)
}

/// `signex_net::sheet_lane_nets` of each open sheet, by the engine revision
/// it was read at: building a sheet's netlist on every update would cost
/// what the panel and the probe ask for many times over.
pub(crate) type LaneNetCache = HashMap<PathBuf, (u64, Arc<Vec<String>>)>;

impl Signex {
    /// The net names a lane of the sheet at `path` may link to, the scope
    /// `signex_net::lane_net_scope` gives: the sheet's own, then every open
    /// sheet of its project, each read by `signex_net::sheet_lane_nets`, the
    /// builder ERC reads too; with the count of the project's sheets left
    /// out, as only open sheets are read (#3575 S4).
    pub(crate) fn lane_net_names(&self, path: &Path) -> NetNames {
        let docs = &self.document_state;
        let Some(engine) = docs.engines.get(path) else {
            return NetNames::default();
        };
        let cache = &self.ui_state.timing.lane_nets;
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
        let mut open: Vec<&Path> = Vec::new();
        let owners = docs.ownership_index();
        for (other, engine) in &docs.engines {
            if owners.owner(&docs.projects, other).map(|p| p.id) != Some(project.id) {
                continue;
            }
            open.push(other.as_path());
            if other != path {
                project_names.extend(names_of(other.as_path(), engine).iter().cloned());
            }
        }
        drop(owners);
        let closed = closed_sheets(docs, project, &open);
        NetNames::new(sheet.iter().cloned(), project_names).with_closed_sheets(closed)
    }

    /// Read the lane nets of the open sheets whose revision moved; none
    /// while no open sheet holds a timing diagram. Run after every update.
    pub(super) fn sync_lane_net_cache(&mut self) {
        let docs = &self.document_state;
        let cache = &mut self.ui_state.timing.lane_nets;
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

    /// The drawing the canvas shows for `diagram` of the sheet at `sheet`,
    /// once one landed: a copied sheet holds the same ids.
    pub(crate) fn shown_timing_drawing(
        &self,
        sheet: &Path,
        diagram: uuid::Uuid,
    ) -> Option<&TimingDrawing> {
        self.ui_state.timing.renders.get(sheet, diagram)?.drawing()
    }

    /// The lanes of `diagram` and their links, on the sheet at `path`.
    pub(crate) fn timing_lane_links(
        &self,
        path: &Path,
        diagram: &SchTimingDiagram,
    ) -> (Vec<(u32, String)>, Vec<LaneLink>) {
        let lanes = lanes_of(diagram, self.shown_timing_drawing(path, diagram.uuid));
        let links = links_of(diagram, &lanes, &self.lane_net_names(path));
        (lanes, links)
    }
}
