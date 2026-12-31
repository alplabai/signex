//! What the Length Matching tab and panel show (mockup row 107): the
//! board's groups with each member's length against the group's band, and
//! the views' own state: the filter, the folded groups, the group picked
//! for editing, the member picked in it, the typed text, a member being
//! dragged and the Delete group confirm. Nothing here edits the board.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use signex_engine::pcb::length_match::{MemberStatus, Skew};
use signex_i18n::{MessageId, ids};
use signex_types::pcb_length::LengthTopology;
use uuid::Uuid;

/// One member of a group, all from the board.
#[derive(Debug, Clone, PartialEq)]
pub struct LengthMemberRow {
    pub net: String,
    /// Routed length in mm; `None` for a net the board lacks.
    pub length_mm: Option<f64>,
    /// Length minus the group's target; `None` without a routed length.
    pub delta_mm: Option<f64>,
    pub status: MemberStatus,
    /// The differential pair the net is one half of, by name.
    pub pair: Option<String>,
}

impl LengthMemberRow {
    /// How far past the band edge an out-of-band member is, in mm: what
    /// it must lose (over) or gain (short) to come into the band.
    pub fn excess_mm(&self, tolerance_mm: f64) -> Option<f64> {
        if !self.status.is_out_of_band() {
            return None;
        }
        self.delta_mm
            .map(|delta| delta.abs() - tolerance_mm.max(0.0))
    }
}

/// One group with its members, in member order.
#[derive(Debug, Clone, PartialEq)]
pub struct LengthGroupRow {
    pub uuid: Uuid,
    pub name: String,
    /// The High Speed rule the group stands for (`MatchedLengths_<name>`).
    pub rule: String,
    pub target_mm: f64,
    pub tolerance_mm: f64,
    pub topology: LengthTopology,
    pub members: Vec<LengthMemberRow>,
    /// The skew the members must lie within of each other (#4365); `None`
    /// checks no skew.
    pub skew_mm: Option<f64>,
    /// The skew the group is held to (#4454): its own, else a written
    /// rule's; the check's pick. `None` checks no skew.
    pub applied_skew_mm: Option<f64>,
    /// The rule that sets [`Self::applied_skew_mm`], by its Rules tab name,
    /// for a group with no skew of its own.
    pub skew_rule: Option<String>,
    /// The measured members' spread against the applied skew; `None` with
    /// no skew or fewer than two measured members.
    pub spread: Option<Skew>,
    /// The measured members' longest minus shortest, mm, with or without a
    /// skew; `None` with fewer than two measured members (#4366).
    pub spread_mm: Option<f64>,
    /// The project's rule text has a rule called [`Self::rule`]: Delete
    /// group can take it too.
    pub has_rule: bool,
}

impl LengthGroupRow {
    /// Members longer or shorter than the band.
    pub fn out_of_band(&self) -> usize {
        self.members
            .iter()
            .filter(|m| m.status.is_out_of_band())
            .count()
    }

    /// Members whose via barrels the layer stack cannot place, so their
    /// length is not compared (#4381 review).
    pub fn not_measured(&self) -> usize {
        (self.members.iter())
            .filter(|m| m.status == MemberStatus::NotMeasured)
            .count()
    }

    /// The measured members are further apart than the skew.
    pub fn is_over_skew(&self) -> bool {
        self.spread.as_ref().is_some_and(|spread| spread.is_over)
    }

    /// The band's low and high ends, in mm.
    pub fn band_mm(&self) -> (f64, f64) {
        let tolerance = self.tolerance_mm.max(0.0);
        (self.target_mm - tolerance, self.target_mm + tolerance)
    }

    /// Whether the group has a target (`LengthGroup::has_target`); a group
    /// without one has a skew only (#4365 item 1) and shows no band.
    pub fn has_target(&self) -> bool {
        signex_types::pcb_length::is_a_target(self.target_mm)
    }

    /// The centre and half width the bars are drawn against, in mm: the
    /// band, or for a skew-only group the middle of its measured members
    /// with half the skew each side, so a member reads outside exactly when
    /// the spread is over the skew.
    pub fn bar_axis_mm(&self) -> (f64, f64) {
        if self.has_target() {
            return (self.target_mm, self.tolerance_mm.max(0.0));
        }
        let half = self.applied_skew_mm.unwrap_or(0.0).max(0.0) / 2.0;
        let mut measured = (self.members.iter())
            .filter(|m| m.status.is_measured())
            .filter_map(|m| m.length_mm);
        let Some(first) = measured.next() else {
            return (0.0, half);
        };
        let (low, high) = measured.fold((first, first), |(low, high), mm| {
            (low.min(mm), high.max(mm))
        });
        ((low + high) / 2.0, half)
    }
}

/// The groups of the board in view.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LengthMatchingFacts {
    pub board: PathBuf,
    /// A board from a newer build takes no edit.
    pub read_only: bool,
    pub groups: Vec<LengthGroupRow>,
    /// The board's net names, sorted: what Add net offers.
    pub nets: Vec<String>,
    /// The nets of a route being drawn on this board: their rows carry a
    /// "routing" pill.
    pub routing: Vec<String>,
}

