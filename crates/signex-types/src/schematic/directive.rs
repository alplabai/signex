//! Schematic directives (#2420, #1281, #1489): a Net Blanket, a Compile Mask, a
//! Differential Pair and a Net Parameters directive. They carry no
//! connectivity of their own; the netlist and ERC read them. Design note:
//! `docs/SCHEMATIC_DIRECTIVES.md`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Aabb, Point};

/// The ERC exclusion that matches every rule.
pub const ALL_ERC_RULES: &str = "*";

/// The suffixes that name the two halves of a differential pair when its
/// class does not pair by every suffix style.
pub const DIFF_PAIR_SUFFIXES: [&str; 2] = ["_P", "_N"];

/// Every suffix style a pair is matched by (`positive`, `negative`, the part
/// of the suffix the pair name keeps): `USB_D_P`/`USB_D_N`,
/// `USB_DP`/`USB_DN` or `USB_DP`/`USB_DM` (pair `USB_D`) and `CLK+`/`CLK-`
/// (`USB_D+`/`USB_D-` too). A `DP` half has two candidate partners; the
/// `DN` style comes first, so it is the default when neither is present.
pub const DIFF_PAIR_SUFFIX_PAIRS: [(&str, &str, &str); 4] = [
    ("_P", "_N", ""),
    ("DP", "DN", "D"),
    ("DP", "DM", "D"),
    ("+", "-", ""),
];

fn is_false(value: &bool) -> bool {
    !*value
}

/// How copper pours treat the nets under a Net Blanket. Stored and shown;
/// the board does not read it yet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlanketPour {
    #[default]
    Normal,
    KeepShort,
}

impl BlanketPour {
    pub fn is_normal(&self) -> bool {
        *self == Self::Normal
    }
}

/// How a Net Parameters, Differential Pair or Net Blanket directive is drawn
/// on the sheet, chosen per directive (#3397). Design note:
/// `docs/SCHEMATIC_DIRECTIVES.md`, "Drawing".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectiveDisplay {
    /// A box on a stem; a pair draws its coupled-pair glyph instead.
    #[default]
    Box,
    /// A small pill on the wire (or the outline) with a kind glyph and a name.
    Tag,
    /// A tiny kind glyph only; the rest is in the hover card and Properties.
    Glyph,
}

impl DirectiveDisplay {
    /// Every style, in the order Properties lists them.
    pub const ALL: [Self; 3] = [Self::Box, Self::Tag, Self::Glyph];

    pub fn is_box(&self) -> bool {
        *self == Self::Box
    }
}

/// The board pour a Net Blanket asks for (#2664): Update PCB keeps one pour
/// of `net` over the board outline on each of `layers`, at `priority`.
/// Design note: `docs/SCHEMATIC_DIRECTIVES.md`, "Board pours".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlanketBoardPour {
    /// The net the pours carry, by its design name.
    pub net: String,
    /// The copper layers, by their board layer token (`TopCopper`,
    /// `Inner1Copper`, `BottomCopper`).
    pub layers: Vec<String>,
    /// The pour priority the board's pours take.
    #[serde(default)]
    pub priority: u32,
}

impl BlanketBoardPour {
    /// The layer a new board pour gets when none is picked.
    pub const DEFAULT_LAYER: &'static str = "TopCopper";

    /// A pour of `net` on the top copper at priority 0.
    pub fn of_net(net: impl Into<String>) -> Self {
        Self {
            net: net.into(),
            layers: vec![Self::DEFAULT_LAYER.to_string()],
            priority: 0,
        }
    }

    /// The net trimmed, `None` when blank.
    pub fn net_name(&self) -> Option<&str> {
        Some(self.net.trim()).filter(|n| !n.is_empty())
    }
}

/// The routing rules a Net Parameters directive gives its net, in mm and A.
/// A rule left `None` is not set.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NetRules {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_diameter_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_hole_mm: Option<f64>,
    /// The current the net carries; information only, no rule is made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_a: Option<f64>,
}

impl NetRules {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether every set value is a finite number.
    pub fn is_finite(&self) -> bool {
        [
            self.width_mm,
            self.clearance_mm,
            self.via_diameter_mm,
            self.via_hole_mm,
            self.current_a,
        ]
        .into_iter()
        .flatten()
        .all(f64::is_finite)
    }
}

