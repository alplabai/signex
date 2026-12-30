//! ADR-0006, "Contexts register": a duplicate registration fails, and each
//! built-in catalog id is in exactly one place: the GUI-only table, the
//! shell's own commands, the core's commands, its queries, or the golden list
//! of ids not moved yet.

use std::collections::BTreeSet;

use super::{CommandRegistryBuilder, CommandRoute, DuplicateCommand, GUI_ONLY};
use crate::app::command::built_in_commands;
use crate::app::state::commands::CORE_COMMANDS;
use crate::app::state::queries::CORE_QUERIES;
use crate::command::catalog::{all_command_ids, metadata_for_str};
use signex_commands::catalog::window_only::SHOWN_IN_A_WINDOW;

const NOT_MOVED: &str = include_str!("testdata/not_moved.golden.txt");

const MISMATCH_NOTE: &str = "\
a new command adds its line, a command registered by a context, by the shell or as GUI-only drops it: \
regenerate with `UPDATE_GOLDEN=1 cargo test -p signex-app every_built_in_command_is_in_one_place` \
and commit the file.";

#[test]
fn a_command_registered_twice_fails_the_construction() {
    let twice_in_a_table = CommandRegistryBuilder::new()
        .handlers([("undo", 1), ("redo", 2), ("undo", 3)])
        .build();
    assert_eq!(twice_in_a_table.err(), Some(DuplicateCommand("undo")));

    let window_and_handler = CommandRegistryBuilder::new()
        .gui_only(["open_net_classes"])
        .handlers([("open_net_classes", 1)])
        .build();
    assert_eq!(
        window_and_handler.err(),
        Some(DuplicateCommand("open_net_classes"))
    );

    let core_and_handler = CommandRegistryBuilder::new()
        .core(CORE_COMMANDS.iter().copied())
        .handlers([("bind_timing_lane", 1)])
        .build();
    assert_eq!(
        core_and_handler.err(),
        Some(DuplicateCommand("bind_timing_lane"))
    );

    let query_and_handler = CommandRegistryBuilder::new()
        .queries(CORE_QUERIES.iter().copied())
        .handlers([("describe", 1)])
        .build();
    assert_eq!(query_and_handler.err(), Some(DuplicateCommand("describe")));

    let shell_and_handler = CommandRegistryBuilder::new()
        .shell([("hide_layer", Some(1))])
        .handlers([("hide_layer", 2)])
        .build();
    assert_eq!(
        shell_and_handler.err(),
        Some(DuplicateCommand("hide_layer"))
    );
}

#[test]
fn every_built_in_command_is_in_one_place() {
    let commands = built_in_commands().expect("no built-in id is registered twice");
    let has_moved = |id: &str| {
        let route = commands.route(id);
        matches!(
            route,
            Some(
                CommandRoute::GuiOnly
                    | CommandRoute::Shell(_)
                    | CommandRoute::Core(_)
                    | CommandRoute::Query(_)
            )
        )
    };
    let mut live: Vec<&str> = all_command_ids().filter(|id| !has_moved(id)).collect();
    live.sort_unstable();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/app/state/command_registry/testdata/not_moved.golden.txt"
        );
        std::fs::write(path, live.join("\n") + "\n").expect("write golden");
        return;
    }
    let golden: Vec<&str> = NOT_MOVED.lines().collect();
    let (listed, found): (BTreeSet<_>, BTreeSet<_>) =
        (golden.iter().collect(), live.iter().collect());
    let missing: Vec<_> = found.difference(&listed).collect();
    let stale: Vec<_> = listed.difference(&found).collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "not listed: {missing:?}, listed but moved or gone: {stale:?}\n{MISMATCH_NOTE}"
    );
    assert_eq!(golden, live, "sorted, each id once\n{MISMATCH_NOTE}");
}

/// The GUI-only table names catalog rows a headless caller is refused, by the
/// table alone: the flag is gone.
#[test]
fn a_gui_only_entry_is_refused_headless_without_the_flag() {
    for id in GUI_ONLY.iter().copied().flatten().copied() {
        let row = metadata_for_str(id).unwrap_or_else(|| panic!("{id} is not in the catalog"));
        assert_eq!(
            row.window_only_refusal(),
            Some(format!("`{id}` only works in a window"))
        );
        assert!(!row.flags.gui_only, "{id}");
        assert!(row.operands.is_empty(), "{id} declares operands");
    }
}

/// A command that only changes what a window shows keeps its handler, which
/// an attached client runs.
#[test]
fn a_command_shown_in_a_window_keeps_its_handler() {
    let commands = built_in_commands().expect("no built-in id is registered twice");
    for id in SHOWN_IN_A_WINDOW.iter().copied().flatten().copied() {
        let route = commands.route(id);
        let runs = matches!(
            route,
            Some(CommandRoute::Handler(_) | CommandRoute::Shell(Some(_)) | CommandRoute::Core(_))
        );
        assert!(runs, "{id}");
    }
}
