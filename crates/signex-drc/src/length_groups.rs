//! Length-matching groups (#2797, #4365): each member's routed length
//! against its group's band, and the spread of a group that sets a skew.
//! The one report the Length Matching tab (through
//! `signex_engine::pcb::length_match`) and the design rule check read.
//! Lengths are `pcb_geom::net_matched_length_mm`: the routed length the
//! Track panel and the board reports show, plus the net's via barrels
//! (#3462). The rules `builtin::matched_length` and
//! `builtin::matched_length_skew`: `docs/DRC_RULES.md`; the groups:
//! `docs/PCB_LENGTH_MATCHING.md`.

use pcb_geom::{PointNm, net_matched_length_mm};
use signex_types::format::mm_as_stored_nm;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_length::{LengthGroup, is_over_skew};
use uuid::Uuid;

use crate::findings::mm;
use crate::user_rules::USER_RULE_ID_PREFIX;
use crate::{DrcRules, LimitKind, Violation, ViolationKind};

/// Where a member stands against its group's band.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberStatus {
    InBand,
    /// Longer than the band: a reroute must shorten it.
    Over,
    /// Shorter than the band: tuning can lengthen it.
    Short,
    /// The net has no routed copper yet.
    Unrouted,
    /// The board has no net of that name.
    Missing,
    /// Routed, but with a via the layer stack cannot place (#4381 review):
    /// its length leaves out the barrels, so it is not compared, and the
    /// run names it as not checked ([`unmeasured_members`]).
    NotMeasured,
}

impl MemberStatus {
    /// The word the JSON answers use.
    pub const fn token(self) -> &'static str {
        match self {
            MemberStatus::InBand => "in_band",
            MemberStatus::Over => "over",
            MemberStatus::Short => "short",
            MemberStatus::Unrouted => "unrouted",
            MemberStatus::Missing => "missing",
            MemberStatus::NotMeasured => "not_measured",
        }
    }

    pub const fn is_out_of_band(self) -> bool {
        matches!(self, MemberStatus::Over | MemberStatus::Short)
    }

    /// Whether the member has a routed length to compare.
    pub const fn is_measured(self) -> bool {
        matches!(
            self,
            MemberStatus::InBand | MemberStatus::Over | MemberStatus::Short
        )
    }
}

/// One member's routed length against its group's target.
#[derive(Debug, Clone, PartialEq)]
pub struct MemberReport {
    pub net: String,
    /// `None` for a missing net or a length the geometry cannot hold.
    pub length_mm: Option<f64>,
    /// Length minus target, mm; `None` with no length.
    pub delta_mm: Option<f64>,
    pub status: MemberStatus,
}

impl MemberReport {
    /// The routed length, for a member that has one.
    pub fn measured_mm(&self) -> Option<f64> {
        self.length_mm.filter(|_| self.status.is_measured())
    }
}

/// The spread of a group's measured members against its skew.
#[derive(Debug, Clone, PartialEq)]
pub struct Skew {
    /// The longest member and its length; of equal ones, the first.
    pub longest: String,
    pub longest_mm: f64,
    /// The shortest member and its length; of equal ones, the first.
    pub shortest: String,
    pub shortest_mm: f64,
    /// Longest minus shortest, mm.
    pub spread_mm: f64,
    pub skew_mm: f64,
    /// The spread is over the skew, compared in whole nm.
    pub is_over: bool,
}

/// Where the skew a group is held to comes from (#4454).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkewSource {
    /// The group's own skew.
    Group,
    /// A written `matched_length` rule's (#4388), by its id
    /// (`user::<name>`).
    Rule(String),
}

impl SkewSource {
    /// The word the JSON answers use.
    pub fn token(&self) -> &'static str {
        match self {
            SkewSource::Group => "group",
            SkewSource::Rule(_) => "rule",
        }
    }

    /// The rule's name as the Rules tab shows it, for a rule's skew.
    pub fn rule_name(&self) -> Option<&str> {
        match self {
            SkewSource::Group => None,
            SkewSource::Rule(id) => Some(rule_name_of(id)),
        }
    }
}

/// The skew a group is held to and where it comes from: what the check,
/// the Length Matching tab and the command answers all read (#4454).
#[derive(Debug, Clone, PartialEq)]
pub struct AppliedSkew {
    pub skew_mm: f64,
    pub source: SkewSource,
}