/// One directive placed on a sheet. Saved in `[extras.sheet]` as
/// `directives`, a list of tables tagged by `type`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SchDirective {
    /// A Net Blanket: a drawn region whose parameters apply to every net
    /// inside it: a net class, a track width, how pours treat the nets, and
    /// the ERC rules not reported inside it.
    Blanket {
        uuid: Uuid,
        start: Point,
        end: Point,
        /// The net class every net inside the region joins; `None` sets none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        net_class: Option<String>,
        /// ERC rule ids (`builtin::unused_pin`) not reported inside the
        /// region; [`ALL_ERC_RULES`] matches every rule.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        erc_exclusions: Vec<String>,
        /// The track width, in mm, of the nets it catches.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        track_width: Option<f64>,
        #[serde(default, skip_serializing_if = "BlanketPour::is_normal")]
        pour: BlanketPour,
        /// Whether a net whose wires only cross the edge is caught too.
        #[serde(default, skip_serializing_if = "is_false")]
        include_edge_nets: bool,
        /// The board pour Update PCB keeps for it; `None` asks for none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        board_pour: Option<BlanketBoardPour>,
        /// How its class label is drawn (#3397).
        #[serde(default, skip_serializing_if = "DirectiveDisplay::is_box")]
        display: DirectiveDisplay,
        /// Its outline's own colour (#4423); `None` is the theme's directive
        /// colour. Needs `snxsch/1.21`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<crate::theme::Color>,
        /// A see-through fill of its region (#4423); `None` fills nothing.
        /// Needs `snxsch/1.21`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fill: Option<crate::theme::Color>,
        /// Its outline's own line style (#4423); `None` is dashed. Needs
        /// `snxsch/1.21`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line_style: Option<crate::net_class::NetLineStyle>,
    },
    /// A region whose contents ERC and the netlist skip.
    CompileMask {
        uuid: Uuid,
        start: Point,
        end: Point,
    },
    /// Marks the net it sits on and its partner (`X_P` with `X_N`) as one
    /// differential pair, of the diff-pair class `class` when set.
    DiffPair {
        uuid: Uuid,
        position: Point,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        class: Option<String>,
        /// How it is drawn (#3397).
        #[serde(default, skip_serializing_if = "DirectiveDisplay::is_box")]
        display: DirectiveDisplay,
        /// Its own colour (#4358); `None` is the theme's directive colour,
        /// not written.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<crate::theme::Color>,
    },
    /// A flag on one wire giving its net a net class, a diff-pair class and
    /// routing rules.
    NetParameters {
        uuid: Uuid,
        position: Point,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        net_class: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diff_pair_class: Option<String>,
        #[serde(default, skip_serializing_if = "NetRules::is_empty")]
        rules: NetRules,
        /// Whether the flag lists the class and the rule values.
        #[serde(default, skip_serializing_if = "is_false")]
        show_on_flag: bool,
        /// How it is drawn (#3397).
        #[serde(default, skip_serializing_if = "DirectiveDisplay::is_box")]
        display: DirectiveDisplay,
        /// Its own colour (#4358); `None` is the theme's directive colour,
        /// not written.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        color: Option<crate::theme::Color>,
        /// Which way its Box flag points (#4358); up, as every flag did,
        /// is not written.
        #[serde(default, skip_serializing_if = "super::FlagDirection::is_up")]
        direction: super::FlagDirection,
    },
}

/// Which directive a [`SchDirective`] is, without its data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DirectiveKind {
    Blanket,
    CompileMask,
    DiffPair,
    NetParameters,
}

impl DirectiveKind {
    /// The name the file, the operands and the agent results use.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Blanket => "blanket",
            Self::CompileMask => "compile_mask",
            Self::DiffPair => "diff_pair",
            Self::NetParameters => "net_parameters",
        }
    }
}

/// A class name trimmed, `None` when blank.
fn trimmed(class: &Option<String>) -> Option<&str> {
    class.as_deref().map(str::trim).filter(|c| !c.is_empty())
}

impl SchDirective {
    pub fn uuid(&self) -> Uuid {
        match self {
            Self::Blanket { uuid, .. }
            | Self::CompileMask { uuid, .. }
            | Self::DiffPair { uuid, .. }
            | Self::NetParameters { uuid, .. } => *uuid,
        }
    }

    pub fn set_uuid(&mut self, id: Uuid) {
        match self {
            Self::Blanket { uuid, .. }
            | Self::CompileMask { uuid, .. }
            | Self::DiffPair { uuid, .. }
            | Self::NetParameters { uuid, .. } => *uuid = id,
        }
    }

