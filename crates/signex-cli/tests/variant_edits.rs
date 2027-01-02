//! End to end (#2326): a variant edit of a headless run that needs a sheet
//! which does not read. The refusal names the file with a word a program
//! matches on; the reader's own text is a line of the log only.

use crate::support;

use serde_json::json;
use signex_types::format::SnxSchematic;
use signex_types::project::{parse_project, write_project};
use support::{jsonl, pins_fixture, run_cli, temp_root};

#[test]
fn a_copy_refused_over_a_damaged_sheet_logs_the_readers_text_apart_from_the_reason() {
    let (_guard, root) = temp_root();
    let fx = pins_fixture(&root);
    let mut data = parse_project(&fx.project).expect("project");
    data.variant_definitions = vec!["Lite".into()];
    let mut page = data.sheets[0].clone();
    page.filename = "damaged.snxsch".into();
    data.sheets.push(page);
    write_project(&fx.project, &data).expect("project");
    std::fs::write(fx.dir.join("damaged.snxsch"), "not a sheet").expect("the sheet");
    let error = SnxSchematic::parse("not a sheet").expect_err("no sheet");
    let error = error.to_string();
    let text = error.split_whitespace().collect::<Vec<_>>().join(" ");

    let out = run_cli(
        &["run", fx.project.to_str().unwrap()],
        jsonl(&[
            json!({"id": "project_duplicate_variant", "args": {"document": "demo.snxprj",
                   "name": "Lite", "value": "Two"}}),
        ]),
    );

    let line = &out.lines[0];
    assert_eq!(line["status"], "refused", "{}", out.stdout);
    let reason = line["reason"].as_str().expect("a reason");
    let named = "damaged.snxsch was not read (not_a_sheet)";
    assert!(reason.contains(named), "{reason}");
    let line_of_it = error.lines().next().expect("a line");
    assert!(!reason.contains(line_of_it), "{reason}");
    let messages = line["messages"].as_array().expect("messages");
    let logged = |line: &serde_json::Value| {
        let message = line["message"].as_str().unwrap_or_default();
        message.contains(named) && message.contains(&text)
    };
    assert!(messages.iter().any(logged), "{}", out.stdout);
}
