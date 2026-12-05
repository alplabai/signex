//! The Interactive Routing page of Properties (#3497, mockup row 223): the
//! page that replaces the Track form while Interactive Routing or
//! Differential Pair Routing is armed. Its model is here: the switches and
//! the Preview's Hide, saved per user in `prefs.json` with the conflict
//! mode ([`RoutingPrefs`]); the values a route overrides, which last for
//! that route only and are never saved ([`RouteOverrides`]); the text typed
//! and not yet applied. `update` applies the page's events to the router,
//! `facts` reads what the page shows, `overlay` draws the clearance
//! boundaries and the length gauge. Decisions: `docs/DECISIONS.md`, #3497.

pub(super) mod facts;
mod overlay;
mod update;

use serde_json::{Map, Value, json};
use signex_engine::pcb::route::{GlossEffort, LoopRemoval, RouteGloss, RouteMode};
use signex_engine::pcb::via_types::ViaTypeKey;

/// One of the page's Behaviour switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RouteToggle {
    /// Automatically terminate routing: a route ends on a pad of its net.
    TerminateAtPad,
    /// Display clearance boundaries (Shift+K).
    ClearanceBoundaries,
    /// Reduce clearance display area: only round the leg on the pointer.
    ReduceClearanceArea,
    /// Show length gauge (Shift+L).
    LengthGauge,
    /// Remove loops: a route that duplicates a connection takes the old
    /// run off when it lands (#3498).
    RemoveLoops,
    /// The old run may go through vias (and they go with it).
    RemoveLoopsWithVias,
    /// Dead-ended stubs on the old run go too.
    RemoveNetAntennas,
}

impl RouteToggle {
    pub const ALL: [Self; 7] = [
        Self::TerminateAtPad,
        Self::ClearanceBoundaries,
        Self::ReduceClearanceArea,
        Self::LengthGauge,
        Self::RemoveLoops,
        Self::RemoveLoopsWithVias,
        Self::RemoveNetAntennas,
    ];

    /// The switch's key in `prefs.json`.
    const fn key(self) -> &'static str {
        match self {
            Self::TerminateAtPad => "terminate_at_pad",
            Self::ClearanceBoundaries => "clearance_boundaries",
            Self::ReduceClearanceArea => "reduce_clearance_area",
            Self::LengthGauge => "length_gauge",
            Self::RemoveLoops => "remove_loops",
            Self::RemoveLoopsWithVias => "remove_loops_with_vias",
            Self::RemoveNetAntennas => "remove_net_antennas",
        }
    }
}

/// The Behaviour switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteToggles {
    pub terminate_at_pad: bool,
    pub clearance_boundaries: bool,
    pub reduce_clearance_area: bool,
    pub length_gauge: bool,
    pub remove_loops: bool,
    pub remove_loops_with_vias: bool,
    pub remove_net_antennas: bool,
}

impl Default for RouteToggles {
    /// As the approved mockup draws them (Caner, 2026-12-03, #3497): a
    /// route ends on a pad of its net, the clearance boundaries and the
    /// length gauge show. Loops are removed, not through vias, with their
    /// antennas (Caner, 2026-12-04, #3498). A saved choice wins over these.
    fn default() -> Self {
        Self {
            terminate_at_pad: true,
            clearance_boundaries: true,
            reduce_clearance_area: false,
            length_gauge: true,
            remove_loops: true,
            remove_loops_with_vias: false,
            remove_net_antennas: true,
        }
    }
}

impl RouteToggles {
    pub fn get(self, toggle: RouteToggle) -> bool {
        match toggle {
            RouteToggle::TerminateAtPad => self.terminate_at_pad,
            RouteToggle::ClearanceBoundaries => self.clearance_boundaries,
            RouteToggle::ReduceClearanceArea => self.reduce_clearance_area,
            RouteToggle::LengthGauge => self.length_gauge,
            RouteToggle::RemoveLoops => self.remove_loops,
            RouteToggle::RemoveLoopsWithVias => self.remove_loops_with_vias,
            RouteToggle::RemoveNetAntennas => self.remove_net_antennas,
        }
    }

    pub fn set(&mut self, toggle: RouteToggle, on: bool) {
        let slot = match toggle {
            RouteToggle::TerminateAtPad => &mut self.terminate_at_pad,
            RouteToggle::ClearanceBoundaries => &mut self.clearance_boundaries,
            RouteToggle::ReduceClearanceArea => &mut self.reduce_clearance_area,
            RouteToggle::LengthGauge => &mut self.length_gauge,
            RouteToggle::RemoveLoops => &mut self.remove_loops,
            RouteToggle::RemoveLoopsWithVias => &mut self.remove_loops_with_vias,
            RouteToggle::RemoveNetAntennas => &mut self.remove_net_antennas,
        };
        *slot = on;
    }

