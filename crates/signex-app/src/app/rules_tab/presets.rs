//! Presets in the app (#2398): a generic manufacturing tier merges its
//! minimums into the rules; a rule profile (`.snxrules`, from the profile
//! library the window holds) replaces them. What one changes and whether it
//! may be applied is the core's (`state/commands/rule_presets.rs`); here are
//! the library it is told, what the cards show, and the tier a new board or
//! the project setup starts from. Behaviour: `docs/DRC_RULES.md`, "Presets".

use signex_drc_dsl::table::presets::{RowChange, tier_in_force, with_tier};
use signex_types::project::{FabTemplate, ProjectData, ProjectRules, RuleProfile, SetupProfile};

use super::commands::run_rules_plan;
use super::{PresetPreview, edit_refusal, rule_refusal};
use crate::app::Signex;
use crate::app::state::ProjectId;

/// The minimums a tier card shows, in mm, read from the canonical tier
/// table (`FabTemplate::capabilities`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TierSpec {
    pub clearance: f64,
    pub width: f64,
    /// The smallest hole drilled, pad or via.
    pub drill: f64,
    pub annular: f64,
}

pub(crate) fn tier_spec(tier: FabTemplate) -> TierSpec {
    let limits = tier.capabilities();
    TierSpec {
        clearance: limits.clearance,
        width: limits.track_width,
        drill: limits.hole,
        annular: limits.annular_ring,
    }
}

/// The limits a rule of a preview had and has, as written (`0.15mm`), one
/// side `None` for an added or removed rule.
pub(crate) fn change_values(change: &RowChange) -> (Option<String>, Option<String>) {
    let limits = |text: &Option<String>| {
        let rows = signex_drc_dsl::table::table(text.as_deref()?);
        let row = rows.rows.first()?;
        let values: Vec<&str> = row.limits.iter().map(|l| l.value.as_str()).collect();
        (!values.is_empty()).then(|| values.join(", "))
    };
    (limits(&change.from), limits(&change.to))
}

/// What the rule of a preview row limits: its `on` target, read from the
/// text it has (a removed rule has the text it had); `None` for a target
/// this build does not know.
pub(crate) fn change_kind(change: &RowChange) -> Option<signex_drc_dsl::table::RuleKind> {
    let text = change.to.as_deref().or(change.from.as_deref())?;
    signex_drc_dsl::table::table(text).rows.first()?.kind
}

/// The name the New Project cards give `tier`.
pub(crate) fn tier_name(i18n: &signex_i18n::I18n, tier: FabTemplate) -> String {
    let card = match tier {
        FabTemplate::Standard => SetupProfile::Standard,
        FabTemplate::Advanced => SetupProfile::Advanced,
        FabTemplate::Hdi => SetupProfile::Hdi,
    };
    signex_i18n::t!(i18n, crate::app::new_project::profile_name_id(card)).into_string()
}

impl Signex {
    /// The fab profile whose limits the project `data` holds, the one rule
    /// the board sketch and the Layer Stack name it by (#2909): a fab tier
    /// whose rules are in force (`tier_in_force`), as a Presets tier leaves
    /// them, whatever profile the project names; else `otherwise`, the
    /// caller's own name for it.
    pub(crate) fn fab_profile_in_force(
        &self,
        data: &ProjectData,
        otherwise: impl FnOnce() -> Option<String>,
    ) -> Option<String> {
        fab_profile_in_force(self, data, otherwise)
    }

    /// The rule profiles that hold DRC rules, as read last; `None` while
    /// the library was never read.
    pub(crate) fn preset_profiles(&self) -> Option<Vec<&RuleProfile>> {
        preset_profiles(self)
    }

    /// [`Self::preset_profiles`] as the core is told them with a call.
    pub(crate) fn told_rule_profiles(&self) -> Option<Vec<RuleProfile>> {
        told_rule_profiles(self)
    }

    /// What applying `preset` to `id`'s rules changes, for the tab.
    pub(crate) fn preset_preview(
        &self,
        id: ProjectId,
        preset: &str,
    ) -> Result<PresetPreview, String> {
        preset_preview(self, id, preset)
    }

