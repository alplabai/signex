//! Cross-sheet net navigation: the sheet history, the persistent net
//! highlight, the hover insight and the cached project net index they read
//! (#1270, #1271, #1272).
//!
//! The Model holds all of it; the connectivity itself is the stitched project
//! netlist's ([`signex_net::NetIndex`]), never derived here.

mod highlight;
mod history;
pub mod hover;
mod index_cache;
mod jump;
mod reported;

pub use highlight::NetHighlight;
pub use history::SheetHistory;
pub use hover::{HoverCard, HoverDirective, HoverState};
pub use index_cache::{IndexOutcome, NetIndexCache, ProjectNetData, Stored};
pub use jump::JumpCursor;
pub use reported::ReportedWarnings;

/// What the user asked for while the index it needs was still being built:
/// run again once the index arrives. The latest request wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingNetAction {
    JumpToPartner,
    HighlightUnderCursor,
    /// Highlight the net at the point the request named, parked as
    /// `Pending::cursor` (a context menu's opening point, #2419).
    HighlightAtPoint,
    HighlightRelated,
    StepHighlight {
        forward: bool,
    },
    HoverDwell,
}

/// A command asked while its project's index was being built, with what it
/// was asked about: it runs only if that is still what the user is looking at.
#[derive(Debug, Clone)]
pub struct Pending {
    pub project: crate::app::state::ProjectId,
    pub action: PendingNetAction,
    pub sheet: Option<std::path::PathBuf>,
    pub selected: Vec<signex_types::schematic::SelectedItem>,
    /// Where the pointer was, for a command aimed at what is under it.
    pub cursor: Option<(f64, f64)>,
}

/// A `query_cross_references` (#1273) waiting for its project's index.
#[derive(Debug, Clone, PartialEq)]
pub struct WaitingCrossRefs {
    pub project: crate::app::state::ProjectId,
    /// The sheet the query named.
    pub document: std::path::PathBuf,
    pub waiting: crate::app::agent::WaitingCommand,
}

/// Everything cross-sheet navigation keeps between messages.
#[derive(Default)]
pub struct NetNavState {
    pub history: SheetHistory,
    pub highlight: Option<NetHighlight>,
    /// The net of the timing lane under the pointer (#3522): drawn in the
    /// highlight's place while the pointer rests on the lane, then gone.
    pub lane_preview: Option<NetHighlight>,
    pub hover: HoverState,
    pub index: NetIndexCache,
    /// A command waiting for its project's index.
    pub pending: Option<Pending>,
    /// Where the run of Go to net partner is in its ring.
    pub jump: Option<JumpCursor>,
    /// Stitch warnings already shown, shared with the net-class refresh.
    pub reported: ReportedWarnings,
    /// What the highlight's index refresh last saw, so an update that changed
    /// no connectivity, sheet list or class table does no planning.
    pub refresh_stamp: Option<u64>,
    /// The connectivity stamp and active sheet the cross references (#1273)
    /// last asked an index for, so an update that changed neither plans
    /// nothing.
    pub cross_ref_stamp: Option<(u64, Option<std::path::PathBuf>)>,
    /// Cross-reference queries waiting for an index build to land.
    pub cross_ref_queries: Vec<WaitingCrossRefs>,
    /// The stitch the net-class style job and the index job of one project
    /// share while both are in flight.
    pub stitch_share: crate::app::stitched_netlist::StitchShare,
    /// The index and panel state the Net Inspector's rows were last built
    /// from (#1269). Holding the index keeps its identity unique, so an
    /// update that changed neither builds no rows.
    /// What the Net Inspector's last sync saw (connectivity, projects, the
    /// active document and the panel state), so an update that changed none
    /// of them, such as a cursor move, does no planning. Cleared when an
    /// index lands.
    pub inspector_stamp: Option<u64>,
    pub inspector_source: Option<(
        std::sync::Arc<ProjectNetData>,
        crate::panels::NetInspectorState,
    )>,
}
