//! End to end (#3666): the schematic layout commands through the real
//! `signex-cli` binary. A module and a net drawing policy are set, a third
//! edit is refused, and `get_schematic_layout_rules` answers what the
//! session holds; nothing is written without a save.

mod support;

use serde_json::json;
use support::{jsonl, pins_fixture, run_cli, snapshot, temp_root, without_journals};

#[test]
fn layout_rules_and_a_module_are_set_and_read_back_and_nothing_is_written() {
    let (_guard, root) = temp_root();
    let fx = pins_fixture(&root);
    let before = without_journals(snapshot(&root));
    // `--keep-going`: the refused part does not end the run.
    let out = run_cli(
        &["run", fx.project.to_str().unwrap(), "--keep-going"],
        jsonl(&[
            json!({"id": "create_module", "args": {"document": "demo.snxprj",
                   "title": "Filter", "members": "R1,C1", "core": "R1"}}),
            json!({"id": "set_net_drawing_policy", "args": {"document": "main.snxsch",
                   "target": "default", "policy": "label"}}),
            json!({"id": "add_module_members", "args": {"document": "demo.snxprj",
                   "id": "filter", "members": "R9"}}),
            json!({"id": "get_schematic_layout_rules", "args": {"document": "demo.snxprj"}}),
        ]),
    );
    assert_eq!(out.lines[0]["status"], "answered", "{}", out.stdout);
    assert_eq!(
        out.lines[0]["data"]["module"]["id"], "filter",
        "{}",
        out.stdout
    );
    assert_eq!(out.lines[1]["status"], "answered", "{}", out.stdout);
    assert_ne!(
        out.lines[2]["status"], "answered",
        "R9 is no part of the project"
    );
    let got = &out.lines[3];
    assert_eq!(got["status"], "answered", "{}", out.stdout);
    assert_eq!(
        got["data"]["net_policies"],
        json!({"default": "label", "classes": {}, "nets": {}}),
        "{}",
        out.stdout
    );
    assert_eq!(
        got["data"]["modules"],
        json!([{"id": "filter", "title": "Filter", "core": "R1", "members": ["R1", "C1"]}]),
        "{}",
        out.stdout
    );
    assert_eq!(
        without_journals(snapshot(&root)),
        before,
        "edits without a save write nothing"
    );
}