    pub fn kind(&self) -> DirectiveKind {
        match self {
            Self::Blanket { .. } => DirectiveKind::Blanket,
            Self::CompileMask { .. } => DirectiveKind::CompileMask,
            Self::DiffPair { .. } => DirectiveKind::DiffPair,
            Self::NetParameters { .. } => DirectiveKind::NetParameters,
        }
    }

    /// The region of a Blanket or Compile Mask; `None` for a point directive.
    pub fn region(&self) -> Option<Aabb> {
        match self {
            Self::Blanket { start, end, .. } | Self::CompileMask { start, end, .. } => {
                Some(Aabb::new(start.x, start.y, end.x, end.y))
            }
            Self::DiffPair { .. } | Self::NetParameters { .. } => None,
        }
    }

    /// Whether `p` is inside the region, its edge included. A point
    /// directive contains nothing.
    pub fn region_contains(&self, p: Point) -> bool {
        self.region().is_some_and(|r| r.contains(p.x, p.y))
    }

    /// The point a move or a turn keeps the directive around: the centre of
    /// a region, the position of a point directive.
    pub fn anchor(&self) -> Point {
        match self {
            Self::Blanket { start, end, .. } | Self::CompileMask { start, end, .. } => {
                Point::new((start.x + end.x) * 0.5, (start.y + end.y) * 0.5)
            }
            Self::DiffPair { position, .. } | Self::NetParameters { position, .. } => *position,
        }
    }

    /// Where the directive's stem stands on its wire: a Net Parameters flag
    /// always, a Differential Pair while it names a class; `None` for a
    /// region or a pair without a class, in every Display. The junction dot
    /// of a stem on a wire is placed here (`signex_engine`, `stem_dots`).
    pub fn stem_foot(&self) -> Option<Point> {
        match self {
            Self::NetParameters { position, .. } => Some(*position),
            Self::DiffPair { position, .. } => self.diff_pair_class().map(|_| *position),
            Self::Blanket { .. } | Self::CompileMask { .. } => None,
        }
    }

    /// Every stored point mapped through `f`: a move, a turn or a mirror.
    pub fn map_points(&mut self, f: impl Fn(Point) -> Point) {
        match self {
            Self::Blanket { start, end, .. } | Self::CompileMask { start, end, .. } => {
                *start = f(*start);
                *end = f(*end);
            }
            Self::DiffPair { position, .. } | Self::NetParameters { position, .. } => {
                *position = f(*position)
            }
        }
    }

    /// Whether this is a Blanket that does not report `rule_id` inside it.
    pub fn excludes_rule(&self, rule_id: &str) -> bool {
        match self {
            Self::Blanket { erc_exclusions, .. } => erc_exclusions
                .iter()
                .any(|r| r == rule_id || r == ALL_ERC_RULES),
            _ => false,
        }
    }

    /// The net class of a Blanket or a Net Parameters directive, trimmed,
    /// when it sets one.
    pub fn net_class(&self) -> Option<&str> {
        match self {
            Self::Blanket { net_class, .. } | Self::NetParameters { net_class, .. } => {
                trimmed(net_class)
            }
            _ => None,
        }
    }

    /// The diff-pair class a Differential Pair or Net Parameters directive
    /// names, trimmed, when it names one.
    pub fn diff_pair_class(&self) -> Option<&str> {
        match self {
            Self::DiffPair { class, .. } => trimmed(class),
            Self::NetParameters {
                diff_pair_class, ..
            } => trimmed(diff_pair_class),
            _ => None,
        }
    }

    /// Whether a sheet holding this directive needs `snxsch/1.3`: a Net
    /// Parameters directive, a Blanket using a field added with it, or a
    /// Differential Pair naming a class. An older build would drop those.
    pub fn needs_format_1_3(&self) -> bool {
        match self {
            Self::NetParameters { .. } => true,
            Self::Blanket {
                track_width,
                pour,
                include_edge_nets,
                ..
            } => track_width.is_some() || !pour.is_normal() || *include_edge_nets,
            Self::DiffPair { class, .. } => class.is_some(),
            Self::CompileMask { .. } => false,
        }
    }

    /// The board pour a Net Blanket asks for (#2664); `None` for any other
    /// directive.
    pub fn board_pour(&self) -> Option<&BlanketBoardPour> {
        match self {
            Self::Blanket { board_pour, .. } => board_pour.as_ref(),
            _ => None,
        }
    }

    /// Whether a sheet holding this directive needs `snxsch/1.8`: a Net
    /// Blanket asking for a board pour. An older build would drop it.
    pub fn needs_board_pour_format(&self) -> bool {
        self.board_pour().is_some()
    }

