//! #3686: `network-read` on the agent channel is the person's grant on the
//! named document's project, read from `prefs.json` `agent_network_read`;
//! the request's own grants only narrow it. No catalog command on the
//! channel reaches the network yet, so the handler's check is driven with a
//! network row of its own; nothing reaches the network.

use serde_json::json;

use super::{app_at_work, path};
use crate::app::agent::AgentState;
use crate::app::agent::handler::agent_network_refusal;
use crate::command::catalog::{CommandFlags, CommandMetadata, NETWORK_READ_GRANT};

fn network_query() -> CommandMetadata {
    CommandMetadata {
        id: "network_query",
        category: "library",
        flags: CommandFlags::RUNS_HEADLESS,
        needs_network: true,
        ..CommandMetadata::DEFAULT
    }
}

fn names_sheet_a() -> Vec<(String, String)> {
    vec![(
        "document".to_string(),
        path("a.snxsch").display().to_string(),
    )]
}

/// The boot path reads the person's grant from the prefs, beside the modes;
/// a prefs file without the key grants nothing.
#[test]
fn the_persons_network_read_grant_is_read_from_the_prefs() {
    let project = path("P.snxprj");
    let prefs = json!({ "agent_network_read": [project.display().to_string()] });
    let state = AgentState::with_person_grants(Some(&prefs));
    assert!(state.permission.grants_network_read(&project));
    assert!(!state.permission.grants_network_read(&path("Other.snxprj")));
    let bare = AgentState::with_person_grants(Some(&json!({})));
    assert!(!bare.permission.grants_network_read(&project));
    assert!(
        !AgentState::with_person_grants(None)
            .permission
            .grants_network_read(&project)
    );
}

/// The handler's check reads the grant of the project the request names:
/// refused while the person has not granted it, whatever the client claims;
/// once granted, it runs only when the client claims it too.
#[test]
fn the_handler_reads_the_persons_grant_on_the_named_project() {
    let mut app = app_at_work();
    let query = network_query();
    let operands = names_sheet_a();
    let claimed = [NETWORK_READ_GRANT.to_string()];

    let why = agent_network_refusal(&app, &query, &operands, &claimed)
        .expect("refused without the person's grant");
    assert!(why.contains("the person has not granted"), "{why}");

    app.agent.permission.network_read.insert(path("P.snxprj"));
    assert_eq!(
        agent_network_refusal(&app, &query, &operands, &claimed),
        None
    );
    let why = agent_network_refusal(&app, &query, &operands, &["read".into()])
        .expect("the client narrowed it");
    assert!(
        why.contains("the rights the request claims must name"),
        "{why}"
    );

    // A grant on another project does not reach this one.
    app.agent.permission.network_read.clear();
    app.agent
        .permission
        .network_read
        .insert(path("Other.snxprj"));
    assert!(agent_network_refusal(&app, &query, &operands, &claimed).is_some());
}
