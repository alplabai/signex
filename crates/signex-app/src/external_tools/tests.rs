use super::*;
use serde_json::json;

fn tool(name: &str, command: &[&str]) -> ExternalTool {
    ExternalTool {
        name: name.into(),
        command: command.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn no_key_is_no_tools_and_no_problem() {
    assert_eq!(read_from(None), (Vec::new(), Vec::new()));
    assert_eq!(read_from(Some(&json!({}))), (Vec::new(), Vec::new()));
}

#[test]
fn the_listed_tools_are_read_in_order() {
    let prefs = json!({ "external_tools": [
        { "name": "Autoroute", "command": ["autoroute", "{project}", "{document}"] },
        { "name": " Report ", "command": ["report"] },
    ]});
    let (tools, problems) = read_from(Some(&prefs));
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(
        tools,
        [
            tool("Autoroute", &["autoroute", "{project}", "{document}"]),
            tool("Report", &["report"]),
        ]
    );
}

/// A bad entry is left out with the reason; the others still show.
#[test]
fn a_bad_entry_is_left_out_with_the_reason() {
    let prefs = json!({ "external_tools": [
        { "command": ["a"] },
        { "name": "B", "command": "b --flag" },
        { "name": "C", "command": [] },
        { "name": "D", "command": ["d", 3] },
        { "name": "Good", "command": ["good"] },
        { "name": "Good", "command": ["again"] },
    ]});
    let (tools, problems) = read_from(Some(&prefs));
    assert_eq!(tools, [tool("Good", &["good"])]);
    assert_eq!(problems.len(), 5, "{problems:?}");
    assert!(problems[0].contains("tool 1") && problems[0].contains("no \"name\""));
    assert!(problems[1].contains("tool 2") && problems[1].contains("not a list of strings"));
    assert!(problems[2].contains("tool 3") && problems[2].contains("names no program"));
    assert!(problems[3].contains("tool 4"));
    assert!(problems[4].contains("repeats the name \"Good\""));
}

#[test]
fn a_key_that_is_not_a_list_shows_no_tools_and_says_so() {
    let (tools, problems) = read_from(Some(&json!({ "external_tools": "x" })));
    assert!(tools.is_empty());
    assert_eq!(problems.len(), 1);
}

#[test]
fn placeholders_take_the_active_project_and_document() {
    let context = ToolContext {
        project: Some(PathBuf::from("/p/demo/demo.snxprj")),
        document: Some(PathBuf::from("/p/demo/board.snxpcb")),
    };
    let t = tool(
        "T",
        &["run", "{project}", "--doc={document}", "{project_dir}/out"],
    );
    assert_eq!(
        expand(&t, &context).unwrap(),
        [
            "run",
            "/p/demo/demo.snxprj",
            "--doc=/p/demo/board.snxpcb",
            "/p/demo/out"
        ]
    );
}

#[test]
fn a_placeholder_with_no_value_refuses_the_tool() {
    let loose = ToolContext {
        project: None,
        document: Some(PathBuf::from("/x/a.snxsch")),
    };
    let err = expand(&tool("T", &["run", "{project}"]), &loose).unwrap_err();
    assert!(err.contains("\"T\" needs {project}"), "{err}");
    assert!(err.contains("in no project"), "{err}");
    // A tool that names no placeholder runs anywhere.
    assert_eq!(
        expand(&tool("T", &["run"]), &ToolContext::default()).unwrap(),
        ["run"]
    );
    let err = expand(&tool("T", &["{document}"]), &ToolContext::default()).unwrap_err();
    assert!(err.contains("no document is open"), "{err}");
}

#[test]
fn the_summary_shows_how_it_ended_and_its_last_lines() {
    let mut outcome = ToolOutcome {
        name: "T".into(),
        code: Some(0),
        stdout: (1..=12).map(|i| format!("line {i}\n")).collect(),
        stderr: "noise\n".into(),
    };
    let ok = outcome.summary();
    assert!(ok.starts_with("External tool \"T\" finished:\n"), "{ok}");
    assert!(
        ok.contains("line 5") && ok.contains("line 12") && !ok.contains("line 4\n"),
        "{ok}"
    );
    assert!(!ok.contains("noise"));

    outcome.code = Some(2);
    let failed = outcome.summary();
    assert!(
        failed.starts_with("External tool \"T\" failed (exit code 2):\nnoise"),
        "{failed}"
    );

    outcome.code = None;
    outcome.stdout.clear();
    outcome.stderr.clear();
    assert_eq!(outcome.summary(), "External tool \"T\" was stopped");
}
