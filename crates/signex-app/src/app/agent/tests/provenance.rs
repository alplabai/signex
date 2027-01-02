//! #3067: `query_provenance` lists the applied undo steps of a sheet or a
//! project with the command, operands and origin of each, and the objects it
//! added, changed and removed; undo and redo keep the list consistent.

use serde_json::{Value, json};

use super::{Input, WIRE_A, app_at_work, ask_raw_as, call, end_the_wire, path, uid};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandRequest, RequestOutcome, RequestSurface};
use crate::keymap::AppCommandId;

const GUI: RequestSurface = RequestSurface::Gui { window: None };

fn doc(file: &str) -> String {
    path(file).display().to_string()
}

/// The process the CLI's requests come from.
const CLI_PID: u32 = 4243;
/// The process another client's requests come from.
const BOT_PID: u32 = 4244;

/// A request line from the client `client`, sent by process `pid`. A process
/// keeps the name it gave first (#3301), so each client is its own process.
fn from_client(app: &mut Signex, pid: u32, client: &str, id: &str, args: Value) -> Value {
    let token = app.agent.token().expect("a token").as_str().to_string();
    let text = json!({"token": token, "id": id, "args": args, "client": client}).to_string();
    ask_raw_as(app, pid, Input::Line(text))
}

fn junction_at(app: &mut Signex, pid: u32, client: &str, at: [i32; 2]) {
    let revision = app.document_state.engines[&path("b.snxsch")].revision();
    let reply = from_client(
        app,
        pid,
        client,
        "apply_edits",
        json!({
            "document": doc("b.snxsch"),
            "expect_revision": revision.to_string(),
            "edits": [{"id": "place_junction", "args": {"at": at}}],
        }),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
}

fn gui(app: &mut Signex, name: &str) -> RequestOutcome {
    let command = AppCommandId::new(name).expect("a valid id");
    let request = CommandRequest::new(command, CommandArgs::none());
    app.run_command_request(GUI, app.window_subject(), request)
        .0
}

fn provenance(app: &mut Signex, document: &str, since: Option<u64>) -> Value {
    let mut args = json!({"document": document});
    if let Some(since) = since {
        args["since"] = json!(since.to_string());
    }
    let reply = call(app, "query_provenance", args);
    assert_eq!(reply["status"], "answered", "{reply}");
    reply["data"].clone()
}

/// `query_provenance` on `project`, run as a headless query is.
fn project_steps(app: &mut Signex, project: &str) -> Value {
    let operand = format!("document={project}");
    crate::app::command::queries::tests::answer(app, "query_provenance", &[&operand])
}

fn steps(answer: &Value) -> &Vec<Value> {
    answer["steps"].as_array().expect("a list of steps")
}

fn kinds(list: &Value) -> Vec<&str> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|object| object["kind"].as_str().unwrap())
        .collect()
}

/// The person deletes the selected wire, then a socket client that calls
/// itself the CLI and another client each place a junction: one step each.
fn three_origins() -> Signex {
    let mut app = app_at_work();
    app.interaction_state.current_tool = crate::app::Tool::Select;
    end_the_wire(&mut app);
    assert_eq!(gui(&mut app, "delete_selection"), RequestOutcome::ran());
    junction_at(&mut app, CLI_PID, "signex-cli", [20, 20]);
    junction_at(&mut app, BOT_PID, "bot", [30, 30]);
    app
}

#[test]
fn steps_from_each_origin_are_listed_with_their_objects() {
    let mut app = three_origins();
    let answer = provenance(&mut app, &doc("b.snxsch"), None);
    let steps = steps(&answer);
    assert_eq!(steps.len(), 3, "{answer}");

    assert_eq!(steps[0]["command"], "delete_selection");
    assert_eq!(steps[0]["origin"], "window");
    assert!(
        steps[0]["removed"]
            .as_array()
            .unwrap()
            .contains(&json!({"kind": "wire", "id": uid(WIRE_A).to_string()})),
        "{}",
        steps[0]
    );

    assert_eq!(steps[1]["command"], "apply_edits");
    // #3685: the socket is the transport, whatever name the client gives.
    assert_eq!(steps[1]["origin"], "socket");
    assert!(
        kinds(&steps[1]["added"]).contains(&"junction"),
        "{}",
        steps[1]
    );
    assert!(
        steps[1]["operands"]["edits"]
            .as_str()
            .unwrap()
            .contains("place_junction")
    );

    assert_eq!(steps[2]["origin"], "socket");
    assert!(kinds(&steps[2]["added"]).contains(&"junction"));
    let now = app.document_state.engines[&path("b.snxsch")].revision();
    assert_eq!(answer["revision"], now);
    assert_eq!(
        steps[2]["revision"], now,
        "the last step left the sheet now"
    );
}

