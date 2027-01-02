//! ADR-0006, "Contexts register": a duplicate registration fails, and each
//! built-in catalog id is in exactly one place: the GUI-only table, the
//! shell's own commands, the core's commands, its queries, or the golden list
//! of ids not moved yet.

use std::collections::BTreeSet;

use super::{
    CommandRegistryBuilder, CommandRoute, DuplicateCommand, GUI_ONLY, QueryRoute, ShellQuery,
};
use crate::app::command::built_in_commands;
use crate::app::state::commands::CORE_COMMANDS;
use crate::app::state::queries::{CORE_QUERIES, CORE_REPORTS};
use crate::app::state::reads::READING_QUERIES;
use crate::command::catalog::{
    CommandMetadata, all_command_ids, all_metadata, built_in_catalog, metadata_for_str,
};
use signex_commands::catalog::window_only::SHOWN_IN_A_WINDOW;

const NOT_MOVED: &str = include_str!("testdata/not_moved.golden.txt");

const MISMATCH_NOTE: &str = "\
a new command adds its line, a command registered by a context, by the shell or as GUI-only drops it: \
regenerate with `UPDATE_GOLDEN=1 cargo test -p signex-app every_built_in_command_is_in_one_place` \
and commit the file.";

/// A builder whose handlers are numbers.
type Builder = CommandRegistryBuilder<i32, i32>;

/// An empty builder over the built-in rows.
fn builder() -> Builder {
    Builder::new(built_in_catalog())
}

const fn shell_query(answer: i32, is_check: bool) -> ShellQuery<i32> {
    ShellQuery {
        answer,
        is_check,
        reads: None,
    }
}

/// What is a query, and what a check, is said by the route alone.
#[test]
fn an_id_is_a_query_exactly_when_its_route_is_one() {
    let commands = builder()
        .queries(CORE_QUERIES.iter().copied())
        .reports(CORE_REPORTS.iter().copied())
        .shell_queries([
            ("ask_the_shell", shell_query(1, false)),
            ("check_the_shell", shell_query(2, true)),
        ])
        .handlers([("undo", 3)])
        .build()
        .expect("each id once");
    for id in ["describe", "ask_the_shell", "check_the_shell"] {
        assert!(commands.is_query(id), "{id}");
        assert_eq!(commands.is_check(id), id == "check_the_shell", "{id}");
    }
    for id in ["board_report_bom", "undo", "not_registered"] {
        assert!(!commands.is_query(id) && !commands.is_check(id), "{id}");
    }
    assert!(commands.core_read("describe").is_some());
    assert!(commands.core_read("board_report_bom").is_some());
    assert!(commands.core_read("ask_the_shell").is_none());
}

/// The app's registry answers a row for every built-in id, routed or not, and
/// it is the row of the built-in table.
#[test]
fn the_app_s_registry_has_the_built_in_rows() {
    let commands = built_in_commands().expect("no built-in id is registered twice");
    assert!(commands.catalog().rows().eq(all_metadata()));
    for id in all_command_ids().chain(["not_a_command"]) {
        assert_eq!(commands.row(id), metadata_for_str(id), "{id}");
    }
}

/// Admission decides by the row, so nothing the app runs is without one.
#[test]
fn every_route_of_the_app_has_a_catalog_row() {
    let commands = built_in_commands().expect("no built-in id is registered twice");
    let rowless: Vec<_> = (commands.routes.keys())
        .filter(|id| commands.row(id).is_none())
        .collect();
    assert!(rowless.is_empty(), "{rowless:?}");
}

/// What comes from outside brings its row, which follows the built-in ones; a
/// row the catalog has already, or that comes twice, fails the construction.
#[test]
fn a_command_from_outside_is_registered_with_its_row() {
    static OUTSIDE: CommandMetadata = CommandMetadata {
        id: "ext.sample.say_hello",
        ..CommandMetadata::DEFAULT
    };
    static ASKED: CommandMetadata = CommandMetadata {
        id: "ext.sample.ask",
        ..CommandMetadata::DEFAULT
    };
    static UNDO: CommandMetadata = CommandMetadata {
        id: "undo",
        ..CommandMetadata::DEFAULT
    };
    type WithOutside = CommandRegistryBuilder<i32, i32, i32, i32>;
    let empty = || WithOutside::new(built_in_catalog());

    let commands = (empty().outside_command(&OUTSIDE, 1))
        .outside_query(&ASKED, 2)
        .build()
        .expect("each id once");
    let expected = all_metadata().chain([&OUTSIDE, &ASKED]);
    assert!(commands.catalog().rows().eq(expected));
    assert_eq!(commands.routes.len(), 2);
    assert!(commands.routes.keys().all(|id| commands.row(id).is_some()));
    assert_eq!(commands.outside_command(OUTSIDE.id), Some(&1));
    assert!(!commands.is_query(OUTSIDE.id));
    assert!(matches!(
        commands.query(ASKED.id),
        Some(QueryRoute::Outside(2))
    ));
    assert!(!commands.is_check(ASKED.id));
    assert_eq!(commands.outside_command(ASKED.id), None);

    let built_in = empty().outside_command(&UNDO, 1).build();
    assert_eq!(built_in.err(), Some(DuplicateCommand("undo")));
    let command_and_query = (empty().outside_command(&ASKED, 1)).outside_query(&ASKED, 2);
    assert_eq!(
        command_and_query.build().err(),
        Some(DuplicateCommand(ASKED.id))
    );
}

#[test]
fn a_command_registered_twice_fails_the_construction() {
    let twice_in_a_table = builder()
        .handlers([("undo", 1), ("redo", 2), ("undo", 3)])
        .build();
    assert_eq!(twice_in_a_table.err(), Some(DuplicateCommand("undo")));

    let window_and_handler = builder()
        .gui_only(["open_net_classes"])
        .handlers([("open_net_classes", 1)])
        .build();
    assert_eq!(
        window_and_handler.err(),
        Some(DuplicateCommand("open_net_classes"))
    );

    let core_and_handler = builder()
        .core(CORE_COMMANDS.iter().copied())
        .handlers([("bind_timing_lane", 1)])
        .build();
    assert_eq!(
        core_and_handler.err(),
        Some(DuplicateCommand("bind_timing_lane"))
    );

    let query_and_handler = builder()
        .queries(CORE_QUERIES.iter().copied())
        .handlers([("describe", 1)])
        .build();
    assert_eq!(query_and_handler.err(), Some(DuplicateCommand("describe")));

    let in_the_core_and_the_shell = builder()
        .queries(CORE_QUERIES.iter().copied())
        .shell_queries([("describe", shell_query(1, false))])
        .build();
    assert_eq!(
        in_the_core_and_the_shell.err(),
        Some(DuplicateCommand("describe"))
    );

    let reading_and_the_shell = builder()
        .reading_queries(READING_QUERIES.iter().copied())
        .shell_queries([("list_diff_pairs", shell_query(1, false))])
        .build();
    assert_eq!(
        reading_and_the_shell.err(),
        Some(DuplicateCommand("list_diff_pairs"))
    );

    let shell_and_handler = builder()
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
                    | CommandRoute::Query(
                        QueryRoute::Core(_) | QueryRoute::Reads(_) | QueryRoute::Counts(_)
                    )
                    | CommandRoute::Report(_)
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