    /// `id`'s rules with `tier`'s `fab_*` rules merged in (#2311), for a
    /// tier picked in project setup. A project that stores no rules starts
    /// from this machine's, as any rule edit does.
    pub(crate) fn rules_with_tier(
        &self,
        id: ProjectId,
        tier: FabTemplate,
    ) -> Result<ProjectRules, String> {
        rules_with_tier(self, id, tier)
    }

    /// A tier picked for a new board of `id`: its `fab_*` rules merged into
    /// the project's, and its router tool and min slot set, as one
    /// rule-history step, nothing written until Save. A refusal is said in
    /// Messages; the board is made either way.
    pub(crate) fn seed_tier_rules(&mut self, id: ProjectId, tier: FabTemplate) {
        seed_tier_rules(self, id, tier)
    }

    /// Apply `preview` as one undo step, as `DocumentState::plan_preset`
    /// plans it: the tab's Apply. `text_waits`: typed rules text waits.
    pub(crate) fn apply_preset(
        &mut self,
        id: ProjectId,
        preview: &PresetPreview,
        text_waits: bool,
    ) -> Result<(), String> {
        apply_preset(self, id, preview, text_waits)
    }
}

fn fab_profile_in_force(
    app: &Signex,
    data: &ProjectData,
    otherwise: impl FnOnce() -> Option<String>,
) -> Option<String> {
    let drc = data.rules.as_ref().map(|rules| &rules.drc);
    match drc.and_then(tier_in_force) {
        Some(tier) => Some(tier_name(&app.ui_state.i18n, tier)),
        None => otherwise(),
    }
}

fn preset_profiles(app: &Signex) -> Option<Vec<&RuleProfile>> {
    let manager = &app.ui_state.profile_manager;
    manager.loaded.then(|| {
        manager
            .listing
            .profiles
            .iter()
            .map(|listed| &listed.profile)
            .filter(|profile| !profile.drc.is_empty())
            .collect()
    })
}

fn told_rule_profiles(app: &Signex) -> Option<Vec<RuleProfile>> {
    let profiles = app.preset_profiles()?;
    Some(profiles.into_iter().cloned().collect())
}

fn preset_preview(app: &Signex, id: ProjectId, preset: &str) -> Result<PresetPreview, String> {
    let profiles = app.told_rule_profiles();
    (app.document_state)
        .preset_preview(id, preset, profiles.as_deref())
        .map_err(rule_refusal)
}

fn rules_with_tier(app: &Signex, id: ProjectId, tier: FabTemplate) -> Result<ProjectRules, String> {
    let project = app
        .document_state
        .project_by_id(id)
        .ok_or("the project is no longer open")?;
    if project.data.has_unreadable_rules() {
        return Err(
            "this project holds a rule set from a newer Signex, which storing rules \
                 would replace"
                .into(),
        );
    }
    let mut rules = project
        .data
        .rules
        .clone()
        .unwrap_or_else(|| app.document_state.seeded_project_rules());
    rules.drc = with_tier(&rules.drc, tier).map_err(|e| edit_refusal(&e))?;
    Ok(rules)
}

fn seed_tier_rules(app: &mut Signex, id: ProjectId, tier: FabTemplate) {
    let limits = tier.capabilities();
    let (router, min_slot) = (Some(limits.router_tool_diameter), Some(limits.min_slot));
    let seeded = app
        .rules_with_tier(id, tier)
        .and_then(|rules| app.commit_fab_section(id, |drc| *drc = rules.drc, router, min_slot));
    if let Err(why) = seeded {
        crate::diagnostics::log_warning(format!(
            "New PCB: the {} fab tier rules were not added: {why}",
            tier.token()
        ));
    }
}

fn apply_preset(
    app: &mut Signex,
    id: ProjectId,
    preview: &PresetPreview,
    text_waits: bool,
) -> Result<(), String> {
    let plan = (app.document_state)
        .plan_preset(id, preview, text_waits)
        .map_err(rule_refusal)?;
    run_rules_plan(app, plan).map(drop)
}