/// The skew `group` on `board` is held to: its own, else the skew of the
/// written rule whose scope covers every member net the board has (#4388),
/// when `rules` are known. `None` with neither.
pub fn applied_skew(
    board: &PcbBoard,
    group: &LengthGroup,
    rules: Option<&DrcRules>,
) -> Option<AppliedSkew> {
    if let Some(skew_mm) = group.skew_mm {
        return Some(AppliedSkew {
            skew_mm,
            source: SkewSource::Group,
        });
    }
    let (skew_nm, id) = rule_skew(board, group, rules?)?;
    Some(AppliedSkew {
        skew_mm: pcb_geom::nm_to_mm(skew_nm),
        source: SkewSource::Rule(id),
    })
}

/// A rule's name from its id: without the `user::` prefix.
fn rule_name_of(id: &str) -> &str {
    id.strip_prefix(USER_RULE_ID_PREFIX).unwrap_or(id)
}

/// One group with its members' lengths.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupReport {
    pub group: LengthGroup,
    pub members: Vec<MemberReport>,
}

impl GroupReport {
    /// Members longer or shorter than the band.
    pub fn out_of_band(&self) -> usize {
        self.members
            .iter()
            .filter(|m| m.status.is_out_of_band())
            .count()
    }

    /// Members with no routed copper yet.
    pub fn unrouted(&self) -> usize {
        self.members
            .iter()
            .filter(|m| m.status == MemberStatus::Unrouted)
            .count()
    }

    /// The spread of the measured members against the group's skew; `None`
    /// with no skew set or fewer than two measured members. Unrouted and
    /// missing members are left out: they are reported on their own. A
    /// member not measured is left out too, and named in the run's notes.
    pub fn skew(&self) -> Option<Skew> {
        self.skew_against(self.group.skew_mm?)
    }

    /// The spread of the measured members against a skew of `skew_mm`,
    /// the group's own or a written rule's (#4388); `None` with fewer than
    /// two measured members.
    pub fn skew_against(&self, skew_mm: f64) -> Option<Skew> {
        let spread = self.extremes()?;
        Some(Skew {
            is_over: is_over_skew(spread.spread_mm, skew_mm),
            skew_mm,
            ..spread
        })
    }

    /// Longest minus shortest measured member, mm, whatever the group's
    /// skew; `None` with fewer than two measured members.
    pub fn spread_mm(&self) -> Option<f64> {
        self.extremes().map(|spread| spread.spread_mm)
    }

    /// The longest and shortest measured members; `skew_mm` and `is_over`
    /// are not judged here, [`Self::skew`] fills them.
    fn extremes(&self) -> Option<Skew> {
        let mut measured = (self.members.iter())
            .filter_map(|m| m.measured_mm().map(|length| (m.net.as_str(), length)));
        let first = measured.next()?;
        let (mut longest, mut shortest, mut count) = (first, first, 1);
        for member in measured {
            count += 1;
            if member.1 > longest.1 {
                longest = member;
            }
            if member.1 < shortest.1 {
                shortest = member;
            }
        }
        if count < 2 {
            return None;
        }
        let spread_mm = longest.1 - shortest.1;
        Some(Skew {
            longest: longest.0.to_string(),
            longest_mm: longest.1,
            shortest: shortest.0.to_string(),
            shortest_mm: shortest.1,
            spread_mm,
            skew_mm: self.group.skew_mm.unwrap_or(0.0),
            is_over: false,
        })
    }
}

/// Every group of `board` with its members' lengths, in group order.
pub fn report(board: &PcbBoard) -> Vec<GroupReport> {
    board
        .options
        .length_groups
        .iter()
        .map(|group| GroupReport {
            members: group
                .members
                .iter()
                .map(|net| member_report(board, group, net))
                .collect(),
            group: group.clone(),
        })
        .collect()
}

/// A member of a group without a target (#4365 item 1) has no band: it is
/// in band whatever its length, with no delta; its skew is the group's.
fn member_report(board: &PcbBoard, group: &LengthGroup, net: &str) -> MemberReport {
    let length = member_net(board, net).map(|number| net_matched_length_mm(board, number));
    let (length_mm, status) = match length {
        None => (None, MemberStatus::Missing),
        Some(None) => (None, MemberStatus::Unrouted),
        Some(Some(mm)) if mm <= 0.0 => (Some(mm), MemberStatus::Unrouted),
        Some(Some(mm)) if !barrels_measurable(board, net) => (Some(mm), MemberStatus::NotMeasured),
        Some(Some(mm)) if !group.is_out_of_band(mm) => (Some(mm), MemberStatus::InBand),
        Some(Some(mm)) if mm > group.target_mm => (Some(mm), MemberStatus::Over),
        Some(Some(mm)) => (Some(mm), MemberStatus::Short),
    };
    MemberReport {
        net: net.to_string(),
        delta_mm: length_mm
            .filter(|_| status.is_measured() && group.has_target())
            .map(|mm| mm - group.target_mm),
        length_mm,
        status,
    }
}