impl LengthMatchingFacts {
    pub fn member_count(&self) -> usize {
        self.groups.iter().map(|g| g.members.len()).sum()
    }

    pub fn out_of_band(&self) -> usize {
        self.groups.iter().map(LengthGroupRow::out_of_band).sum()
    }

    /// Members not measured, in every group (#4381 review).
    pub fn not_measured(&self) -> usize {
        self.groups.iter().map(LengthGroupRow::not_measured).sum()
    }

    /// Groups whose measured members are further apart than their skew.
    pub fn over_skew(&self) -> usize {
        self.groups.iter().filter(|g| g.is_over_skew()).count()
    }

    pub fn group(&self, uuid: Uuid) -> Option<&LengthGroupRow> {
        self.groups.iter().find(|g| g.uuid == uuid)
    }

    /// Whether `net` is being routed on this board.
    pub fn is_routing(&self, net: &str) -> bool {
        self.routing.iter().any(|n| n == net)
    }
}

/// Which groups the views list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LengthFilter {
    #[default]
    All,
    /// Only groups with a member out of band, or over their skew.
    OutOfBand,
    /// One group, picked in the dock panel's filter.
    Group(Uuid),
}

impl LengthFilter {
    /// The tab's All | Out of band segments.
    pub const ALL: [LengthFilter; 2] = [LengthFilter::All, LengthFilter::OutOfBand];

    /// The tab's segment label; a single group has none (it reads its
    /// name).
    pub fn message(self) -> Option<MessageId> {
        match self {
            LengthFilter::All => Some(ids::LENGTH_MATCHING_FILTER_ALL),
            LengthFilter::OutOfBand => Some(ids::LENGTH_MATCHING_FILTER_OUT),
            LengthFilter::Group(_) => None,
        }
    }

    /// The dock panel's wording: "All groups", "Out of band only".
    pub fn panel_message(self) -> Option<MessageId> {
        match self {
            LengthFilter::All => Some(ids::LENGTH_MATCHING_PANEL_FILTER_ALL),
            LengthFilter::OutOfBand => Some(ids::LENGTH_MATCHING_PANEL_FILTER_OUT),
            LengthFilter::Group(_) => None,
        }
    }

    /// Whether `group` passes.
    pub fn shows(self, group: &LengthGroupRow) -> bool {
        match self {
            LengthFilter::All => true,
            LengthFilter::OutOfBand => group.out_of_band() > 0 || group.is_over_skew(),
            LengthFilter::Group(uuid) => group.uuid == uuid,
        }
    }
}

/// A typed field of the tab: the picked group's, or a new group's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LengthField {
    Name,
    Target,
    Tolerance,
    /// Empty clears the skew (#4366).
    Skew,
    NewName,
    NewTarget,
    NewTolerance,
    /// A new group's skew: with it, target and tolerance may stay empty
    /// (#4365 item 1).
    NewSkew,
}

impl LengthField {
    /// A field of the picked group, not of a new one.
    pub fn is_group_field(self) -> bool {
        matches!(
            self,
            LengthField::Name | LengthField::Target | LengthField::Tolerance | LengthField::Skew
        )
    }
}

/// The name of `topology` in the list.
pub fn topology_message(topology: LengthTopology) -> MessageId {
    match topology {
        LengthTopology::Star => ids::LENGTH_MATCHING_TOPOLOGY_STAR,
        LengthTopology::Chain => ids::LENGTH_MATCHING_TOPOLOGY_CHAIN,
        LengthTopology::FlyBy => ids::LENGTH_MATCHING_TOPOLOGY_FLY_BY,
        LengthTopology::T => ids::LENGTH_MATCHING_TOPOLOGY_T,
    }
}

/// A member being dragged to another group by its grip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberDrag {
    pub from: Uuid,
    pub net: String,
}

/// Delete group was pressed: the confirm is up for `group`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeleteAsk {
    pub group: Uuid,
    /// "Also delete rule …" is ticked.
    pub also_rule: bool,
}

