//! #3848: a board made by Add PCB from the project setup, still unsaved,
//! takes every board tool: each tool's clicks add its item, on a board of
//! every setup profile.

use signex_types::project::SetupProfile;

use super::tests::{click, escape, live, run};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex, UpdatePcbMsg};

/// A project, and a board added to it from `profile`'s setup as Add PCB
/// adds it once the path check found no file there.
fn app_with_new_board(
    dir: &std::path::Path,
    profile: SetupProfile,
) -> (Signex, std::path::PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let project = app.document_state.projects[0].id;
    let path = dir.join("ProjectA.snxpcb");
    let _ = app.update(Message::UpdatePcb(UpdatePcbMsg::NewPcbPathChecked {
        project,
        path: path.clone(),
        exists: Ok(false),
        rules: Some(profile.pcb(profile.default_layers())),
        fab: profile.fab_template(),
        setup_summary: None,
    }));
    assert_eq!(
        app.active_tab_path().as_deref(),
        Some(path.as_path()),
        "{profile:?}: the board's tab is active"
    );
    (app, path)
}

/// Each tool and the clicks that place one of its items, in board mm.
const TOOLS: [(&str, &[(f64, f64)]); 6] = [
    ("place_board_via", &[(10.0, 10.0)]),
    ("place_board_track", &[(10.0, 10.0), (15.0, 10.0)]),
    ("place_board_line", &[(10.0, 12.0), (15.0, 12.0)]),
    ("place_board_pad", &[(20.0, 20.0)]),
    ("place_board_string", &[(20.0, 25.0)]),
    ("place_board_fill", &[(30.0, 30.0), (35.0, 35.0)]),
];

#[test]
fn each_board_tool_places_on_a_new_board_added_from_the_setup() {
    for profile in SetupProfile::TIERS {
        for (command, clicks) in TOOLS {
            let dir = tempfile::tempdir().unwrap();
            let (mut app, path) = app_with_new_board(dir.path(), profile);
            let before = live(&app, &path);
            run(&mut app, command);
            for &(x, y) in clicks {
                click(&mut app, x, y);
            }
            let status = app.board_tool_status().unwrap_or_default();
            escape(&mut app);
            assert_ne!(
                live(&app, &path),
                before,
                "{profile:?} {command}: nothing placed; status: {status}"
            );
        }
    }
}