/// Whether the member net called `net` has its via barrels measured: it
/// has no via, or the board's stack can place its copper layers.
fn barrels_measurable(board: &PcbBoard, net: &str) -> bool {
    member_net(board, net).is_none_or(|number| pcb_geom::net_via_barrels_measurable(board, number))
}

/// The members of `board`'s length groups the report marks
/// [`MemberStatus::NotMeasured`] (#4381 review): routed, with a via the
/// board's stack cannot place. Their lengths leave the barrels out, so the
/// run says it could not check them; the Length Matching tab reads the
/// same status.
pub fn unmeasured_members(board: &PcbBoard) -> Vec<UnmeasuredMember> {
    let mut out = Vec::new();
    for group in report(board) {
        for member in group.members {
            if member.status == MemberStatus::NotMeasured {
                out.push(UnmeasuredMember {
                    group: group.group.name.clone(),
                    net: member.net,
                });
            }
        }
    }
    out
}

/// A length-group member whose via barrels the run could not measure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnmeasuredMember {
    pub group: String,
    pub net: String,
}

/// The run note of `member`; shared with Run DRC's Messages.
pub fn unmeasured_member_warning(member: &UnmeasuredMember) -> signex_i18n_ids::Translatable {
    crate::notes::length_not_measured(&member.group, &member.net)
}

/// The number of the net a group names `name`, matched exactly; `None`
/// for no such net or net 0.
pub fn member_net(board: &PcbBoard, name: &str) -> Option<u32> {
    board
        .nets
        .iter()
        .find(|n| n.name == name && n.number != 0)
        .map(|n| n.number)
}

/// The length-matching group a finding is about, and the member for one
/// member's finding: what names it in a waiver key.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LengthSubject {
    pub group: Uuid,
    /// `None` for a group's skew finding.
    pub member: Option<String>,
}

/// Every length-matching finding of `board`, in group then member order:
/// one per member over or short ([`ViolationKind::MatchedLength`]:
/// `measured_nm` its length, `required_nm` the target) or unrouted or
/// missing ([`ViolationKind::MatchedLengthUnrouted`]: `measured_nm` 0,
/// `nets` 0 when missing), then one per group over its skew
/// ([`ViolationKind::MatchedLengthSkew`]: the nets longest then shortest,
/// `measured_nm` the spread, `required_nm` the skew). A group with no skew
/// of its own is held to the skew a written rule sets for all its member
/// nets ([`rule_skew`]); the finding then names that rule.
pub(crate) fn violations(board: &PcbBoard, rules: &DrcRules) -> Vec<Violation> {
    let nm = |mm: f64| mm_as_stored_nm(mm).unwrap_or(0);
    let mut found = Vec::new();
    for group in report(board) {
        let uuid = group.group.uuid;
        // A member not measured is a run note, not a finding.
        let reported = |m: &&MemberReport| {
            !matches!(m.status, MemberStatus::InBand | MemberStatus::NotMeasured)
        };
        for member in (group.members.iter()).filter(reported) {
            let net = member_net(board, &member.net).unwrap_or(0);
            let kind = if member.status.is_measured() {
                ViolationKind::MatchedLength
            } else {
                ViolationKind::MatchedLengthUnrouted
            };
            found.push(Violation {
                kind,
                items: Vec::new(),
                nets: (net, net),
                layers: 0,
                at: net_place(board, net),
                measured_nm: member.measured_mm().map_or(0, nm),
                required_nm: nm(group.group.target_mm),
                keepout: None,
                rule: None,
                length_group: Some(LengthSubject {
                    group: uuid,
                    member: Some(member.net.clone()),
                }),
                courtyard: None,
            });
        }
        // The group's own skew wins; else a written rule's, if one covers
        // every member net (#4388).
        let Some(applied) = applied_skew(board, &group.group, Some(rules)) else {
            continue;
        };
        let skew = group.skew_against(applied.skew_mm);
        let Some(skew) = skew.filter(|skew| skew.is_over) else {
            continue;
        };
        let rule = match applied.source {
            SkewSource::Group => None,
            SkewSource::Rule(id) => Some(id),
        };
        let longest = member_net(board, &skew.longest).unwrap_or(0);
        let shortest = member_net(board, &skew.shortest).unwrap_or(0);
        found.push(Violation {
            kind: ViolationKind::MatchedLengthSkew,
            items: Vec::new(),
            nets: (longest, shortest),
            layers: 0,
            at: net_place(board, longest),
            measured_nm: nm(skew.spread_mm),
            required_nm: nm(skew.skew_mm),
            keepout: None,
            rule,
            length_group: Some(LengthSubject {
                group: uuid,
                member: None,
            }),
            courtyard: None,
        });
    }
    found
}

