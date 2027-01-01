//! #3686: `network-read` on the agent channel is the person's grant on the
//! named document's project, read from `prefs.json` `agent_network_read`;
//! the request's own grants only narrow it. No catalog command on the
//! channel reaches the network yet, so the handler's check is driven with a
//! network row of its own; nothing reaches the network.

use serde_json::json;

use super::{app_at_work, call, path};
use crate::app::agent::AgentState;
use crate::app::agent::handler::agent_network_refusal;
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::command_registry::CommandRegistryBuilder;
use crate::app::state::queries::{CoreQuery, QueryAnswer};
use crate::command::catalog::{
    CommandFlags, CommandMetadata, InstalledCatalog, NETWORK_READ_GRANT, all_metadata,
};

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

fn answers(_: &DocumentState, _: &CallContext<()>, _: &OperandValues) -> QueryAnswer {
    Ok(json!({}).into())
}

/// A request for a query only the app's own registry holds meets the check by
/// what its installed row says of the network.
#[test]
fn a_request_for_an_installed_network_query_needs_the_persons_grant() {
    static ROW: CommandMetadata = CommandMetadata {
        id: "network_query",
        category: "library",
        flags: CommandFlags::RUNS_HEADLESS,
        needs_network: true,
        ..CommandMetadata::DEFAULT
    };
    let mut app = app_at_work();
    let catalog = InstalledCatalog::new(all_metadata().chain([&ROW])).expect("each id once");
    app.commands = CommandRegistryBuilder::new(catalog)
        .queries([(ROW.id, CoreQuery::new(answers))])
        .build()
        .expect("one id");
    let reply = call(&mut app, ROW.id, json!({}));
    assert_eq!(reply["status"], "refused", "{reply}");
    let why = reply["reason"].as_str().expect("a reason");
    assert!(why.contains("the person has not granted"), "{why}");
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
