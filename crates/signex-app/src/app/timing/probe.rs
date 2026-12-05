//! The lane ↔ net cross-probe on the canvas (#3522 W6, mockup #m231,
//! Q-S10). Hovering a lane previews its net and says so ("SCK lane ↔ net
//! SCK · 2 pins"); clicking a lane of a selected diagram highlights the
//! net on every sheet, and with Cross Select Mode on on the board too.
//! The other way, a highlighted or selected net lights the lanes that stand
//! for it. A lane is found in the bands the drawing laid out, tested only
//! for diagrams whose box holds the pointer (R10); nothing is drawn again
//! for a hover, the canvas marks the bands over the drawing it has.

use std::collections::BTreeMap;
use std::path::PathBuf;

use iced::Task;
use signex_i18n::{Arg, ids};
use signex_net::lanes_on_net;
use signex_output::timing::TimingPlacement;
use uuid::Uuid;

use super::lanes::links_of;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, Tool};

/// The lanes the canvas marks: lit ones by diagram, and the one under the
/// pointer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaneMarks {
    lit: BTreeMap<Uuid, Vec<u32>>,
    hovered: Option<(Uuid, u32)>,
}

impl LaneMarks {
    /// The lanes of `diagram` whose net is highlighted or selected.
    #[must_use]
    pub fn lit(&self, diagram: Uuid) -> &[u32] {
        self.lit.get(&diagram).map_or(&[], Vec::as_slice)
    }

    /// The lane under the pointer.
    #[must_use]
    pub fn hovered(&self) -> Option<(Uuid, u32)> {
        self.hovered
    }
}