/// The skew a written `matched_length` rule sets for `group` on `board`,
/// in nm, and the rule's id: the rule whose scope covers every member net
/// the board has, by the usual precedence. `None` with no such rule, or
/// when none of the group's nets is on the board.
fn rule_skew(board: &PcbBoard, group: &LengthGroup, rules: &DrcRules) -> Option<(i64, String)> {
    let mut nets: Vec<u32> = (group.members.iter())
        .filter_map(|name| member_net(board, name))
        .collect();
    nets.sort_unstable();
    nets.dedup();
    rules.set_limit(LimitKind::MaxMatchedLengthSkew, &nets)
}

/// Where a net's finding points: the start of its first track, else the
/// board's zero.
fn net_place(board: &PcbBoard, net: u32) -> PointNm {
    (board.segments.iter())
        .find(|s| net != 0 && s.net == net)
        .and_then(|s| PointNm::from_mm(s.start, "track.start").ok())
        .unwrap_or(PointNm::new(0, 0))
}

/// What a length finding on `board` says, with the numbers the Length
/// Matching tab shows: `DDR_DQ6 in length group DDR_DQ is over: 28.91 mm,
/// +0.41 mm from its target 28.5 ± 0.25 mm`, `DDR_DQ7 in length group
/// DDR_DQ is unrouted`, `length group DDR_DQ names GONE, which the board
/// does not have`, `length group DDR_DQ spreads 0.343 mm from DDR_DQ0
/// (28.5 mm) to DDR_DQ6 (28.157 mm), needs at most 0.25 mm (group skew)`,
/// or `(rule ddr_skew)` for a skew a written rule set. `None` for any other
/// finding.
pub fn describe_on(board: &PcbBoard, v: &Violation) -> Option<String> {
    let subject = v.length_group.as_ref()?;
    let group = (board.options.length_groups.iter()).find(|g| g.uuid == subject.group);
    let name = group.map_or("?", |g| g.name.as_str());
    let net_name = |number: u32| {
        (board.nets.iter())
            .find(|n| n.number == number && number != 0)
            .map_or("?", |n| n.name.as_str())
    };
    if v.kind == ViolationKind::MatchedLengthSkew {
        let lengths = report_of(board, subject.group);
        let length_of = |net: &str| {
            (lengths.iter())
                .find(|m| m.net == net)
                .and_then(MemberReport::measured_mm)
                .and_then(mm_as_stored_nm)
                .map_or_else(|| "?".to_string(), |nm| mm(nm).to_string())
        };
        let (long, short) = (net_name(v.nets.0), net_name(v.nets.1));
        // Where the skew came from (#4388): the group's own, or a rule's.
        let source = match v.rule.as_deref() {
            Some(id) => format!("rule {}", rule_name_of(id)),
            None => "group skew".to_string(),
        };
        return Some(format!(
            "length group {name} spreads {} mm from {long} ({} mm) to {short} ({} mm), \
             needs at most {} mm ({source})",
            mm(v.measured_nm),
            length_of(long),
            length_of(short),
            mm(v.required_nm)
        ));
    }
    let member = subject.member.as_deref().unwrap_or("?");
    if v.kind == ViolationKind::MatchedLengthUnrouted {
        return Some(if v.nets.0 == 0 {
            format!("length group {name} names {member}, which the board does not have")
        } else {
            format!("{member} in length group {name} is unrouted")
        });
    }
    let word = if v.measured_nm > v.required_nm {
        "over"
    } else {
        "short"
    };
    let tolerance = group
        .and_then(|g| mm_as_stored_nm(g.tolerance_mm.max(0.0)))
        .map_or(0.0, mm);
    Some(format!(
        "{member} in length group {name} is {word}: {} mm, {:+} mm from its target {} ± {} mm",
        mm(v.measured_nm),
        mm(v.measured_nm - v.required_nm),
        mm(v.required_nm),
        tolerance
    ))
}

/// The members of the group `uuid` on `board`; empty when it has none.
fn report_of(board: &PcbBoard, uuid: Uuid) -> Vec<MemberReport> {
    (board.options.length_groups.iter())
        .find(|g| g.uuid == uuid)
        .map(|group| {
            (group.members.iter())
                .map(|net| member_report(board, group, net))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "length_groups_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "length_skew_rule_tests.rs"]
mod skew_rule_tests;
