//! A project ERC run as the rows, waivers and rule-set identity the
//! `signex-output` report writers take.
//!
//! The mapping is `signex_output::erc::run_facts`, the one the Tools > Reports
//! export calls too; this file only walks the run's findings and feeds it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_erc::project_run::ProjectErcReport;
use signex_erc::report_facts;
use signex_erc::rule_source::{self, RuleSource};
use signex_i18n::RenderTranslatable;
use signex_output::erc::run_facts;
use signex_output::erc_report::ErcReportWaiver;
use signex_output::{ErcReportRow, ErcReportRuleSet};
use signex_types::project::ProjectData;
use signex_types::schematic::SchematicSheet;

/// The unwaived findings of `report` as report rows, sheets in path order.
pub(crate) fn rows(
    report: &ProjectErcReport,
    sheets: &HashMap<PathBuf, SchematicSheet>,
    project_dir: &Path,
) -> Vec<ErcReportRow> {
    let mut paths: Vec<_> = report.by_path.keys().collect();
    paths.sort();
    let mut rows = Vec::new();
    for path in paths {
        let sheet_name = report_facts::sheet_label(path);
        let sheet = sheets.get(path);
        for v in &report.by_path[path] {
            let y = report_facts::shown_y(v, |y| sheet.map(|s| s.page_y(y)));
            rows.push(run_facts::row(
                path,
                Some(project_dir),
                &sheet_name,
                v.severity,
                &v.display_name(),
                &v.message,
                (v.location.x, y),
            ));
        }
    }
    rows
}

/// The project's stored waivers, per finding then per net, with whether each
/// hid a finding in this run (the Waivers list of the ERC panel).
pub(crate) fn waivers(data: &ProjectData, report: &ProjectErcReport) -> Vec<ErcReportWaiver> {
    run_facts::waivers(
        data.rules.as_ref(),
        &report.waived_findings,
        &report.lapsed_waivers,
        &report.waived_hidden,
    )
}

/// The rule set the run used, for the report header (#1085). A headless run
/// reads no machine preferences, so a project storing none gets the
/// built-in defaults. `rule_source` names which (#3633): `project` or
/// `built_in_defaults`; batch has no profile store. The built-in defaults
/// carry `signex-cli`'s hermetic-run note (#3648), both from
/// `signex_erc::rule_source`.
pub(crate) fn rule_set(data: &ProjectData) -> ErcReportRuleSet {
    let mut set = run_facts::rule_set(data.rules.as_ref(), &HashMap::new(), &HashMap::new());
    if data.rules.is_some() {
        set.rule_source = Some(RuleSource::Project.as_str());
    } else {
        set.rule_source = Some(RuleSource::BuiltInDefaults.as_str());
        set.rule_source_note = Some(rule_source::no_profile_named().render_en_us());
    }
    set
}
