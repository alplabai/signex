//! The lane ↔ net cross-probe on the canvas (#3522 W6, mockup #m231,
//! Q-S10). Hovering a lane previews its net and says so ("SCK lane ↔ net
//! SCK · 2 pins"); clicking a lane of a selected diagram highlights the
//! net on every sheet, and with Cross Select Mode on on the board too.
//! The other way, a highlighted or selected net lights the lanes that stand
//! for it. A lane is found in the bands the drawing laid out, tested only
//! for diagrams whose box holds the pointer (R10); nothing is drawn again
//! for a hover, the canvas marks the bands over the drawing it has.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{Arg, ids};
use signex_net::lanes_on_net;
use signex_output::timing::TimingPlacement;
use uuid::Uuid;

use crate::app::state::ProjectId;
use crate::app::state::queries::timing::links_of;
use crate::app::{Message, Signex, Tool};

/// The lit lanes by sheet file, then diagram: a copied sheet holds the
/// same diagram ids, so an id alone names no diagram.
type LitLanes = BTreeMap<PathBuf, BTreeMap<Uuid, Vec<u32>>>;

/// A lane of one diagram of one sheet: its file, the diagram and the index.
pub type LaneOnSheet = (PathBuf, Uuid, u32);

/// The lanes the canvas marks: lit ones by sheet and diagram, and the one
/// under the pointer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaneMarks {
    lit: LitLanes,
    hovered: Option<LaneOnSheet>,
}

impl LaneMarks {
    /// The lanes of `diagram` of the sheet at `sheet` whose net is
    /// highlighted or selected.
    #[must_use]
    pub fn lit(&self, sheet: &Path, diagram: Uuid) -> &[u32] {
        let lanes = self.lit.get(sheet).and_then(|ids| ids.get(&diagram));
        lanes.map_or(&[], Vec::as_slice)
    }

    /// The lane under the pointer, when it is one of `diagram` of `sheet`.
    #[must_use]
    pub fn hovered_on(&self, sheet: &Path, diagram: Uuid) -> Option<u32> {
        let (at, id, lane) = self.hovered.as_ref()?;
        (at.as_path() == sheet && *id == diagram).then_some(*lane)
    }

    /// The lane under the pointer.
    #[must_use]
    pub fn hovered(&self) -> Option<&LaneOnSheet> {
        self.hovered.as_ref()
    }
}

/// The lane under the pointer and the line the canvas card shows for it.
#[derive(Debug, Clone, Default)]
pub struct LaneProbe {
    pub hovered: Option<LaneOnSheet>,
    pub line: Option<String>,
    /// What the lit lanes were last worked out from, so a pointer move
    /// that changed none of it works nothing out again (R10).
    lit_stamp: Option<u64>,
}

/// A lane under a point of the sheet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LaneHit {
    pub path: PathBuf,
    pub diagram: Uuid,
    pub lane: u32,
    pub name: String,
}

impl Signex {
    /// The named lane at the sheet point `(x, y)` of the sheet in view;
    /// the topmost diagram wins.
    pub(crate) fn lane_at(&self, x: f64, y: f64) -> Option<LaneHit> {
        lane_at(self, x, y)
    }

    /// The net `hit` stands for.
    pub(crate) fn lane_net(&self, hit: &LaneHit) -> Option<String> {
        lane_net(self, hit)
    }

    fn lane_probe_allowed(&self) -> bool {
        lane_probe_allowed(self)
    }

    /// The pointer moved to the sheet point `(x, y)`: preview the net of
    /// the lane under it and say so, or stop when it left the lane.
    pub(crate) fn observe_timing_lane_hover(&mut self, x: f64, y: f64) {
        observe_timing_lane_hover(self, x, y)
    }

    /// The pointer left the lane or the canvas: no preview, no line.
    pub(crate) fn clear_timing_lane_hover(&mut self) {
        clear_timing_lane_hover(self)
    }

    /// Preview the net of `hit` and the probe line for it.
    fn preview_lane(&mut self, hit: &LaneHit) -> String {
        preview_lane(self, hit)
    }

    /// A click at the sheet point `(x, y)`: on a lane of a selected diagram
    /// it highlights the lane's net and is taken; anywhere else `None`, and
    /// the click selects as it always does.
    pub(crate) fn timing_lane_clicked(&mut self, x: f64, y: f64) -> Option<Task<Message>> {
        timing_lane_clicked(self, x, y)
    }

    /// Light the lanes of the open sheets' diagrams whose net is
    /// highlighted or selected on the sheet in view, and mark the lane
    /// under the pointer. `true` when the marks changed.
    pub(crate) fn sync_timing_lane_marks(&mut self) -> bool {
        sync_timing_lane_marks(self)
    }

    /// A hash of what the lit lanes depend on: the lighting nets, the
    /// sheets' revisions, the closed sheets read and the drawings shown.
    fn lit_stamp(&self, nets: &[(ProjectId, String)]) -> u64 {
        lit_stamp(self, nets)
    }