/// The lane under the pointer and the line the canvas card shows for it.
#[derive(Debug, Clone, Default)]
pub struct LaneProbe {
    pub hovered: Option<(Uuid, u32)>,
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
        let path = self.document_state.active_path.as_ref()?;
        let sheet = self.document_state.engines.get(path)?.document();
        let diagrams: Vec<_> = sheet.timing_diagrams().collect();
        diagrams.into_iter().rev().find_map(|diagram| {
            let drawn = self.shown_timing_drawing(diagram.uuid)?;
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
                path: path.clone(),
                diagram: diagram.uuid,
                lane: lane.index,
                name: lane.name.clone(),
            })
        })
    }

    /// The net `hit` stands for.
    pub(crate) fn lane_net(&self, hit: &LaneHit) -> Option<String> {
        let sheet = self.document_state.engines.get(&hit.path)?.document();
        let diagram = sheet.timing_diagrams().find(|d| d.uuid == hit.diagram)?;
        let (_, links) = self.timing_lane_links(&hit.path, diagram);
        links.into_iter().find(|l| l.lane == hit.lane)?.net
    }

    fn lane_probe_allowed(&self) -> bool {
        let state = &self.interaction_state;
        state.current_tool == Tool::Select
            && state.placement.is_none()
            && state.editing_text.is_none()
    }

    /// The pointer moved to the sheet point `(x, y)`: preview the net of
    /// the lane under it and say so, or stop when it left the lane.
    pub(crate) fn observe_timing_lane_hover(&mut self, x: f64, y: f64) {
        let hit = if self.lane_probe_allowed() {
            self.lane_at(x, y)
        } else {
            None
        };
        let Some(hit) = hit else {
            self.clear_timing_lane_hover();
            return;
        };
        let key = Some((hit.diagram, hit.lane));
        if self.ui_state.timing.probe.hovered == key {
            return;
        }
        self.ui_state.timing.probe.hovered = key;
        self.ui_state.timing.probe.line = Some(self.preview_lane(&hit));
        if self.sync_timing_lane_marks() {
            self.repaint_timing();
        }
    }

    /// The pointer left the lane or the canvas: no preview, no line.
    pub(crate) fn clear_timing_lane_hover(&mut self) {
        if self.ui_state.timing.probe.hovered.is_none() {
            return;
        }
        self.ui_state.timing.probe = LaneProbe::default();
        if self.document_view.net_nav.lane_preview.take().is_some() {
            self.sync_net_highlight_to_canvases();
        }
        if self.sync_timing_lane_marks() {
            self.repaint_timing();
        }
    }

    /// Preview the net of `hit` and the probe line for it.
    fn preview_lane(&mut self, hit: &LaneHit) -> String {
        let lane = hit.name.clone();
        let Some(net) = self.lane_net(hit) else {
            self.preview_net_named(&hit.path, None);
            let i18n = &self.ui_state.i18n;
            return i18n.message_plain(ids::TIMING_LANES_PROBE_NONE, &[("lane", Arg::from(lane))]);
        };
        let pins = self.preview_net_named(&hit.path, Some(&net));
        let i18n = &self.ui_state.i18n;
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

    /// A click at the sheet point `(x, y)`: on a lane of a selected diagram
    /// it highlights the lane's net and is taken; anywhere else `None`, and
    /// the click selects as it always does.
    pub(crate) fn timing_lane_clicked(&mut self, x: f64, y: f64) -> Option<Task<Message>> {
        if !self.lane_probe_allowed() {
            return None;
        }
        let hit = self.lane_at(x, y)?;
        let selected = &self.interaction_state.active_canvas().selected;
        if !selected.iter().any(|item| item.uuid == hit.diagram) {
            return None;
        }
        Some(match self.lane_net(&hit) {
            Some(net) => self.highlight_net_named(&hit.path, &net),
            None => {
                let line = self.ui_state.i18n.message_plain(
                    ids::TIMING_LANES_PROBE_NONE,
                    &[("lane", Arg::from(hit.name))],
                );
                crate::diagnostics::log_info(line);
                Task::none()
            }
        })
    }

    /// Light the lanes of the open sheets' diagrams whose net is
    /// highlighted or selected on the sheet in view, and mark the lane
    /// under the pointer. `true` when the marks changed.
    pub(crate) fn sync_timing_lane_marks(&mut self) -> bool {
        let any = (self.document_state.engines.values())
            .any(|e| e.document().timing_diagrams().next().is_some());
        let nets = if any {
            self.lighting_nets()
        } else {
            Vec::new()
        };
        let stamp = self.lit_stamp(&nets);
        let timing = &self.ui_state.timing;
        let lit = if timing.probe.lit_stamp == Some(stamp) {
            timing.renders.marks().lit.clone()
        } else {
            self.lit_timing_lanes(&nets)
        };
        let timing = &mut self.ui_state.timing;
        timing.probe.lit_stamp = Some(stamp);
        let marks = LaneMarks {
            lit,
            hovered: timing.probe.hovered,
        };
        timing.renders.set_marks(marks)
    }

    /// A hash of what the lit lanes depend on: the lighting nets, the
    /// sheets' revisions, the drawings shown and the project indexes.
    fn lit_stamp(&self, nets: &[(ProjectId, String)]) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::hash::DefaultHasher::new();
        nets.hash(&mut hasher);
        self.ui_state.timing.renders.revision().hash(&mut hasher);
        let mut engines: Vec<_> = (self.document_state.engines.iter())
            .map(|(path, engine)| (path, engine.revision()))
            .collect();
        engines.sort();
        engines.hash(&mut hasher);
        for (project, _) in nets {
            let index = self.document_view.net_nav.index.latest(*project);
            index
                .map(|data| std::sync::Arc::as_ptr(&data) as usize)
                .hash(&mut hasher);
        }
        hasher.finish()
    }

    /// The nets that light lanes, each with its project.
    fn lighting_nets(&self) -> Vec<(ProjectId, String)> {
        let mut nets = Vec::new();
        if let Some(highlight) = &self.document_view.net_nav.highlight {
            nets.push((highlight.project, highlight.name.clone()));
        }
        let selected = &self.interaction_state.active_canvas().selected;
        if let Some(path) = self.document_state.active_path.as_deref()
            && !selected.is_empty()
            && let Some(project) = self.document_state.document_project(path).map(|p| p.id)
        {
            for name in self.net_names_of_selection(path, selected) {
                nets.push((project, name));
            }
        }
        nets
    }

    fn lit_timing_lanes(&self, nets: &[(ProjectId, String)]) -> BTreeMap<Uuid, Vec<u32>> {
        let mut lit = BTreeMap::new();
        let docs = &self.document_state;
        let has_diagrams =
            |e: &signex_engine::Engine| e.document().timing_diagrams().next().is_some();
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
            let scope = self.lane_net_names(path);
            for diagram in engine.document().timing_diagrams() {
                let lanes =
                    super::lanes::lanes_of(diagram, self.shown_timing_drawing(diagram.uuid));
                let links = links_of(diagram, &lanes, &scope);
                let mut on: Vec<u32> = names.iter().flat_map(|n| lanes_on_net(&links, n)).collect();
                on.sort_unstable();
                on.dedup();
                if !on.is_empty() {
                    lit.insert(diagram.uuid, on);
                }
            }
        }
        lit
    }
}
