//! Waive / restore a net-level ERC finding (#1581).
//!
//! Waivers live in the project's rule set (`ProjectRules::erc_net_waivers`),
//! keyed by rule id + net name. A toggle is one undoable rule-set edit (the
//! same history as the severity edits) that flips the project dirty; the
//! explicit save writes it through the project writer.

use iced::Task;
use signex_types::project::ProjectRules;

use super::super::super::*;

impl Signex {
    /// The panel rows for the active project's waivers: every stored
    /// (rule id, net) with how many findings the newest run hid for it.
    pub(crate) fn erc_waiver_entries(&self) -> Vec<crate::panels::ErcWaiverEntry> {
        erc_waiver_entries(self)
    }

    /// Waive (`waive`) or restore one (rule id, net) pair, then re-run ERC so
    /// the list matches. A project that stores no rules first snapshots this
    /// machine's preferences into the project, as "Store ERC rules" does, so
    /// the waiver has a place to live.
    pub(crate) fn handle_erc_net_waiver_set(
        &mut self,
        rule_id: &str,
        net: &str,
        waive: bool,
    ) -> Task<Message> {
        handle_erc_net_waiver_set(self, rule_id, net, waive)
    }

    /// The active project's rule set to add a waiver to: the stored one, or a
    /// snapshot of this machine's preferences when it stores none (said in
    /// the Messages panel, since the project's rules now travel with it). `None`
    /// (logged) without a project, or when the project holds a rule set from
    /// a newer build that storing would replace.
    pub(super) fn rules_for_waiver_edit(&self) -> Option<ProjectRules> {
        rules_for_waiver_edit(self)
    }

    /// The rule set "Store ERC rules in this project" would write: this
    /// machine's preferences and `User Default` DRC section, with the shipped
    /// profile named as provenance only when that rule set (ERC and DRC) is
    /// exactly that profile.
    pub(crate) fn seeded_project_rules(&self) -> ProjectRules {
        seeded_project_rules(self)
    }
}

fn erc_waiver_entries(app: &Signex) -> Vec<crate::panels::ErcWaiverEntry> {
    let Some(rules) = app
        .document_state
        .active_document_project()
        .and_then(|p| p.data.rules.as_ref())
    else {
        return Vec::new();
    };
    rules
        .erc_net_waivers
        .iter()
        .flat_map(|(rule_id, nets)| {
            nets.iter().map(move |net| crate::panels::ErcWaiverEntry {
                rule_id: rule_id.clone(),
                net: net.clone(),
                hidden: app
                    .document_state
                    .erc
                    .waived_hidden
                    .get(&(rule_id.clone(), net.clone()))
                    .copied()
                    .unwrap_or(0),
            })
        })
        .collect()
}

fn handle_erc_net_waiver_set(
    app: &mut Signex,
    rule_id: &str,
    net: &str,
    waive: bool,
) -> Task<Message> {
    // Asked first, so a held project file logs no rules copied into it.
    if app.refuse_if_active_project_leased().is_some() {
        return Task::none();
    }
    let Some(mut rules) = app.rules_for_waiver_edit() else {
        return Task::none();
    };
    if !signex_erc::waivers::set_waived(&mut rules.erc_net_waivers, rule_id, net, waive) {
        return Task::none();
    }
    if app.replace_project_rules(Some(rules), true).is_err() {
        return Task::none();
    }
    app.handle_run_erc()
}

fn rules_for_waiver_edit(app: &Signex) -> Option<ProjectRules> {
    let project = app.document_state.active_document_project()?;
    match project.data.rules.clone() {
        Some(rules) => Some(rules),
        None if app.active_project_has_unreadable_rules() => {
            crate::diagnostics::log_warning(
                "Not waiving: this project holds a rule set from a newer Signex that \
                     storing would replace.",
            );
            None
        }
        None => {
            crate::diagnostics::log_info(format!(
                "ERC: project {} now stores its own rules, copied from this \
                     machine's preferences, so the waiver has a place to live.",
                project.data.name
            ));
            Some(app.seeded_project_rules())
        }
    }
}

fn seeded_project_rules(app: &Signex) -> ProjectRules {
    let erc = signex_erc::project_rules::seed_from_overrides(
        &app.document_state.machine_rules.severity,
        &app.document_state.machine_rules.pin_matrix,
    );
    let drc = &app.document_state.machine_rules.drc;
    let shipped = signex_erc::project_rules::profile::builtin_profile();
    let seeded = signex_types::project::rule_set_sha256(&erc, drc);
    let profile = (seeded == shipped.content_sha256()).then(|| {
        signex_erc::project_rules::profile::profile_ref(
            &shipped,
            signex_erc::project_rules::profile::SOURCE_BUILTIN,
        )
    });
    // The machine's DRC rules travel too: storing rules switches DRC to
    // the project layer, which must hold what DRC used until now.
    ProjectRules {
        erc,
        profile,
        drc: drc.clone(),
        ..ProjectRules::default()
    }
}
