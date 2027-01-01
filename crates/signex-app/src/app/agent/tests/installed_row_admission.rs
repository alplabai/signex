//! Admission (ADR-0008 D7) decides on a command or query only the app's own
//! registry holds by its installed row: its capability, and the network rule.
//! An id with no row is denied, never let through. The person's grant of
//! `network-read` on the socket is in `network_grant.rs`.

use serde_json::json;
use signex_commands::admission::{Decision, RuleId};
use signex_commands::capability::Capability;

use super::admission_journal::fixture;
use super::admission_paths::member_may;
use crate::app::Signex;
use crate::app::command::{
    CommandArgs, CommandRequest, RefusalCause, RequestOutcome, RequestSurface, with_built_in_routes,
};
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::queries::{CoreQuery, QueryAnswer};
use crate::command::catalog::{CommandFlags, CommandMetadata, InstalledCatalog, all_metadata};
use crate::extension::registry_tests;
use crate::keymap::AppCommandId;

static EDIT: CommandMetadata = CommandMetadata {
    id: "edit_from_outside",
    category: "edit",
    flags: CommandFlags::MUTATES,
    ..CommandMetadata::DEFAULT
};
static ASK: CommandMetadata = CommandMetadata {
    id: "ask_from_outside",
    category: "query",
    capability: Some(Capability::Read),
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};
static FETCH: CommandMetadata = CommandMetadata {
    id: "fetch_from_outside",
    category: "query",
    flags: CommandFlags::RUNS_HEADLESS,
    needs_network: true,
    ..CommandMetadata::DEFAULT
};
/// A query whose row names no capability and that nothing classes.
static UNCLASSED: CommandMetadata = CommandMetadata {
    id: "unclassed_from_outside",
    category: "query",
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};
/// An extension's row that names no capability is a read.
static EXTENSION_ASK: CommandMetadata = CommandMetadata {
    id: "ext.sample.ask",
    category: "query",
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};
static EXTENSION_FETCH: CommandMetadata = CommandMetadata {
    id: "ext.sample.fetch",
    category: "query",
    flags: CommandFlags::RUNS_HEADLESS,
    needs_network: true,
    ..CommandMetadata::DEFAULT
};

fn answers(_: &DocumentState, _: &CallContext<()>, _: &OperandValues) -> QueryAnswer {
    Ok(json!({ "answered": true }).into())
}

/// Give `app` the built-in commands and the six rows above, the queries with
/// a route.
pub(super) fn install(app: &mut Signex) {
    let queries = [&ASK, &FETCH, &UNCLASSED, &EXTENSION_ASK, &EXTENSION_FETCH];
    let rows = all_metadata().chain([&EDIT]).chain(queries);
    let catalog = InstalledCatalog::new(rows).expect("each id once");
    app.commands = with_built_in_routes(catalog)
        .queries(queries.map(|row| (row.id, CoreQuery::new(answers))))
        .build()
        .expect("each id once");
}

fn id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a valid id")
}

/// Admission's decision on `name`, the same for the person and an agent.
fn decided(app: &Signex, name: &str) -> Decision {
    let person = app.row_decision(&id(name), &app.window_subject());
    let agent = app.row_decision(&id(name), &app.agent_subject());
    assert_eq!(person, agent, "{name}");
    person
}

#[test]
fn an_installed_row_is_admitted_by_the_capability_it_needs() {
    let mut f = fixture();
    let unknown = Decision::deny(RuleId::NoCatalogRow);
    member_may(&mut f.app, &Capability::ALL, true);
    assert_eq!(decided(&f.app, ASK.id), unknown, "not installed yet");

    install(&mut f.app);
    for (row, needed) in [
        (&EDIT, Capability::Edit),
        (&ASK, Capability::Read),
        (&FETCH, Capability::NetworkRead),
        (&EXTENSION_ASK, Capability::Read),
        (&EXTENSION_FETCH, Capability::NetworkRead),
    ] {
        member_may(&mut f.app, &[needed], true);
        let allowed = Decision::allow(RuleId::CeilingHolds);
        assert_eq!(decided(&f.app, row.id), allowed, "{}", row.id);
        let others: Vec<_> = (Capability::ALL.into_iter())
            .filter(|capability| *capability != needed)
            .collect();
        member_may(&mut f.app, &others, true);
        let outside = Decision::deny(RuleId::OutsideCeiling);
        assert_eq!(decided(&f.app, row.id), outside, "{}", row.id);
    }
    member_may(&mut f.app, &Capability::ALL, true);
    let unclassified = Decision::deny(RuleId::UnclassifiedRow);
    assert_eq!(decided(&f.app, UNCLASSED.id), unclassified);
    assert_eq!(decided(&f.app, "ask_from_outsde"), unknown);
}

