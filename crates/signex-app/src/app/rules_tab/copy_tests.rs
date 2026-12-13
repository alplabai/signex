//! #3748 (app-tabs-1-3): the Rules tab's pass on every `update` copies no
//! rule text, DRC rules or net classes out of the Model while none of them
//! moved, and still follows them when they do.

use signex_types::net_class::NetClass;
use signex_types::project::{DrcRuleSet, ProjectRules};

use super::source::RULES_COPIES;
use crate::app::Message;
use crate::app::handlers::menu::export::tests::app_workspace;

const ONE_RULE: &str =
    "rule sig_a on clearance when net == \"SIG\" require clearance >= 0.3mm then error\n";
const TWO_RULES: &str = "rule sig_a on clearance when net == \"SIG\" require clearance >= 0.3mm then error\nrule sig_b on clearance when net == \"SIG\" require clearance >= 0.4mm then warning\n";

fn copies() -> usize {
    RULES_COPIES.with(std::cell::Cell::get)
}

#[test]
fn a_rules_pass_where_nothing_moved_copies_no_rules_and_a_moved_text_is_followed() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch"]);
    let project = &mut app.document_state.projects[0];
    project.data.rules = Some(ProjectRules {
        drc: DrcRuleSet {
            dsl: Some(ONE_RULE.into()),
            ..DrcRuleSet::default()
        },
        ..ProjectRules::default()
    });
    project.data.net_classes = vec![NetClass {
        name: "PWR".into(),
        ..NetClass::default()
    }];
    let id = project.id;
    let _ = app.update(Message::Menu(crate::menu_bar::MenuMessage::command(
        "open_rules",
    )));
    let rows = |app: &crate::app::Signex| {
        app.document_view.project_tabs[&id]
            .rules
            .analysis
            .as_ref()
            .expect("analysed")
            .table
            .rows
            .len()
    };
    assert_eq!(rows(&app), 1);

    RULES_COPIES.with(|n| n.set(0));
    app.sync_rules_analysis();
    assert_eq!(copies(), 0, "nothing moved: nothing is copied");
    assert_eq!(rows(&app), 1);

    app.document_state.projects[0]
        .data
        .rules
        .as_mut()
        .expect("stored rules")
        .drc
        .dsl = Some(TWO_RULES.into());
    app.sync_rules_analysis();
    assert_eq!(rows(&app), 2, "the moved text is analysed again");
}