    /// What a landing route may take off under these switches (#3498).
    pub fn loop_removal(self) -> LoopRemoval {
        LoopRemoval {
            remove: self.remove_loops,
            with_vias: self.remove_loops_with_vias,
            net_antennas: self.remove_net_antennas,
        }
    }

    /// How many are on, for the Behaviour header of a closed section.
    pub fn count_on(self) -> usize {
        RouteToggle::ALL
            .into_iter()
            .filter(|t| self.get(*t))
            .count()
    }
}

/// What the page saves per user: the conflict mode, the switches and
/// whether the Preview drawing is hidden. The corner is the board's own
/// saved rule (#3495). Overrides are never saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoutingPrefs {
    pub conflict_mode: RouteMode,
    pub toggles: RouteToggles,
    pub preview_hidden: bool,
    /// Gloss while routing (#3498).
    pub gloss: RouteGloss,
}

impl Default for RoutingPrefs {
    /// Gloss: the route Weak, the tracks it pushes Off (Caner, 2026-12-04,
    /// #3498). A saved choice wins over these.
    fn default() -> Self {
        Self {
            conflict_mode: RouteMode::default(),
            toggles: RouteToggles::default(),
            preview_hidden: false,
            gloss: RouteGloss {
                route: GlossEffort::Weak,
                pushed: GlossEffort::Off,
            },
        }
    }
}

impl RoutingPrefs {
    /// The `prefs.json` value.
    pub fn to_json(self) -> Value {
        let mut map = Map::new();
        map.insert("conflict_mode".into(), json!(self.conflict_mode.token()));
        for toggle in RouteToggle::ALL {
            map.insert(toggle.key().into(), json!(self.toggles.get(toggle)));
        }
        map.insert("preview_hidden".into(), json!(self.preview_hidden));
        map.insert("gloss_route".into(), json!(self.gloss.route.token()));
        map.insert("gloss_pushed".into(), json!(self.gloss.pushed.token()));
        Value::Object(map)
    }

    /// The prefs in `value`; a missing or unreadable key keeps its default,
    /// so a value from a newer build still reads.
    pub fn from_json(value: Option<&Value>) -> Self {
        let mut prefs = Self::default();
        let Some(value) = value.and_then(Value::as_object) else {
            return prefs;
        };
        if let Some(mode) = value
            .get("conflict_mode")
            .and_then(Value::as_str)
            .and_then(RouteMode::from_token)
        {
            prefs.conflict_mode = mode;
        }
        for toggle in RouteToggle::ALL {
            if let Some(on) = value.get(toggle.key()).and_then(Value::as_bool) {
                prefs.toggles.set(toggle, on);
            }
        }
        if let Some(hidden) = value.get("preview_hidden").and_then(Value::as_bool) {
            prefs.preview_hidden = hidden;
        }
        let effort = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .and_then(GlossEffort::from_token)
        };
        if let Some(route) = effort("gloss_route") {
            prefs.gloss.route = route;
        }
        if let Some(pushed) = effort("gloss_pushed") {
            prefs.gloss.pushed = pushed;
        }
        prefs
    }
}

/// A value of the page a route can override.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RouteField {
    Width,
    /// The copper gap of a differential pair.
    Gap,
    ViaDiameter,
    ViaHole,
}

/// Values for the route being drawn (or the next one, before its first
/// click), never saved: `None` takes the rule's.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RouteOverrides {
    pub width_mm: Option<f64>,
    pub gap_mm: Option<f64>,
    pub via_diameter_mm: Option<f64>,
    pub via_hole_mm: Option<f64>,
    /// The layer-stack via type the route's vias take.
    pub via_style: Option<ViaTypeKey>,
}

impl RouteOverrides {
    pub fn get(&self, field: RouteField) -> Option<f64> {
        match field {
            RouteField::Width => self.width_mm,
            RouteField::Gap => self.gap_mm,
            RouteField::ViaDiameter => self.via_diameter_mm,
            RouteField::ViaHole => self.via_hole_mm,
        }
    }

    pub fn set(&mut self, field: RouteField, value: Option<f64>) {
        let slot = match field {
            RouteField::Width => &mut self.width_mm,
            RouteField::Gap => &mut self.gap_mm,
            RouteField::ViaDiameter => &mut self.via_diameter_mm,
            RouteField::ViaHole => &mut self.via_hole_mm,
        };
        *slot = value;
    }
}

/// A section of the page, for its folded state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RouteSection {
    Preview,
    Conflict,
    Corner,
    Behaviour,
    Rules,
}

/// The page's model: in `InteractionState::route_page`.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutePageState {
    pub toggles: RouteToggles,
    pub preview_hidden: bool,
    /// Gloss while routing (#3498): read at each click and when a route
    /// lands.
    pub gloss: RouteGloss,
    /// What `prefs.json` holds as far as this session knows: a change from
    /// it is written once by the update tail.
    pub saved: RoutingPrefs,
    pub overrides: RouteOverrides,
    /// Text typed into a field and not applied yet, and whether the last
    /// apply of it was refused.
    pub drafts: Vec<(RouteField, String, bool)>,
    /// The sections folded shut this session.
    pub folded: Vec<RouteSection>,
    /// The Conflict Resolution list is open (session only).
    pub conflict_menu_open: bool,
}

