//! The adapter finds a command and reads its operands by the rows of its own
//! app, an extension's included.

use serde_json::json;

use super::{Origin, Outcome, RefusalKind, TestAdapter};
use crate::extension::registry_tests::host;

fn refusal(outcome: Outcome) -> RefusalKind {
    match outcome {
        Outcome::Refused { kind, .. } => kind,
        Outcome::Ran => panic!("it ran"),
    }
}

#[test]
fn the_adapter_reads_the_rows_of_its_app() {
    let mut bare = TestAdapter::new();
    let (outcome, _) = bare.execute("ext.sample.say_hello", &[], Origin::Agent);
    assert_eq!(refusal(outcome), RefusalKind::UnknownId);

    let mut adapter = TestAdapter::new();
    adapter.app.install_extensions(host());
    let (outcome, _) = adapter.execute("ext.sample.say_hello", &[], Origin::Agent);
    assert_eq!(outcome, Outcome::Ran);
    assert_eq!(
        adapter.query("ext.sample.ask", &["name=Ada"]),
        Ok(json!({ "hello": "Ada" }))
    );
    let unknown = adapter.query("ext.sample.ask", &["age=3"]).unwrap_err();
    assert_eq!(refusal(unknown), RefusalKind::Operands);
    let absent = adapter.query("ext.sample.other", &[]).unwrap_err();
    assert_eq!(refusal(absent), RefusalKind::UnknownId);
}
