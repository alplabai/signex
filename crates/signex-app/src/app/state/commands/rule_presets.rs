//! Presets of the DRC rules (#2398) as the core plans them: a generic
//! manufacturing tier merges its minimums into a project's rules; a rule
//! profile replaces them, as "Update from profile" does. Either is worked
//! out as a diff first, for the Rules tab and the two `rules_preset_*`
//! commands. The profiles come with the call: the window holds the library.
//! Behaviour: `docs/DRC_RULES.md`, "Presets".

use serde_json::{Value, json};
use signex_drc::{DrcRuleSection, adopt_profile_drc, diff_drc_against_profile};
use signex_drc_dsl::table::presets::{
    RowChange, RowChangeKind, diff_rows, tier_from_id, tier_id, with_tier,
};
use signex_types::project::{DrcRuleSet, FabProfileInfo, FabTemplate, RuleProfile};

use super::drc_rules::FabLimits;
use super::{CommandCall, CommandPlan, DrcRulesPlan, PlanRefusal, RuleRefusal, RulesAnswer};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::queries::text;
use crate::app::state::{DocumentState, ProjectId};

/// A preset picked: what applying it changes, and the DRC rules it leaves,
/// from the rules it was computed against.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetPreview {
    /// `tier:standard` or `profile:<name>`.
    pub preset: String,
    /// The tier or profile name, as shown.
    pub label: String,
    pub changes: Vec<RowChange>,
    /// Severity, rule-set and other changes, one line each.
    pub other: Vec<String>,
    /// Whose limits the preset copies and from where (#2311): a tier's
    /// own, or a fab profile's; `None` for a profile that names none.
    pub fab: Option<FabProfileInfo>,
    /// The project's DRC rules the preview was computed from.
    pub base: DrcRuleSet,
    /// The DRC rules after Apply.
    pub result: DrcRuleSet,
}

/// A preset named by id.
enum Preset<'a> {
    Tier(FabTemplate),
    Profile(&'a RuleProfile),
}

/// The id a tier is picked by.
pub(crate) fn tier_preset(tier: FabTemplate) -> String {
    format!("tier:{}", tier_id(tier))
}

/// The id a profile is picked by.
pub(crate) fn profile_preset(name: &str) -> String {
    format!("profile:{name}")
}

/// `preset`: `tier:<id>` or `profile:<name>`; a bare tier id or profile name
/// works too. `profiles`: those that hold DRC rules, `None` while the library
/// was never read.
fn find_preset<'a>(
    preset: &str,
    profiles: Option<&'a [RuleProfile]>,
) -> Result<Preset<'a>, RuleRefusal> {
    let preset = preset.trim();
    let (tier, profile) = match preset.split_once(':') {
        Some(("tier", id)) => (Some(id), None),
        Some(("profile", name)) => (None, Some(name)),
        _ => (Some(preset), Some(preset)),
    };
    if let Some(tier) = tier.and_then(tier_from_id) {
        return Ok(Preset::Tier(tier));
    }
    let Some(name) = profile else {
        return Err(unknown(preset).into());
    };
    (profiles.ok_or(RuleRefusal::ProfilesNotRead)?.iter())
        .find(|profile| profile.name == name)
        .map(Preset::Profile)
        .ok_or_else(|| unknown(preset).into())
}

fn unknown(preset: &str) -> String {
    let tiers: Vec<String> = FabTemplate::ALL.into_iter().map(tier_preset).collect();
    format!(
        "no preset is called '{preset}' ({} or profile:<name>)",
        tiers.join(", ")
    )
}

fn change_json(change: &RowChange) -> Value {
    json!({
        "rule": change.name,
        "change": change.kind.as_str(),
        "from": change.from,
        "to": change.to,
    })
}

/// A preview as `rules_preset_diff` and `rules_preset_apply` answer it.
pub(crate) fn preview_json(preview: &PresetPreview) -> Value {
    let count = |kind: RowChangeKind| preview.changes.iter().filter(|c| c.kind == kind).count();
    json!({
        "preset": preview.preset,
        "label": preview.label,
        "mode": if preview.preset.starts_with("tier:") { "merge" } else { "replace" },
        "added": count(RowChangeKind::Added),
        "changed": count(RowChangeKind::Changed),
        "removed": count(RowChangeKind::Removed),
        "changes": preview.changes.iter().map(change_json).collect::<Vec<_>>(),
        "other": preview.other,
        "fab": preview.fab,
    })
}

impl DocumentState {
    /// What applying `preset` to `id`'s rules changes.
    pub(crate) fn preset_preview(
        &self,
        id: ProjectId,
        preset: &str,
        profiles: Option<&[RuleProfile]>,
    ) -> Result<PresetPreview, RuleRefusal> {
        let base = self.open_drc_rules(id)?;
        let (preset, label, result, other, fab) = match find_preset(preset, profiles)? {
            Preset::Tier(tier) => (
                tier_preset(tier),
                tier_id(tier).to_string(),
                with_tier(base, tier)?,
                Vec::new(),
                Some(tier.info()),
            ),
            Preset::Profile(profile) => (
                profile_preset(&profile.name),
                profile.name.clone(),
                adopt_profile_drc(base, &profile.drc),
                diff_drc_against_profile(base, &profile.drc)
                    .iter()
                    .filter(|change| change.section != DrcRuleSection::RuleText)
                    .map(|change| change.describe())
                    .collect(),
                profile.fab.clone(),
            ),
        };
        let changes = diff_rows(
            base.dsl.as_deref().unwrap_or_default(),
            result.dsl.as_deref().unwrap_or_default(),
        );
        Ok(PresetPreview {
            preset,
            label,
            changes,
            other,
            fab,
            base: base.clone(),
            result,
        })
    }

    /// `preview` as one edit of `id`'s rules, for the tab's Apply and the
    /// command: the one place that decides whether a preset may be applied.
    /// Refused when the rules moved since the preview was computed, and while
    /// typed rules text waits (`text_waits`). A tier, or a fab profile naming
    /// a router tool or a min slot, sets those in the same step (mockup row
    /// 179d), so an undo restores them; a profile naming none leaves each as
    /// it is.
    pub(crate) fn plan_preset(
        &self,
        id: ProjectId,
        preview: &PresetPreview,
        text_waits: bool,
    ) -> Result<DrcRulesPlan, RuleRefusal> {
        self.preset_may_apply(id, &preview.base, text_waits)?;
        let fab = preview.fab.as_ref();
        Ok(DrcRulesPlan {
            project: id,
            drc: Some(preview.result.clone()),
            fab: FabLimits {
                router_tool_diameter: fab.and_then(|fab| fab.router_tool_diameter),
                min_slot: fab.and_then(|fab| fab.min_slot),
            },
            answer: RulesAnswer::Planned(preview_json(preview)),
        })
    }

    /// `rules_preset_apply document= preset=`: the diff `rules_preset_diff`
    /// shows, applied as one undo step.
    pub(super) fn plan_rules_preset_apply(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.rules_project(call, operands)?;
        let preset =
            text(operands, "preset").ok_or_else(|| "needs the operand `preset`".to_string())?;
        let preview = self.preset_preview(project, preset, call.rule_profiles.as_deref())?;
        // No command is asked about typed rules text.
        let plan = self.plan_preset(project, &preview, false)?;
        Ok(CommandPlan::DrcRules(plan))
    }
}
