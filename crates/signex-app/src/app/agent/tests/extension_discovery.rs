//! A client of the agent socket cannot find out that an extension is
//! installed (`docs/DECISIONS.md`, 2026-12-31): each request below gets one
//! answer with the extension's rows and without them. A read that is no
//! client's, such as the person's headless run, is told of an installed
//! command.

use serde_json::{Value, json};

use super::admission_journal::{Fixture, fixture};
use super::installed_row_admission::install;
use crate::app::command::CommandOutcome;
use crate::extension::{ExtensionHost, registry_tests};
use crate::keymap::AppCommandId;

/// The id of the extension query [`install`] adds.
const INSTALLED: &str = "ext.sample.ask";
/// The installed id, then ids close to it: with the prefix, and without it.
const NAMED: [&str; 4] = [
    INSTALLED,
    "ext.sample.as",
    "ext_sample_ask",
    "xt_sample_ask",
];
/// An id no extension adds.
const ABSENT: &str = "ext.absent.tool";

/// The requests that name `id`: a run without and with an operand,
/// `describe`, and both edit lists.
fn requests(f: &Fixture, id: &str) -> [(String, Value); 5] {
    let sheet = f.dir.path().join("b.snxsch");
    let document = f.doc("b.snxsch");
    let list = json!({
        "document": document,
        "expect_revision": f.app.document_state.engines[&sheet].revision(),
        "edits": [{ "id": id, "args": {} }],
    });
    [
        (id.to_string(), json!({})),
        (id.to_string(), json!({ "sheet": document })),
        ("describe".to_string(), json!({ "command": id })),
        ("apply_edits".to_string(), list.clone()),
        ("preview_edits".to_string(), list),
    ]
}

/// The whole reply to each request that names `id`, without the number of the
/// request.
fn answers(f: &mut Fixture, id: &str) -> Vec<String> {
    (requests(f, id).into_iter())
        .map(|(command, args)| {
            let mut reply = f.ask(&command, args);
            assert_eq!(reply["status"], "refused", "{command} {id}: {reply}");
            reply.as_object_mut().expect("an object").remove("id");
            format!("{command}: {reply}")
        })
        .collect()
}

#[test]
fn an_installed_extension_changes_no_answer_to_a_client() {
    let mut f = fixture();
    let before = NAMED.map(|id| answers(&mut f, id));
    install(&mut f.app);
    assert!(f.app.commands.row(INSTALLED).is_some());
    assert_eq!(NAMED.map(|id| answers(&mut f, id)), before);
}

/// The same with what an extension really installs: a command, a view command
/// and two queries, their routes with them.
#[test]
fn an_extension_a_binary_installs_changes_no_answer_to_a_client() {
    let mut f = fixture();
    let installed = registry_tests::ROWS.map(|row| row.id);
    let before = installed.map(|id| answers(&mut f, id));
    let close_before = NAMED.map(|id| answers(&mut f, id));
    // The app has answered, so its set is fixed. The test opens it again: the
    // answers of another app would name other paths.
    f.app.extensions = ExtensionHost::default();
    f.app.install_extensions(registry_tests::host());
    assert!(
        installed
            .iter()
            .all(|id| f.app.commands.route(id).is_some())
    );
    assert_eq!(installed.map(|id| answers(&mut f, id)), before);
    assert_eq!(NAMED.map(|id| answers(&mut f, id)), close_before);
    let absent = answers(&mut f, ABSENT);
    for id in installed {
        let said: Vec<String> = (answers(&mut f, id).iter())
            .map(|said| said.replace(id, ABSENT))
            .collect();
        assert_eq!(said, absent, "{id}");
    }
}

#[test]
fn an_installed_and_an_absent_extension_id_get_the_same_words() {
    let mut f = fixture();
    install(&mut f.app);
    let installed: Vec<String> = (answers(&mut f, INSTALLED).iter())
        .map(|said| said.replace(INSTALLED, ABSENT))
        .collect();
    assert_eq!(installed, answers(&mut f, ABSENT));
}

/// `describe` outside a client's request, as a headless run asks it.
fn described(f: &mut Fixture, id: &str) -> CommandOutcome {
    let command = AppCommandId::new("describe").expect("a valid id");
    let operand = format!("command={id}");
    let args = (f.app)
        .parse_operands(&command, &[operand.as_str()])
        .expect("operands");
    f.app.run_query(&command, &args).expect("a query").0
}

#[test]
fn a_read_that_is_no_client_s_is_told_of_an_installed_extension_command() {
    let mut f = fixture();
    install(&mut f.app);
    let CommandOutcome::Answered(answer) = described(&mut f, INSTALLED) else {
        panic!("not described");
    };
    assert_eq!(answer["id"], INSTALLED);
    let close = format!("unknown command `ext.sample.as`; did you mean `{INSTALLED}`?");
    assert_eq!(
        described(&mut f, "ext.sample.as"),
        CommandOutcome::disabled(close)
    );
}