/// The request path asks that decision: a query is answered to a client that
/// may read, and a run outside the ceiling is refused from every surface.
#[test]
fn a_request_for_an_installed_row_meets_admission() {
    let mut f = fixture();
    install(&mut f.app);
    member_may(&mut f.app, &[Capability::Read], true);
    let answered = f.ask(ASK.id, json!({}));
    assert_eq!(answered["status"], "answered", "{answered}");
    assert_eq!(answered["data"], json!({ "answered": true }));

    let window = RequestSurface::Gui { window: None };
    for (surface, subject, row) in [
        (window, f.app.window_subject(), &EDIT),
        (RequestSurface::Headless, f.app.agent_subject(), &EDIT),
        (RequestSurface::Headless, f.app.agent_subject(), &FETCH),
    ] {
        let request = CommandRequest::new(id(row.id), CommandArgs::none());
        let (outcome, _task) = f.app.run_command_request(surface, subject, request);
        let RequestOutcome::Refused { cause, .. } = &outcome else {
            panic!("{} is not refused: {outcome:?}", row.id);
        };
        let outside = RefusalCause::Denied(RuleId::OutsideCeiling);
        assert_eq!(*cause, outside, "{}", row.id);
    }

    member_may(&mut f.app, &[Capability::Edit], true);
    let refused = f.ask(ASK.id, json!({}));
    assert_eq!(refused["status"], "refused", "{refused}");
    let reason = refused["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("outside-ceiling"), "{refused}");
    assert!(refused["data"].is_null(), "{refused}");
}

/// What an extension really installs, commands and queries, is admitted by the
/// row it came with: each is a read, so it runs for who may read, and nobody
/// else.
#[test]
fn what_an_extension_installs_meets_admission_by_its_own_row() {
    let mut f = fixture();
    let ids = registry_tests::ROWS.map(|row| row.id);
    member_may(&mut f.app, &Capability::ALL, true);
    for name in ids {
        let unknown = Decision::deny(RuleId::NoCatalogRow);
        assert_eq!(
            decided(&f.app, name),
            unknown,
            "{name} is not installed yet"
        );
    }
    f.app.install_extensions(registry_tests::host());

    member_may(&mut f.app, &[Capability::Read], true);
    for name in ids {
        let allowed = Decision::allow(RuleId::CeilingHolds);
        assert_eq!(decided(&f.app, name), allowed, "{name}");
    }
    let window = RequestSurface::Gui { window: None };
    let person = f.app.window_subject();
    let request = CommandRequest::new(id("ext.sample.say_hello"), CommandArgs::none());
    let (outcome, _task) = f.app.run_command_request(window, person, request);
    assert_eq!(outcome, RequestOutcome::ran());

    let others: Vec<_> = (Capability::ALL.into_iter())
        .filter(|capability| *capability != Capability::Read)
        .collect();
    member_may(&mut f.app, &others, true);
    let agent = f.app.agent_subject();
    let person = f.app.window_subject();
    let headless = RequestSurface::Headless;
    for (surface, subject, name) in [
        (window, person, "ext.sample.say_hello"),
        (headless, agent.clone(), "ext.sample.say_hello"),
        (headless, agent, "ext.sample.count"),
    ] {
        let request = CommandRequest::new(id(name), CommandArgs::none());
        let (outcome, _task) = f.app.run_command_request(surface, subject, request);
        let RequestOutcome::Refused { cause, .. } = &outcome else {
            panic!("{name} is not refused: {outcome:?}");
        };
        let outside = RefusalCause::Denied(RuleId::OutsideCeiling);
        assert_eq!(*cause, outside, "{name}");
    }
}

/// An installed `ext.` query stays closed to the socket, whatever the member
/// may do.
#[test]
fn an_installed_extension_query_is_not_open_to_the_socket() {
    let mut f = fixture();
    install(&mut f.app);
    member_may(&mut f.app, &Capability::ALL, true);
    for row in [&EXTENSION_ASK, &EXTENSION_FETCH] {
        let reply = f.ask(row.id, json!({}));
        assert_eq!(reply["status"], "refused", "{reply}");
        let reason = reply["reason"].as_str().unwrap_or_default();
        assert!(
            reason.contains("extension commands are not open"),
            "{reply}"
        );
    }
}