impl Default for RoutePageState {
    /// As the default prefs leave it, so the page agrees with what it
    /// counts as saved (gloss Weak / Off).
    fn default() -> Self {
        Self::booted(RoutingPrefs::default())
    }
}

impl RoutePageState {
    /// The page as `prefs` left it at launch.
    pub fn booted(prefs: RoutingPrefs) -> Self {
        Self {
            toggles: prefs.toggles,
            preview_hidden: prefs.preview_hidden,
            gloss: prefs.gloss,
            saved: prefs,
            overrides: RouteOverrides::default(),
            drafts: Vec::new(),
            folded: Vec::new(),
            conflict_menu_open: false,
        }
    }

    /// The prefs this state saves with `mode`.
    pub fn prefs(&self, mode: RouteMode) -> RoutingPrefs {
        RoutingPrefs {
            conflict_mode: mode,
            toggles: self.toggles,
            preview_hidden: self.preview_hidden,
            gloss: self.gloss,
        }
    }

    /// A route ended: its overrides and drafts go.
    pub fn end_route(&mut self) {
        self.overrides = RouteOverrides::default();
        self.drafts.clear();
    }

    /// The typed text of `field` not applied yet, and whether it was
    /// refused.
    pub fn draft(&self, field: RouteField) -> Option<(&str, bool)> {
        self.drafts
            .iter()
            .find(|(f, _, _)| *f == field)
            .map(|(_, text, refused)| (text.as_str(), *refused))
    }

    fn set_draft(&mut self, field: RouteField, text: String, refused: bool) {
        self.drafts.retain(|(f, _, _)| *f != field);
        self.drafts.push((field, text, refused));
    }

    fn drop_draft(&mut self, field: RouteField) {
        self.drafts.retain(|(f, _, _)| *f != field);
    }

    pub fn is_folded(&self, section: RouteSection) -> bool {
        self.folded.contains(&section)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every mode and switch survives the `prefs.json` value; a missing or
    /// broken key keeps its default and the rest still read.
    #[test]
    fn the_prefs_round_trip_and_a_broken_key_keeps_its_default() {
        for conflict_mode in RouteMode::ALL {
            for bits in 0..256u16 {
                let toggles = RouteToggles {
                    terminate_at_pad: bits & 1 != 0,
                    clearance_boundaries: bits & 2 != 0,
                    reduce_clearance_area: bits & 4 != 0,
                    length_gauge: bits & 8 != 0,
                    remove_loops: bits & 32 != 0,
                    remove_loops_with_vias: bits & 64 != 0,
                    remove_net_antennas: bits & 128 != 0,
                };
                let effort = |n: u16| GlossEffort::ALL[usize::from(n % 3)];
                let prefs = RoutingPrefs {
                    conflict_mode,
                    toggles,
                    preview_hidden: bits & 16 != 0,
                    gloss: RouteGloss {
                        route: effort(bits),
                        pushed: effort(bits / 3),
                    },
                };
                assert_eq!(RoutingPrefs::from_json(Some(&prefs.to_json())), prefs);
            }
        }
        assert_eq!(RoutingPrefs::from_json(None), RoutingPrefs::default());
        let broken =
            json!({"conflict_mode": "sideways", "length_gauge": 3, "terminate_at_pad": true});
        let read = RoutingPrefs::from_json(Some(&broken));
        assert_eq!(read.conflict_mode, RouteMode::Walkaround);
        assert!(read.toggles.length_gauge, "the default");
        assert!(read.toggles.terminate_at_pad);
    }

    /// #3573 (#3547 nit 15): the default page agrees with the default
    /// saved prefs, gloss Weak / Off, so it holds no unsaved change.
    #[test]
    fn the_default_page_is_the_saved_default() {
        let page = RoutePageState::default();
        assert_eq!(page.gloss.route, GlossEffort::Weak);
        assert_eq!(page.gloss.pushed, GlossEffort::Off);
        assert_eq!(page.prefs(page.saved.conflict_mode), page.saved);
    }

    /// Ending a route forgets its overrides and drafts, never the switches.
    #[test]
    fn a_route_ending_forgets_only_its_overrides() {
        let mut page = RoutePageState::default();
        page.toggles.terminate_at_pad = true;
        page.overrides.set(RouteField::Width, Some(0.25));
        page.set_draft(RouteField::Gap, "0.18".into(), false);
        page.end_route();
        assert_eq!(page.overrides, RouteOverrides::default());
        assert!(page.drafts.is_empty());
        assert!(page.toggles.terminate_at_pad);
    }
}
