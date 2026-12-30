//! #2698, mockup row 9: the command palette's RULES group lists the active
//! project's written rules, a typed query finds a rule by its name, and a
//! picked row opens the Rules tab on the rule.

use signex_drc_dsl::table::catalog::Domain;
use signex_i18n::{I18n, ids};
use signex_types::project::{DrcRuleSet, ProjectRules};

use crate::app::command_palette::{
    CommandAction, CommandEntry, CommandSource, build_catalog, group_for_display, rank_results_in,
};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;
use crate::app::state::queries::rules::domain_of;
use crate::app::{Signex, TabKind};

/// A width rule named after a net, as the mock draws it, and a clearance
/// rule.
const TEXT: &str = "rule Width_VBUS on track when net == \"VBUS\" require width >= 0.50mm then error\nrule gap on clearance require clearance >= 0.2mm then error\n";

/// A project storing [`TEXT`], its board open.
fn app_with_rules(dir: &tempfile::TempDir) -> (Signex, ProjectId) {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch"]);
    let project = &mut app.document_state.projects[0];
    project.data.pcb_file = Some("board.snxpcb".into());
    project.data.rules = Some(ProjectRules {
        drc: DrcRuleSet {
            dsl: Some(TEXT.into()),
            ..DrcRuleSet::default()
        },
        ..ProjectRules::default()
    });
    let board = signex_types::project::SetupProfile::Custom
        .pcb(2)
        .new_board();
    app.open_pcb_tab(dir.path().join("board.snxpcb"), "board".into(), board);
    let id = app.document_state.projects[0].id;
    (app, id)
}

fn rule_rows(app: &Signex) -> Vec<CommandEntry> {
    build_catalog(app)
        .into_iter()
        .filter(|entry| entry.source == CommandSource::Rule)
        .collect()
}

/// Every written rule of the project is a RULES row: its name, its first
/// limit as written with its bound, and its domain.
#[test]
fn the_rules_group_lists_every_written_rule() {
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = app_with_rules(&dir);
    let rows = rule_rows(&app);
    let shown: Vec<(&str, &str, &str)> = rows
        .iter()
        .map(|e| (e.label.as_str(), e.value.as_str(), e.detail.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Width_VBUS", "0.50mm min", "Physical"),
            ("gap", "0.2mm min", "Clearance"),
        ]
    );
    assert!(matches!(
        &rows[0].action,
        CommandAction::OpenRule { project, domain: Domain::Physical, rule }
            if *project == id && rule == "Width_VBUS"
    ));
}

/// A rule this build files under no domain (an unknown target) is not a
/// RULES row: the Rules tab lists it on no domain, so a pick could not
/// select it. The other rules keep their rows.
#[test]
fn a_rule_with_no_domain_is_not_a_row() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_rules(&dir);
    let text = format!("{TEXT}rule odd on glue require width >= 1mm then error\n");
    let odd = signex_drc_dsl::table::table(&text);
    assert_eq!(odd.rows.len(), 3, "the odd rule is a row of the table");
    assert_eq!(domain_of(&odd.rows[2]), None);
    if let Some(rules) = app.document_state.projects[0].data.rules.as_mut() {
        rules.drc.dsl = Some(text);
    }
    let names: Vec<String> = rule_rows(&app).into_iter().map(|e| e.label).collect();
    assert_eq!(names, ["Width_VBUS", "gap"]);
}

/// The group has its own RULES heading.
#[test]
fn the_rules_group_has_its_heading() {
    let i18n = I18n::en_us();
    assert_eq!(
        CommandSource::Rule.group_title(),
        ids::OVERLAY_PALETTE_GROUP_RULES
    );
    let title = signex_i18n::t!(i18n, CommandSource::Rule.group_title()).into_string();
    assert_eq!(title, "RULES");
}

/// Mockup row 9: "vbu" finds the net-named rule; every row holds the query.
#[test]
fn a_query_finds_a_rule_by_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let (app, _) = app_with_rules(&dir);
    let i18n = I18n::en_us();
    let catalog = build_catalog(&app);
    let found: Vec<&CommandEntry> = rank_results_in(&i18n, &catalog, "vbu")
        .into_iter()
        .map(|(idx, _)| &catalog[idx])
        .filter(|entry| entry.source == CommandSource::Rule)
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].label, "Width_VBUS");
}

/// With an empty query RULES keeps its place after FILES; the fixed order
/// of the other groups is unchanged.
#[test]
fn an_empty_query_puts_rules_last() {
    let row = |source| {
        (
            CommandEntry {
                source,
                label: String::new(),
                value: String::new(),
                detail: String::new(),
                action: CommandAction::OpenFile(Default::default()),
            },
            0,
        )
    };
    let mut rows = vec![
        row(CommandSource::Rule),
        row(CommandSource::File),
        row(CommandSource::Command),
    ];
    group_for_display(&mut rows, false);
    let order: Vec<CommandSource> = rows.iter().map(|(e, _)| e.source).collect();
    assert_eq!(
        order,
        [
            CommandSource::Command,
            CommandSource::File,
            CommandSource::Rule
        ]
    );
}

/// No open project, no RULES rows.
#[test]
fn no_project_lists_no_rules() {
    let (app, _task) = Signex::new();
    assert!(rule_rows(&app).is_empty());
}

/// A picked RULES row opens the project's Rules tab on the rule's domain
/// with the rule selected.
#[test]
fn a_picked_rule_opens_the_rules_tab_on_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_rules(&dir);
    let _ = app.open_palette_rule(id, Domain::Clearance, "gap".into());
    let active = &app.document_state.tabs[app.document_state.active_tab];
    assert!(matches!(active.kind, TabKind::Rules(held) if held == id));
    let tab = &app.document_view.project_tabs[&id].rules;
    assert_eq!(tab.grid.domain(), Domain::Clearance);
    assert_eq!(tab.selected.as_deref(), Some("gap"));
}

/// An edit of the rule text while the palette is open changes the stamp,
/// so the rows are built again.
#[test]
fn a_rule_edit_changes_the_catalog_stamp() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_rules(&dir);
    let before = crate::app::command_palette::catalog_stamp(&app);
    if let Some(rules) = app.document_state.projects[0].data.rules.as_mut() {
        rules.drc.dsl =
            Some("rule other on clearance require clearance >= 0.3mm then error\n".into());
    }
    assert_ne!(crate::app::command_palette::catalog_stamp(&app), before);
}