    /// The nets that light lanes, each with its project.
    fn lighting_nets(&self) -> Vec<(ProjectId, String)> {
        lighting_nets(self)
    }

    fn lit_timing_lanes(&self, nets: &[(ProjectId, String)]) -> LitLanes {
        lit_timing_lanes(self, nets)
    }
}

fn lane_at(app: &Signex, x: f64, y: f64) -> Option<LaneHit> {
    let path = app.sheet_in_view()?;
    let sheet = app.document_state.engines.get(path)?.document();
    let diagrams: Vec<_> = sheet.timing_diagrams().collect();
    diagrams.into_iter().rev().find_map(|diagram| {
        let drawn = app.shown_timing_drawing(path, diagram.uuid)?;
        let size = (drawn.drawing.width_mm, drawn.drawing.height_mm);
        let placement = TimingPlacement::of(diagram, size);
        let (lo, hi) = placement.bounds();
        if x < lo[0] || x > hi[0] || y < lo[1] || y > hi[1] {
            return None;
        }
        let at = placement.from_sheet([x, y])?;
        let lane = drawn
            .lanes
            .iter()
            .find(|lane| !lane.name.trim().is_empty() && lane.contains(at))?;
        Some(LaneHit {
            path: path.to_path_buf(),
            diagram: diagram.uuid,
            lane: lane.index,
            name: lane.name.clone(),
        })
    })
}

fn lane_net(app: &Signex, hit: &LaneHit) -> Option<String> {
    let sheet = app.document_state.engines.get(&hit.path)?.document();
    let diagram = sheet.timing_diagrams().find(|d| d.uuid == hit.diagram)?;
    let (_, links) = app.timing_lane_links(&hit.path, diagram);
    links.into_iter().find(|l| l.lane == hit.lane)?.net
}

fn lane_probe_allowed(app: &Signex) -> bool {
    let state = &app.interaction_state;
    state.current_tool == Tool::Select
        && state.placement.is_none()
        && !app.is_text_edited_on(app.sheet_in_view())
}

fn observe_timing_lane_hover(app: &mut Signex, x: f64, y: f64) {
    let hit = if app.lane_probe_allowed() {
        app.lane_at(x, y)
    } else {
        None
    };
    let Some(hit) = hit else {
        app.clear_timing_lane_hover();
        return;
    };
    let key = Some((hit.path.clone(), hit.diagram, hit.lane));
    if app.ui_state.timing.probe.hovered == key {
        return;
    }
    app.ui_state.timing.probe.hovered = key;
    app.ui_state.timing.probe.line = Some(app.preview_lane(&hit));
    if app.sync_timing_lane_marks() {
        app.repaint_timing();
    }
}

fn clear_timing_lane_hover(app: &mut Signex) {
    if app.ui_state.timing.probe.hovered.is_none() {
        return;
    }
    app.ui_state.timing.probe = LaneProbe::default();
    if app.document_view.net_nav.lane_preview.take().is_some() {
        app.sync_net_highlight_to_canvases();
    }
    if app.sync_timing_lane_marks() {
        app.repaint_timing();
    }
}

fn preview_lane(app: &mut Signex, hit: &LaneHit) -> String {
    let lane = hit.name.clone();
    let Some(net) = app.lane_net(hit) else {
        app.preview_net_named(&hit.path, None);
        let i18n = &app.ui_state.i18n;
        return i18n.message_plain(ids::TIMING_LANES_PROBE_NONE, &[("lane", Arg::from(lane))]);
    };
    let pins = app.preview_net_named(&hit.path, Some(&net));
    let i18n = &app.ui_state.i18n;
    let mut args = vec![("lane", Arg::from(lane)), ("net", Arg::from(net))];
    match pins.filter(|p| !p.pins.is_empty()) {
        Some(pins) => {
            args.push(("count", Arg::from(pins.pins.len())));
            args.push(("pins", Arg::from(pins.pins.join(", "))));
            i18n.message_plain(ids::TIMING_LANES_PROBE_PINS, &args)
        }
        None => i18n.message_plain(ids::TIMING_LANES_PROBE, &args),
    }
}

fn timing_lane_clicked(app: &mut Signex, x: f64, y: f64) -> Option<Task<Message>> {
    if !app.lane_probe_allowed() {
        return None;
    }
    let hit = app.lane_at(x, y)?;
    let selected = &app.interaction_state.active_canvas().selected;
    if !selected.iter().any(|item| item.uuid == hit.diagram) {
        return None;
    }
    Some(match app.lane_net(&hit) {
        Some(net) => app.highlight_net_named(&hit.path, &net),
        None => {
            let line = app.ui_state.i18n.message_plain(
                ids::TIMING_LANES_PROBE_NONE,
                &[("lane", Arg::from(hit.name))],
            );
            crate::diagnostics::log_info(line);
            Task::none()
        }
    })
}

