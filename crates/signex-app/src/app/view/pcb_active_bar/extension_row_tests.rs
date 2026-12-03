//! An extension's Active Bar row (#2495): it ends its tool group's dropdown
//! below a separator, the group's own rows keep their order, and a pick runs
//! its command through `dispatch_command` like every row.

use super::tests::{bar_of, board_app, entries, rows};
use super::*;
use crate::extension::test_extension::{LABEL, SAY_HELLO, sample_host};
use crate::extension::{CommandFlags, CommandMetadata, Extension, ExtensionHost, ExtensionPoints};

const ANNOTATE: CommandMetadata = CommandMetadata {
    id: "ext.texter.annotate",
    category: "sample",
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};

#[derive(Debug)]
struct Annotated;

/// Adds one row to the Text group, which has a single row of its own.
struct Texter;

impl Extension for Texter {
    fn name(&self) -> &str {
        "texter"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .commands
            .add(&ANNOTATE, |_| Ok(Annotated))
            .expect("the command");
        points
            .menu_rows
            .add_active_bar_row(PcbBarGroup::Text, LABEL, ANNOTATE.id)
            .expect("the Active Bar row");
    }
}

/// #3035: a group with one row of its own gets its dropdown once an
/// extension adds a row, and the dropdown lists it.
#[test]
fn an_extension_row_in_a_one_row_group_gets_the_group_a_dropdown() {
    let text = PcbBarMenu::Group(PcbBarGroup::Text);
    let community = board_app();
    assert!(
        !bar_of(&community).iter().any(|item| opens(item, text)),
        "one row of its own: no dropdown"
    );

    let host = ExtensionHost::install(vec![Box::new(Texter)]).expect("install");
    let app = board_app().with_extensions(host);
    assert!(
        bar_of(&app).iter().any(|item| opens(item, text)),
        "the extension's row earns the dropdown"
    );
    let labels: Vec<String> = entries(&app, text)
        .into_iter()
        .filter_map(|entry| match entry {
            DropdownEntry::Item(item) => Some(item.label),
            _ => None,
        })
        .collect();
    assert_eq!(
        labels.last().map(String::as_str),
        Some("History"),
        "{labels:?}"
    );
    assert_eq!(labels.len(), 2, "the Text tool, then the row: {labels:?}");
}

/// The labels of `menu`'s entries, `---` for a separator.
fn labels(app: &Signex, menu: PcbBarMenu) -> Vec<String> {
    entries(app, menu)
        .into_iter()
        .map(|entry| match entry {
            DropdownEntry::Item(item) => item.label,
            DropdownEntry::Header(header) => header,
            _ => "---".to_owned(),
        })
        .collect()
}

#[test]
fn an_extension_row_ends_its_groups_dropdown_and_runs_its_command() {
    let route = PcbBarMenu::Group(crate::app::pcb_bar_groups::PcbBarGroup::Route);
    let tune = PcbBarMenu::Group(crate::app::pcb_bar_groups::PcbBarGroup::Tune);
    let community = board_app();
    let (host, _seen) = sample_host();
    let mut app = board_app().with_extensions(host);

    // Another group is unchanged; the Route group gains a separator and
    // the row, after its own rows.
    assert_eq!(labels(&app, tune), labels(&community, tune));
    let before = labels(&community, route);
    let after = labels(&app, route);
    assert_eq!(after[..before.len()], before[..]);
    assert_eq!(
        after[before.len()..],
        ["---".to_owned(), "History".to_owned()]
    );

    let row = rows(&app, route)
        .into_iter()
        .last()
        .expect("the extension row");
    assert!(!row.disabled, "its command has no context it waits for");
    let _ = app.update(row.on_press.expect("a live row"));
    assert!(
        app.ui_state
            .command_log
            .log
            .rows()
            .any(|logged| logged.command == SAY_HELLO)
    );
}