    /// How the directive is drawn (#3397); a Compile Mask is always its
    /// outline, read as Box.
    pub fn display(&self) -> DirectiveDisplay {
        match self {
            Self::Blanket { display, .. }
            | Self::DiffPair { display, .. }
            | Self::NetParameters { display, .. } => *display,
            Self::CompileMask { .. } => DirectiveDisplay::Box,
        }
    }

    /// Set how the directive is drawn; a Compile Mask has no choice.
    pub fn set_display(&mut self, to: DirectiveDisplay) {
        match self {
            Self::Blanket { display, .. }
            | Self::DiffPair { display, .. }
            | Self::NetParameters { display, .. } => *display = to,
            Self::CompileMask { .. } => {}
        }
    }

    /// Whether a sheet holding this directive needs `snxsch/1.10`: a
    /// Display other than Box (#3397). An older build would drop it.
    pub fn needs_display_format(&self) -> bool {
        !self.display().is_box()
    }
}

/// The base name of a differential pair net (`USB_D` from `USB_D_P` or
/// `USB_D_N`); `None` when `net` carries neither suffix or nothing before it.
pub fn diff_pair_base(net: &str) -> Option<&str> {
    DIFF_PAIR_SUFFIXES
        .iter()
        .find_map(|suffix| net.strip_suffix(suffix))
        .filter(|base| !base.is_empty())
}

/// The two halves of a differential pair, named by a suffix style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffPairHalves {
    /// The pair's name: `USB_D` from `USB_D_P`, `USB_DP` or `USB_D+`.
    pub name: String,
    pub positive: String,
    pub negative: String,
}

impl DiffPairHalves {
    /// The other half of the pair from `net`: the negative when `net` is
    /// the positive, else the positive.
    pub fn partner_of(&self, net: &str) -> &str {
        if self.positive == net {
            &self.negative
        } else {
            &self.positive
        }
    }
}

/// The pair `net` belongs to by its suffix. `every_style` matches every
/// style of [`DIFF_PAIR_SUFFIX_PAIRS`]; otherwise only `_P` / `_N`. `None`
/// when `net` carries no suffix or nothing before it. A `DP` net gets its
/// `DN` pair; [`diff_pair_halves_present`] picks the partner that exists.
pub fn diff_pair_halves(net: &str, every_style: bool) -> Option<DiffPairHalves> {
    diff_pair_candidates(net, every_style).into_iter().next()
}

/// Every pair `net` belongs to by its suffix, in style order: `USB_DP` is a
/// half of `USB_DP`/`USB_DN` and of `USB_DP`/`USB_DM`; any other net has
/// at most one. Empty when `net` carries no suffix or nothing before it.
pub fn diff_pair_candidates(net: &str, every_style: bool) -> Vec<DiffPairHalves> {
    let styles = if every_style {
        &DIFF_PAIR_SUFFIX_PAIRS[..]
    } else {
        &DIFF_PAIR_SUFFIX_PAIRS[..1]
    };
    styles
        .iter()
        .filter_map(|(pos, neg, keep)| {
            let base = net
                .strip_suffix(pos)
                .or_else(|| net.strip_suffix(neg))
                .filter(|base| !base.is_empty())?;
            Some(DiffPairHalves {
                name: format!("{base}{keep}"),
                positive: format!("{base}{pos}"),
                negative: format!("{base}{neg}"),
            })
        })
        .collect()
}

/// The pair `net` belongs to whose other half `has_net` finds, else the
/// first candidate's (as [`diff_pair_halves`]): `USB_DP` with a `USB_DM`
/// net pairs with it, with neither partner it gets `USB_DN`.
pub fn diff_pair_halves_present(
    net: &str,
    every_style: bool,
    has_net: impl Fn(&str) -> bool,
) -> Option<DiffPairHalves> {
    let mut candidates = diff_pair_candidates(net, every_style);
    let at = (candidates.iter())
        .position(|h| has_net(h.partner_of(net)))
        .unwrap_or(0);
    (at < candidates.len()).then(|| candidates.swap_remove(at))
}

/// The ERC rule ids of an operand or a form field: comma separated, blanks
/// dropped, each kept once in the order given.
pub fn parse_erc_exclusions(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in text.split(',').map(str::trim).filter(|id| !id.is_empty()) {
        if !out.iter().any(|seen| seen == id) {
            out.push(id.to_string());
        }
    }
    out
}
