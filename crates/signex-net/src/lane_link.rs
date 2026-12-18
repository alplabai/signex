//! Which net each lane of a timing diagram stands for (#3522): the one
//! lane ↔ net decision, read by Properties, the canvas cross-probe, ERC and
//! `query_timing_diagrams`. Rules: `docs/architecture/snxsch-timing-diagram.md`,
//! "Lanes and nets".
//!
//! Order: an explicit binding (any net or bus member in scope, kept even
//! when the lane was renamed since, then shown stale; a binding to a net
//! not in scope leaves the lane unmatched while the scope is the whole
//! design, and stays bound, not checked, while a sheet of the project is
//! closed), then the net of the lane's exact name, then the one net whose
//! name matches ignoring case. The
//! sheet's nets are asked first, then the project's; a case-insensitive
//! match counts only when it is unique in the first scope that has one, so
//! two or more are a choice for the user and never bound on their own.

use signex_types::schematic::{LaneBinding, SchematicSheet, parse_bus_name, same_net_name};

/// The net names a lane may link to: the sheet's own, then the project's.
/// Both lists are sorted and hold each name once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NetNames {
    pub sheet: Vec<String>,
    pub project: Vec<String>,
    /// How many sheets of the project the names were not read from (in the
    /// app, a closed sheet whose read has not landed). Zero: the names are
    /// the whole design's, so a net they lack is missing.
    pub closed_sheets: usize,
}

impl NetNames {
    /// The scopes of `sheet` names and `project` names; the project scope
    /// holds the sheet's names too.
    pub fn new(
        sheet: impl IntoIterator<Item = String>,
        project: impl IntoIterator<Item = String>,
    ) -> Self {
        let sheet = sorted_once(sheet);
        let project = sorted_once(project.into_iter().chain(sheet.iter().cloned()));
        Self {
            sheet,
            project,
            closed_sheets: 0,
        }
    }

    /// These names, read with `closed` sheets of the project left out.
    pub fn with_closed_sheets(mut self, closed: usize) -> Self {
        self.closed_sheets = closed;
        self
    }

    /// Whether the names are the whole design's: no sheet was left out.
    pub fn is_complete(&self) -> bool {
        self.closed_sheets == 0
    }

    /// The names of `sheet` alone, with no project around it.
    pub fn of_sheet(sheet: &SchematicSheet) -> Self {
        Self::new(sheet_lane_nets(sheet), std::iter::empty())
    }

    /// Whether any scope holds `name` exactly.
    pub fn contains(&self, name: &str) -> bool {
        self.project
            .binary_search_by(|n| n.as_str().cmp(name))
            .is_ok()
    }

    /// The name in scope that is `name`: itself, else the one of the same
    /// join key (#3682), so a lane bound to `" VCC "` follows the net now
    /// shown as `VCC`.
    pub fn spelling_of(&self, name: &str) -> Option<&str> {
        if let Ok(at) = self.project.binary_search_by(|n| n.as_str().cmp(name)) {
            return Some(self.project[at].as_str());
        }
        (self.project.iter())
            .find(|n| same_net_name(n, name))
            .map(String::as_str)
    }
}

fn sorted_once(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = names.into_iter().filter(|n| !n.is_empty()).collect();
    names.sort();
    names.dedup();
    names
}

/// The net names of `sheet` a lane can name: every net its netlist names
/// (`build_netlist`, auto `N$k` names left out), every label and power-port
/// name, and every member of a bus label (`D[0..7]` gives its eight
/// members, named as the netlist names them). The one input of
/// [`lane_net_scope`], so ERC and the app link lanes against the same names.
pub fn sheet_lane_nets(sheet: &SchematicSheet) -> Vec<String> {
    let netlist = crate::build_netlist(sheet);
    let mut names: Vec<String> = netlist
        .nets
        .into_iter()
        .map(|net| net.name)
        .filter(|name| !crate::is_auto_name(name))
        .collect();
    for name in crate::sheet_net_names(sheet) {
        match parse_bus_name(name) {
            Ok(bus) => names.extend(bus.members()),
            Err(_) => names.push(name.to_string()),
        }
    }
    sorted_once(names)
}

/// The project scope of [`lane_net_scope`]: [`sheet_lane_nets`] of every
/// sheet of the project.
pub fn project_lane_nets<'a>(sheets: impl IntoIterator<Item = &'a SchematicSheet>) -> Vec<String> {
    sorted_once(sheets.into_iter().flat_map(sheet_lane_nets))
}

/// The names a lane of `sheet` may link to, its project's other sheets
/// being `project`: what Properties, the canvas, ERC and
/// `query_timing_diagrams` all pass to [`link_lanes`].
pub fn lane_net_scope<'a>(
    sheet: &SchematicSheet,
    project: impl IntoIterator<Item = &'a SchematicSheet>,
) -> NetNames {
    NetNames::new(sheet_lane_nets(sheet), project_lane_nets(project))
}