/// #3894: two socket clients share the origin `socket`; each step names the
/// client that made it, and the person's step names none.
#[test]
fn each_step_names_the_client_that_made_it() {
    let mut app = three_origins();
    let answer = provenance(&mut app, &doc("b.snxsch"), None);
    let steps = steps(&answer);
    assert_eq!(steps.len(), 3, "{answer}");
    assert_eq!(steps[0]["client"], Value::Null, "the person's step");
    assert_eq!(steps[1]["client"], "signex-cli");
    assert_eq!(steps[2]["client"], "bot");
    assert_eq!(steps[1]["origin"], steps[2]["origin"]);
}

/// ADR-0008 D7: the person's Allow is not journaled, so the rule a request
/// went on by is on its step, whatever its origin; a step no request made
/// (typing in a cell) has none.
#[test]
fn each_step_names_the_rule_its_request_went_on_by() {
    let mut app = three_origins();
    let engine = app
        .document_state
        .engines
        .get_mut(&path("b.snxsch"))
        .unwrap();
    let typed = signex_engine::Command::SetSymbolField {
        symbol_id: uid(7),
        key: "MPN".into(),
        value: "a".into(),
    };
    assert!(engine.execute(typed).unwrap().changed);

    let answer = provenance(&mut app, &doc("b.snxsch"), None);
    let rules: Vec<Value> = (steps(&answer).iter())
        .map(|step| step["rule"].clone())
        .collect();
    let holds = json!("ceiling-holds");
    assert_eq!(
        rules,
        [holds.clone(), holds.clone(), holds, Value::Null],
        "{answer}"
    );
}

#[test]
fn since_a_revision_lists_the_later_steps_only() {
    let mut app = three_origins();
    let all = provenance(&mut app, &doc("b.snxsch"), None);
    let first = steps(&all)[0]["revision"].as_u64().unwrap();
    let later = provenance(&mut app, &doc("b.snxsch"), Some(first));
    assert_eq!(steps(&later)[..], steps(&all)[1..]);
    let now = all["revision"].as_u64().unwrap();
    assert!(steps(&provenance(&mut app, &doc("b.snxsch"), Some(now))).is_empty());
}

#[test]
fn undo_and_redo_keep_the_list_consistent() {
    let mut app = three_origins();
    let before = provenance(&mut app, &doc("b.snxsch"), None);

    assert_eq!(gui(&mut app, "undo"), RequestOutcome::ran());
    let undone = provenance(&mut app, &doc("b.snxsch"), None);
    assert_eq!(
        steps(&undone)[..],
        steps(&before)[..2],
        "the undone step left"
    );

    assert_eq!(gui(&mut app, "redo"), RequestOutcome::ran());
    let redone = provenance(&mut app, &doc("b.snxsch"), None);
    let (was, is) = (&steps(&before)[2], &steps(&redone)[2]);
    assert_eq!(steps(&redone).len(), 3);
    for key in [
        "command", "operands", "origin", "added", "changed", "removed",
    ] {
        assert_eq!(is[key], was[key], "{key} kept through undo and redo");
    }
    assert_eq!(is["revision"], redone["revision"], "applied again now");
    assert_eq!(steps(&redone)[0], steps(&before)[0]);
}

#[test]
fn a_project_settings_step_carries_its_provenance_through_undo_and_redo() {
    let mut app = app_at_work();
    // The socket names a project by one of its sheets; the query reads the
    // project file itself, as a headless run does.
    let project = doc("P.snxprj");
    let reply = from_client(
        &mut app,
        BOT_PID,
        "bot",
        "project_add_variant",
        json!({"document": doc("b.snxsch"), "name": "Lite"}),
    );
    assert!(
        matches!(reply["status"].as_str(), Some("ran" | "answered")),
        "{reply}"
    );
    let answer = project_steps(&mut app, &project);
    let listed = steps(&answer);
    assert_eq!(listed.len(), 1, "{answer}");
    assert_eq!(listed[0]["command"], "project_add_variant");
    assert_eq!(listed[0]["origin"], "socket");
    assert_eq!(listed[0]["operands"]["name"], "Lite");
    assert_eq!(
        listed[0]["changed"],
        json!([{"kind": "setting", "id": "sections"}])
    );

    let id = app.document_state.projects[0].id;
    let docs = &mut app.document_state;
    let history = docs.general_history.get_mut(&id).expect("a history");
    assert!(history.undo(&mut docs.projects[0].data));
    assert!(steps(&project_steps(&mut app, &project)).is_empty());

    let docs = &mut app.document_state;
    let history = docs.general_history.get_mut(&id).expect("a history");
    assert!(history.redo(&mut docs.projects[0].data));
    let again = project_steps(&mut app, &project);
    assert_eq!(steps(&again)[0]["command"], "project_add_variant");
    assert_eq!(steps(&again)[0]["origin"], "socket");
    assert_eq!(steps(&again)[0]["revision"], again["revision"]);
}