/// An event of the tab or the panel.
#[derive(Debug, Clone, PartialEq)]
pub enum LengthMatchingMsg {
    /// "Open as tab", or Length Matching... on the board in view.
    TabOpened,
    /// The tab's "Show as panel": the compact panel docks beside the board.
    PanelShown,
    FilterPicked(LengthFilter),
    /// A panel group's header: fold or unfold it.
    GroupToggled(Uuid),
    /// A tab group's header: edit it.
    GroupPicked(Uuid),
    /// A member row: pick it and highlight its net on the board.
    MemberClicked {
        group: Uuid,
        net: String,
    },
    FieldTyped {
        field: LengthField,
        text: String,
    },
    /// Typed in a group header's rule box (Target, Tolerance or Skew): the group
    /// is picked and the text kept for Enter.
    RuleTyped {
        group: Uuid,
        field: LengthField,
        text: String,
    },
    /// Enter in a field: the picked group's field is applied; a new
    /// group's waits for Add Group.
    FieldSubmitted(LengthField),
    TopologyPicked {
        group: Uuid,
        topology: LengthTopology,
    },
    /// A group header's "Open in Rules": its rule in the Rules manager,
    /// High Speed.
    RulesOpened(Uuid),
    /// An out-of-band callout's "Show on board": the board tab, the net
    /// highlighted.
    MemberShown {
        net: String,
    },
    /// A member's grip pressed: it is being dragged.
    MemberDragged {
        group: Uuid,
        net: String,
    },
    /// The dragged member let go over `group`: it moves there.
    MemberDropped(Uuid),
    /// The dragged member let go anywhere else.
    DragEnded,
    NetAdded {
        group: Uuid,
        net: String,
    },
    MemberRemoved {
        group: Uuid,
        net: String,
    },
    GroupAdded,
    /// Delete group: the confirm opens.
    GroupDeleteAsked(Uuid),
    /// The confirm's "Also delete rule …".
    DeleteRuleToggled(bool),
    GroupDeleteCancelled,
    /// The confirm's Delete group: the group goes, and its rule when ticked.
    GroupDeleted(Uuid),
}

/// The views' own state, kept across panel context rebuilds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LengthMatchingUi {
    /// The board this state was made on; another board starts afresh.
    pub board: Option<PathBuf>,
    pub filter: LengthFilter,
    /// Panel groups folded shut.
    pub closed: BTreeSet<Uuid>,
    /// The group the tab edits.
    pub current: Option<Uuid>,
    /// The member picked in the current group, by net name.
    pub selected: Option<String>,
    pub drafts: BTreeMap<LengthField, String>,
    /// The member being dragged by its grip.
    pub dragging: Option<MemberDrag>,
    /// The Delete group confirm, while it is up.
    pub deleting: Option<DeleteAsk>,
}

impl LengthMatchingUi {
    /// Start afresh when `board` is not the board this state was made on.
    pub fn follow(&mut self, board: &Path) {
        if self.board.as_deref() != Some(board) {
            *self = Self {
                board: Some(board.to_path_buf()),
                ..Self::default()
            };
        }
    }

    /// Whether this state was made on `board`.
    pub fn is_for(&self, board: &Path) -> bool {
        self.board.as_deref() == Some(board)
    }

    /// The text shown in `field`: the typed draft, else `stored`.
    pub fn shown(&self, field: LengthField, stored: impl FnOnce() -> String) -> String {
        self.drafts.get(&field).cloned().unwrap_or_else(stored)
    }

    /// The view part of `msg`; the board edits are the app's.
    pub fn apply(&mut self, msg: &LengthMatchingMsg) {
        use LengthMatchingMsg as M;
        match msg {
            M::FilterPicked(filter) => self.filter = *filter,
            M::GroupToggled(group) => {
                if !self.closed.remove(group) {
                    self.closed.insert(*group);
                }
            }
            M::GroupPicked(group) => self.pick(*group),
            M::MemberClicked { group, net } => {
                self.pick(*group);
                self.selected = Some(net.clone());
            }
            M::FieldTyped { field, text } => {
                self.drafts.insert(*field, text.clone());
            }
            M::RuleTyped { group, field, text } => {
                self.pick(*group);
                self.drafts.insert(*field, text.clone());
            }
            M::MemberDragged { group, net } => {
                self.dragging = Some(MemberDrag {
                    from: *group,
                    net: net.clone(),
                });
            }
            M::MemberDropped(_) | M::DragEnded => self.dragging = None,
            M::GroupDeleteAsked(group) => {
                self.deleting = Some(DeleteAsk {
                    group: *group,
                    also_rule: false,
                });
            }
            M::DeleteRuleToggled(on) => {
                if let Some(ask) = &mut self.deleting {
                    ask.also_rule = *on;
                }
            }
            M::GroupDeleteCancelled => self.deleting = None,
            M::GroupDeleted(group) => {
                self.deleting = None;
                if self.current == Some(*group) {
                    self.current = None;
                    self.selected = None;
                    self.drafts.retain(|field, _| !field.is_group_field());
                }
            }
            M::MemberRemoved { net, .. } if self.selected.as_ref() == Some(net) => {
                self.selected = None;
            }
            M::TabOpened
            | M::PanelShown
            | M::FieldSubmitted(_)
            | M::TopologyPicked { .. }
            | M::RulesOpened(_)
            | M::MemberShown { .. }
            | M::NetAdded { .. }
            | M::MemberRemoved { .. }
            | M::GroupAdded => {}
        }
    }

    /// Edit `group`: the text typed for another group goes.
    fn pick(&mut self, group: Uuid) {
        if self.current != Some(group) {
            self.current = Some(group);
            self.selected = None;
            self.drafts.retain(|field, _| !field.is_group_field());
        }
    }

    /// Forget the text typed in `fields`: it was applied.
    pub fn drop_drafts(&mut self, fields: &[LengthField]) {
        self.drafts.retain(|field, _| !fields.contains(field));
    }
}