/// How a lane found its net.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LaneHow {
    /// The user bound it.
    Bound,
    /// A net carries the lane's name.
    Exact,
    /// The one net whose name matches ignoring case.
    CaseFolded,
    /// Two or more nets match ignoring case: a choice, no link.
    Ambiguous,
    /// No net matches.
    None,
}

impl LaneHow {
    /// The stable word `query_timing_diagrams` answers with.
    pub fn key(self) -> &'static str {
        match self {
            LaneHow::Bound => "bound",
            LaneHow::Exact => "exact",
            LaneHow::CaseFolded => "case_folded",
            LaneHow::Ambiguous => "ambiguous",
            LaneHow::None => "none",
        }
    }
}

/// One named lane and its net.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneLink {
    /// The lane's index, spacers counted.
    pub lane: u32,
    /// The lane's name now.
    pub name: String,
    /// The net it stands for; `None` when it matches none or several.
    pub net: Option<String>,
    pub how: LaneHow,
    /// For [`LaneHow::Ambiguous`], the nets that match, sorted.
    pub candidates: Vec<String>,
    /// For a binding made when the lane had another name, that name: the
    /// binding is kept, its lane is shown stale.
    pub stale_as: Option<String>,
    /// For a binding to a net no name in scope holds, that net: the lane
    /// is unmatched ([`LaneHow::None`]) and the binding stays in the sheet.
    /// Only while the scope is the whole design ([`NetNames::is_complete`]).
    pub missing_net: Option<String>,
    /// A binding to a net no name in scope holds while sheets of the
    /// project were left out ([`NetNames::closed_sheets`]): the lane stays
    /// [`LaneHow::Bound`], its net not checked.
    pub unchecked: bool,
}

impl LaneLink {
    /// Whether the lane stands for `net`.
    pub fn is_on(&self, net: &str) -> bool {
        self.net.as_deref() == Some(net)
    }
}

/// The link of every named lane of `lanes` (index, name now), in order.
/// A lane with no name (a spacer, an unnamed lane) has no link unless it
/// is bound. A binding of an index the diagram no longer has is ignored
/// here; it stays in the sheet.
pub fn link_lanes(
    lanes: &[(u32, &str)],
    bindings: &[LaneBinding],
    nets: &NetNames,
) -> Vec<LaneLink> {
    lanes
        .iter()
        .filter_map(|&(lane, name)| {
            let binding = bindings.iter().find(|b| b.lane == lane);
            if binding.is_none() && name.trim().is_empty() {
                return None;
            }
            Some(link_one(lane, name, binding, nets))
        })
        .collect()
}

fn link_one(lane: u32, name: &str, binding: Option<&LaneBinding>, nets: &NetNames) -> LaneLink {
    let mut link = LaneLink {
        lane,
        name: name.to_string(),
        net: None,
        how: LaneHow::None,
        candidates: Vec::new(),
        stale_as: None,
        missing_net: None,
        unchecked: false,
    };
    if let Some(binding) = binding {
        // A binding to a net not in scope (never there, or renamed or
        // removed since) stands for no net: unmatched, never bound. With a
        // sheet left out the net may be on it, so the binding stands.
        let shown = nets.spelling_of(&binding.net);
        if shown.is_none() {
            if nets.is_complete() {
                link.missing_net = Some(binding.net.clone());
                return link;
            }
            link.unchecked = true;
        }
        link.net = Some(shown.unwrap_or(&binding.net).to_string());
        link.how = LaneHow::Bound;
        link.stale_as = (!binding.is_current(Some(name))).then(|| binding.lane_name.clone());
        return link;
    }
    if nets.contains(name) {
        link.net = Some(name.to_string());
        link.how = LaneHow::Exact;
        return link;
    }
    for scope in [&nets.sheet, &nets.project] {
        let folded: Vec<&String> = scope
            .iter()
            .filter(|n| n.to_lowercase() == name.to_lowercase())
            .collect();
        match folded.as_slice() {
            [] => continue,
            [one] => {
                link.net = Some((*one).clone());
                link.how = LaneHow::CaseFolded;
            }
            several => {
                link.how = LaneHow::Ambiguous;
                link.candidates = several.iter().map(|n| (*n).clone()).collect();
            }
        }
        break;
    }
    link
}

/// The lanes of `links` that stand for `net`.
pub fn lanes_on_net(links: &[LaneLink], net: &str) -> Vec<u32> {
    links
        .iter()
        .filter(|link| link.is_on(net))
        .map(|link| link.lane)
        .collect()
}