#[test]
fn a_since_that_is_not_a_revision_is_refused() {
    let mut app = app_at_work();
    let reply = call(
        &mut app,
        "query_provenance",
        json!({"document": doc("a.snxsch"), "since": "x"}),
    );
    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(
        reply["reason"]
            .as_str()
            .unwrap()
            .contains("`since` is a revision number"),
        "{reply}"
    );
}

#[test]
fn each_surface_has_its_origin() {
    use signex_engine::StepOrigin;
    let app = app_at_work();
    assert_eq!(app.request_source(GUI), ((None, None), StepOrigin::Window));
    assert_eq!(
        app.request_source(RequestSurface::Headless),
        ((Some(std::process::id()), None), StepOrigin::Cli)
    );
    let agent = |client: Option<&str>| crate::app::core::origin::Origin::Agent {
        pid: Some(1),
        client: client.map(str::to_string),
    };
    // #3685: a socket client's own name never makes it the CLI.
    assert_eq!(
        app.step_origin_of(&agent(Some("signex-cli"))),
        StepOrigin::Socket
    );
    assert_eq!(app.step_origin_of(&agent(Some("bot"))), StepOrigin::Socket);
    assert_eq!(app.step_origin_of(&agent(None)), StepOrigin::Socket);
    assert_eq!(
        app.step_origin_of(&crate::app::core::origin::Origin::Person),
        StepOrigin::Window
    );
}

/// #3685: a headless run's agent is the CLI by its transport, whatever name
/// the run or a request goes under; the person is still the window.
#[test]
fn a_headless_runs_agent_is_the_cli_whatever_its_name() {
    use crate::app::core::origin::Origin;
    use signex_engine::StepOrigin;
    let mut app = app_at_work();
    app.configure_headless(Default::default());
    app.agent.run_client = Some("bringup-script".to_string());
    let agent = |client: Option<&str>| Origin::Agent {
        pid: Some(std::process::id()),
        client: client.map(str::to_string),
    };
    assert_eq!(app.step_origin_of(&agent(None)), StepOrigin::Cli);
    assert_eq!(app.step_origin_of(&agent(Some("bot"))), StepOrigin::Cli);
    assert_eq!(app.step_origin_of(&Origin::Person), StepOrigin::Window);
}

/// #3685: a headless run's step is listed with the origin `cli` through
/// `query_provenance`, by its transport (the socket steps above are not).
#[test]
fn a_headless_runs_step_is_listed_as_the_cli() {
    use crate::app::command::CommandOutcome;
    use crate::app::core::origin::Origin;
    let mut app = app_at_work();
    app.configure_headless(Default::default());
    let id = AppCommandId::new("apply_edits").expect("a valid id");
    let revision = app.document_state.engines[&path("b.snxsch")].revision();
    let operands = [
        format!("document={}", doc("b.snxsch")),
        format!("expect_revision={revision}"),
        r#"edits=[{"id":"place_junction","args":{"at":[20,20]}}]"#.to_string(),
    ];
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &refs).expect("operands");
    let run = Origin::agent(Some(std::process::id()));
    let (outcome, _task) = app.with_origin(run, |app| {
        app.stamped_by_origin(&id, &args, |app| {
            app.run_headless_command_in_test(&id, args.clone())
        })
    });
    assert!(
        !matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );

    let answer = project_steps(&mut app, &doc("b.snxsch"));
    let steps = steps(&answer);
    let last = steps.last().expect("the run's step");
    assert_eq!(last["command"], "apply_edits", "{answer}");
    assert_eq!(last["origin"], "cli", "{answer}");
    assert!(kinds(&last["added"]).contains(&"junction"), "{last}");
}

/// The socket reads a project's provenance by naming the project file; it
/// still may not edit the project file named that way.
#[test]
fn the_socket_reads_a_projects_provenance_by_its_project_file() {
    let mut app = app_at_work();
    let reply = from_client(
        &mut app,
        BOT_PID,
        "bot",
        "project_add_variant",
        json!({"document": doc("b.snxsch"), "name": "Lite"}),
    );
    assert!(
        matches!(reply["status"].as_str(), Some("ran" | "answered")),
        "{reply}"
    );
    let answer = provenance(&mut app, &doc("P.snxprj"), None);
    let listed = steps(&answer);
    assert_eq!(listed.len(), 1, "{answer}");
    assert_eq!(listed[0]["history"], "general");
    assert_eq!(listed[0]["command"], "project_add_variant");
    assert_eq!(listed[0]["origin"], "socket");

    let edit = call(
        &mut app,
        "project_add_variant",
        json!({"document": doc("P.snxprj"), "name": "Full"}),
    );
    assert_eq!(edit["status"], "refused", "{edit}");
}