fn sync_timing_lane_marks(app: &mut Signex) -> bool {
    let any = (app.document_state.engines.values())
        .any(|e| e.document().timing_diagrams().next().is_some());
    let nets = if any { app.lighting_nets() } else { Vec::new() };
    let stamp = app.lit_stamp(&nets);
    let timing = &app.ui_state.timing;
    let lit = if timing.probe.lit_stamp == Some(stamp) {
        timing.renders.marks().lit.clone()
    } else {
        app.lit_timing_lanes(&nets)
    };
    let timing = &mut app.ui_state.timing;
    timing.probe.lit_stamp = Some(stamp);
    let marks = LaneMarks {
        lit,
        hovered: timing.probe.hovered.clone(),
    };
    timing.renders.set_marks(marks)
}

fn lit_stamp(app: &Signex, nets: &[(ProjectId, String)]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    nets.hash(&mut hasher);
    app.ui_state.timing.renders.revision().hash(&mut hasher);
    let closed = app.document_state.closed_lane_nets_revision();
    closed.hash(&mut hasher);
    let mut engines: Vec<_> = (app.document_state.engines.iter())
        .map(|(path, engine)| (path, engine.revision()))
        .collect();
    engines.sort();
    engines.hash(&mut hasher);
    hasher.finish()
}

fn lighting_nets(app: &Signex) -> Vec<(ProjectId, String)> {
    let mut nets = Vec::new();
    if let Some(highlight) = &app.document_view.net_nav.highlight {
        nets.push((highlight.project, highlight.name.clone()));
    }
    let selected = &app.interaction_state.active_canvas().selected;
    if let Some(path) = app.sheet_in_view()
        && !selected.is_empty()
        && let Some(project) = app.document_state.document_project(path).map(|p| p.id)
    {
        for name in app.net_names_of_selection(path, selected) {
            nets.push((project, name));
        }
    }
    nets
}

fn lit_timing_lanes(app: &Signex, nets: &[(ProjectId, String)]) -> LitLanes {
    let mut lit = LitLanes::new();
    let docs = &app.document_state;
    let has_diagrams = |e: &signex_engine::Engine| e.document().timing_diagrams().next().is_some();
    if nets.is_empty() || !docs.engines.values().any(has_diagrams) {
        return lit;
    }
    for (path, engine) in docs.engines.iter().filter(|(_, e)| has_diagrams(e)) {
        let project = docs.document_project(path).map(|p| p.id);
        let names: Vec<&str> = nets
            .iter()
            .filter(|(p, _)| Some(*p) == project)
            .map(|(_, name)| name.as_str())
            .collect();
        if names.is_empty() {
            continue;
        }
        let scope = docs.lane_net_names(path);
        for diagram in engine.document().timing_diagrams() {
            let drawn = app.shown_timing_drawing(path, diagram.uuid);
            let lanes = super::lanes::lanes_of(diagram, drawn);
            let links = links_of(diagram, &lanes, &scope);
            let mut on: Vec<u32> = names.iter().flat_map(|n| lanes_on_net(&links, n)).collect();
            on.sort_unstable();
            on.dedup();
            if !on.is_empty() {
                let on_sheet = lit.entry(path.clone()).or_default();
                on_sheet.insert(diagram.uuid, on);
            }
        }
    }
    lit
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copied sheet holds the same diagram ids: the marks of one sheet
    /// never show on the other.
    #[test]
    fn marks_of_two_sheets_holding_one_id_stay_apart() {
        let id = Uuid::from_u128(1);
        let (a, b) = (PathBuf::from("a.snxsch"), PathBuf::from("b.snxsch"));
        let mut lit = LitLanes::new();
        lit.entry(a.clone()).or_default().insert(id, vec![0]);
        let marks = LaneMarks {
            lit,
            hovered: Some((a.clone(), id, 1)),
        };
        assert_eq!(marks.lit(&a, id), [0]);
        assert!(marks.lit(&b, id).is_empty());
        assert_eq!(marks.hovered_on(&a, id), Some(1));
        assert_eq!(marks.hovered_on(&b, id), None);
    }

    /// Text that waits behind a tab leaves the other sheets' lanes alone
    /// (#4571).
    #[test]
    fn the_lane_probe_is_off_only_on_the_sheet_edited_in_place() {
        let (mut app, _boot) = Signex::new();
        let (a, b) = (PathBuf::from("a.snxsch"), PathBuf::from("b.snxsch"));
        app.interaction_state.editing_text = Some(crate::app::TextEditState {
            uuid: Uuid::from_u128(1),
            kind: signex_types::schematic::SelectedKind::Label,
            text: "CLK2".into(),
            original_text: "CLK".into(),
            world_x: 0.0,
            world_y: 0.0,
            sheet: Some(a.clone()),
            placement: None,
        });
        app.document_state.active_path = Some(a);
        assert!(!app.lane_probe_allowed());
        app.document_state.active_path = Some(b);
        assert!(app.lane_probe_allowed());
    }
}
