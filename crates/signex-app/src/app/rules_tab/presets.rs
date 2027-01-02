//! Presets in the app (#2398): a generic manufacturing tier merges its
//! minimums into the rules; a rule profile (`.snxrules`, from the profile
//! library) replaces them, as "Update from profile" does. Either is shown
//! as a diff (added, changed and removed rules) before it is applied as
//! one undo step. Behaviour: `docs/DRC_RULES.md`, "Presets".

use serde_json::{Value, json};
use signex_drc::{DrcRuleSection, adopt_profile_drc, diff_drc_against_profile};
use signex_drc_dsl::table::presets::{
    RowChange, RowChangeKind, diff_rows, tier_from_id, tier_id, tier_in_force, with_tier,
};
use signex_types::project::{
    DrcRuleSet, FabTemplate, ProjectData, ProjectRules, RuleProfile, SetupProfile,
};

use super::commands::{Ran, answered, refused, text};
use super::{PresetPreview, edit_refusal};
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::state::ProjectId;

/// Why a profile preset cannot be read yet: the library is read off the
/// update loop.
pub(crate) const PROFILES_NOT_READ: &str =
    "the rule profiles are not read yet; they are being read, ask again";

/// A preset named by id.
enum Preset {
    Tier(FabTemplate),
    Profile(Box<RuleProfile>),
}

/// The id a tier is picked by.
pub(crate) fn tier_preset(tier: FabTemplate) -> String {
    format!("tier:{}", tier_id(tier))
}

/// The id a profile is picked by.
pub(crate) fn profile_preset(name: &str) -> String {
    format!("profile:{name}")
}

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

    /// `preset`: `tier:<id>` or `profile:<name>`; a bare tier id or
    /// profile name works too.
    fn find_preset(&self, preset: &str) -> Result<Preset, String> {
        find_preset(self, preset)
    }

    /// What applying `preset` to `id`'s rules changes.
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

    /// Apply `preview` as one undo step, unless the rules moved since it
    /// was computed. A tier, or a fab profile naming a router tool or a min
    /// slot, also sets the project's router tool diameter or min slot in
    /// the same step (mockup row 179d), so an undo restores them; a profile
    /// naming none leaves each as it is. Refused while typed rules text
    /// waits (`text_waits`).
    pub(crate) fn apply_preset(
        &mut self,
        id: ProjectId,
        preview: &PresetPreview,
        text_waits: bool,
    ) -> Result<(), String> {
        apply_preset(self, id, preview, text_waits)
    }

    /// `rules_preset_diff`: what applying `preset` changes. A profile
    /// preset before the library was read is refused while it is read.
    pub(crate) fn rules_preset_diff(&mut self, args: &CommandArgs) -> Ran {
        rules_preset_diff(self, args)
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

fn find_preset(app: &Signex, preset: &str) -> Result<Preset, String> {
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
        return Err(unknown(preset));
    };
    let profiles = app.preset_profiles().ok_or(PROFILES_NOT_READ)?;
    profiles
        .into_iter()
        .find(|p| p.name == name)
        .cloned()
        .map(|p| Preset::Profile(Box::new(p)))
        .ok_or_else(|| unknown(preset))
}

fn preset_preview(app: &Signex, id: ProjectId, preset: &str) -> Result<PresetPreview, String> {
    let base = app
        .rules_drc_of(id)
        .ok_or("the project is no longer open")?;
    let current = base.dsl.clone().unwrap_or_default();
    let (key, label, result, other, fab) = match app.find_preset(preset)? {
        Preset::Tier(tier) => {
            let result = with_tier(&base, tier).map_err(|e| edit_refusal(&e))?;
            let id = tier_id(tier).to_string();
            (tier_preset(tier), id, result, Vec::new(), Some(tier.info()))
        }
        Preset::Profile(profile) => {
            let other: Vec<String> = diff_drc_against_profile(&base, &profile.drc)
                .iter()
                .filter(|c| c.section != DrcRuleSection::RuleText)
                .map(|c| c.describe())
                .collect();
            let result = adopt_profile_drc(&base, &profile.drc);
            let fab = profile.fab.clone();
            (
                profile_preset(&profile.name),
                profile.name,
                result,
                other,
                fab,
            )
        }
    };
    let changes = diff_rows(&current, result.dsl.as_deref().unwrap_or_default());
    Ok(PresetPreview {
        preset: key,
        label,
        changes,
        other,
        fab,
        base,
        result,
    })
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
    (app.document_state).preset_may_apply(id, &preview.base, text_waits)?;
    let result: DrcRuleSet = preview.result.clone();
    let fab = preview.fab.as_ref();
    let router = fab.and_then(|fab| fab.router_tool_diameter);
    let min_slot = fab.and_then(|fab| fab.min_slot);
    app.commit_fab_section(id, |drc| *drc = result, router, min_slot)
}

fn rules_preset_diff(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match app.rules_project_named(args) {
        Ok(id) => id,
        Err(reason) => return refused(reason),
    };
    let Some(preset) = text(args, "preset") else {
        return refused("needs the operand `preset`");
    };
    match app.preset_preview(id, preset) {
        Ok(preview) => answered(preview_json(&preview)),
        // The library is read now; the answer is to ask again.
        Err(reason) if reason == PROFILES_NOT_READ => {
            (refused(reason).0, Signex::list_profiles_task())
        }
        Err(reason) => refused(reason),
    }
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

/// `rules_preset_apply {document, preset}`: the diff `rules_preset_diff`
/// shows, applied as one undo step.
pub(crate) fn rules_preset_apply(app: &mut Signex, args: &CommandArgs) -> Ran {
    let id = match app.rules_project_named(args) {
        Ok(id) => id,
        Err(reason) => return refused(reason),
    };
    let Some(preset) = text(args, "preset") else {
        return refused("needs the operand `preset`");
    };
    let preview = match app.preset_preview(id, preset) {
        Ok(preview) => preview,
        Err(reason) if reason == PROFILES_NOT_READ => {
            return (refused(reason).0, Signex::list_profiles_task());
        }
        Err(reason) => return refused(reason),
    };
    // No command is asked about typed rules text.
    match app.apply_preset(id, &preview, false) {
        Ok(()) => answered(preview_json(&preview)),
        Err(reason) => refused(reason),
    }
}