/// Every request of a command client ends the person's open typing run
/// (`docs/PROVENANCE.md`), a query too: it adds no step, and what is typed
/// after it is a step of its own.
#[test]
fn a_clients_query_adds_no_step_and_ends_the_persons_typing_run() {
    let mut app = app_at_work();
    let sheet = path("b.snxsch");
    let type_value = |app: &mut Signex, value: &str| {
        let engine = app.document_state.engines.get_mut(&sheet).unwrap();
        let command = signex_engine::Command::SetSymbolField {
            symbol_id: uid(7),
            key: "MPN".into(),
            value: value.into(),
        };
        assert!(engine.execute(command).unwrap().changed);
    };
    type_value(&mut app, "a");
    let asked = provenance(&mut app, &doc("b.snxsch"), None);
    assert_eq!(steps(&asked).len(), 1, "{asked}");
    type_value(&mut app, "ab");

    let typed = provenance(&mut app, &doc("b.snxsch"), None);
    assert_eq!(steps(&typed).len(), 2, "{typed}");
    assert_eq!(steps(&typed)[0], steps(&asked)[0]);
}

/// A socket request never joins the person's typing run in a cell, nor the
/// person's next keystroke the request's step: three steps, each stamped as
/// its own.
#[test]
fn a_socket_request_and_a_typing_run_never_share_a_step() {
    use signex_engine::{Command, StepOrigin, StepProvenance};
    let mut app = app_at_work();
    let sheet = path("b.snxsch");
    // U3, a symbol of the fixture sheet.
    let type_value = |app: &mut Signex, value: &str| {
        let engine = app.document_state.engines.get_mut(&sheet).unwrap();
        let command = Command::SetSymbolField {
            symbol_id: uid(7),
            key: "MPN".into(),
            value: value.into(),
        };
        assert!(engine.execute(command).unwrap().changed);
    };
    type_value(&mut app, "a");
    let bot = std::sync::Arc::new(StepProvenance {
        command: "apply_edits".into(),
        operands: Vec::new(),
        origin: StepOrigin::Socket,
        client: None,
        rule: "ceiling-holds",
    });
    app.stamped(&bot, |app| type_value(app, "ab"));
    type_value(&mut app, "abc");

    let answer = provenance(&mut app, &doc("b.snxsch"), None);
    let origins: Vec<_> = steps(&answer)
        .iter()
        .map(|step| (step["command"].clone(), step["origin"].clone()))
        .collect();
    assert_eq!(
        origins,
        [
            (Value::Null, json!("window")),
            (json!("apply_edits"), json!("socket")),
            (Value::Null, json!("window")),
        ],
        "{answer}"
    );
}

/// #4132: the step of an `apply_edits` call lists the call's edits as its
/// sub-steps, and each object it touched names the edit that touched it.
#[test]
fn a_groups_sub_steps_are_listed_and_each_object_names_its_step() {
    let mut app = app_at_work();
    end_the_wire(&mut app);
    let revision = app.document_state.engines[&path("b.snxsch")].revision();
    let reply = call(
        &mut app,
        "apply_edits",
        json!({
            "document": doc("b.snxsch"),
            "expect_revision": revision.to_string(),
            "edits": [
                {"id": "place_junction", "args": {"at": [20, 20]}},
                {"id": "place_junction", "args": {"at": [30, 30]}}
            ]
        }),
    );
    assert_eq!(reply["status"], "answered", "{reply}");
    let answered = reply["data"]["edit_steps"].as_array().expect("edit_steps");
    let answer = provenance(&mut app, &doc("b.snxsch"), Some(revision));
    let step = (steps(&answer).iter())
        .find(|step| step["command"] == "apply_edits")
        .expect("the call's step");
    assert_eq!(step["group"], reply["data"]["group"], "{step}");
    let subs = step["sub_steps"].as_array().expect("its sub-steps");
    assert_eq!(subs.len(), 2, "{step}");
    for (sub, edit) in subs.iter().zip(answered) {
        assert_eq!(sub["step_id"], edit["step_id"]);
        assert_eq!(sub["command"], "place_junction");
        assert_eq!(sub["added"], edit["added"], "{step}");
    }
    for object in step["added"].as_array().expect("added") {
        let id = &object["id"];
        let by = (subs.iter())
            .find(|sub| sub["added"].as_array().is_some_and(|ids| ids.contains(id)))
            .expect("an edit added it");
        assert_eq!(object["step_id"], by["step_id"], "{object}");
    }
}
