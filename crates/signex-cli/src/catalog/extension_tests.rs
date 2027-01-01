//! The listing of a set with an extension in it (ADR-0006, "The registry is
//! open at construction"): what an extension installs is listed from its own
//! rows and messages, after the built-in commands.

use serde_json::{Value, json};
use signex_app::extension::{
    CommandFlags, CommandMetadata, Extension, ExtensionHost, ExtensionPoints, Operand, OperandKind,
    QueryInput,
};
use signex_app::headless::InstalledCommands;
use signex_commands::capability::Capability;
use signex_i18n::MessageId;

use super::{catalog_json, listing};

const fn own(id: &'static str) -> MessageId {
    match MessageId::extension(id) {
        Some(id) => id,
        None => panic!("an extension message id"),
    }
}

/// The extension's message file; it lacks the label of [`NAMELESS`].
const MESSAGES: &str = "\
ext-sample-publish = Publish the sheet
ext-sample-look = Look around
ext-sample-measure = Measure a span
";

static PUBLISH: CommandMetadata = CommandMetadata {
    id: "ext.sample.publish",
    category: "sample",
    label: own("ext-sample-publish"),
    flags: CommandFlags::RUNS_HEADLESS,
    capability: Some(Capability::Export),
    ..CommandMetadata::DEFAULT
};
static LOOK: CommandMetadata = CommandMetadata {
    id: "ext.sample.look",
    category: "view",
    label: own("ext-sample-look"),
    flags: CommandFlags::GUI_ONLY,
    ..CommandMetadata::DEFAULT
};
static NAMELESS: CommandMetadata = CommandMetadata {
    id: "ext.sample.nameless",
    category: "sample",
    label: own("ext-sample-nameless"),
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};
static MEASURE: CommandMetadata = CommandMetadata {
    id: "ext.sample.measure",
    category: "query",
    label: own("ext-sample-measure"),
    flags: CommandFlags::RUNS_HEADLESS,
    operands: &[
        Operand {
            name: "width",
            kind: OperandKind::Length,
            required: true,
        },
        Operand {
            name: "note",
            kind: OperandKind::Text,
            required: false,
        },
    ],
    ..CommandMetadata::DEFAULT
};

/// What the sample's commands send; nothing runs them here.
#[derive(Debug)]
struct Ran;

struct Sample;

impl Extension for Sample {
    fn name(&self) -> &str {
        "sample"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points.messages.add("en-US", MESSAGES).expect("messages");
        let commands = &mut points.commands;
        for row in [&PUBLISH, &LOOK, &NAMELESS] {
            commands.add(row, |_| Ok(Ran)).expect("the command");
        }
        commands
            .add_query(&MEASURE, QueryInput::RowOperands, |_| Ok(json!({})))
            .expect("the query");
    }
}

fn commands(catalog: &Value) -> &[Value] {
    catalog["commands"].as_array().expect("the commands")
}

#[test]
fn an_installed_extension_is_listed_after_the_built_in_commands() {
    let host = ExtensionHost::install(vec![Box::new(Sample)]).expect("the sample installs");
    let installed = InstalledCommands::of(host).expect("each id once");

    let with_sample = listing(&installed);

    let built_in = catalog_json().expect("each id once");
    let (first, added) = commands(&with_sample)
        .split_at_checked(commands(&built_in).len())
        .expect("the built-in commands are listed");
    assert_eq!(first, commands(&built_in));
    let expected = [
        json!({
            "id": "ext.sample.publish",
            "category": "sample",
            "label": "Publish the sheet",
            "capability": "export",
            "headless": "runnable",
            "writes_user_config": false,
            "operands": [],
        }),
        json!({
            "id": "ext.sample.look",
            "category": "view",
            "label": "Look around",
            "capability": "read",
            "headless": "gui_only",
            "writes_user_config": false,
            "operands": [],
            "reason": "`ext.sample.look` only works in a window",
        }),
        // Its message is in no file: no raw key is shown.
        json!({
            "id": "ext.sample.nameless",
            "category": "sample",
            "label": "Unnamed command",
            "capability": "read",
            "headless": "runnable",
            "writes_user_config": false,
            "operands": [],
        }),
        json!({
            "id": "ext.sample.measure",
            "category": "query",
            "label": "Measure a span",
            "capability": "read",
            "headless": "runnable",
            "writes_user_config": false,
            "operands": [
                { "name": "width", "kind": "length", "required": true, "unit": "mm" },
                { "name": "note", "kind": "text", "required": false, "unit": null },
            ],
        }),
    ];
    assert_eq!(added, expected);
}
