//! End to end (#3075, #3065): `render_view` through the real `signex-cli`
//! binary answers with the sheet drawn to a PNG it carries as base64 and
//! writes nothing, in the project or the runtime folder; `--allow
//! network-read` is a named group the help lists and a run accepts.

use crate::support;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::json;
use support::{fixture, jsonl, run_cli, run_cli_env, snapshot, temp_root, without_journals};

/// The width and height a PNG's header states.
fn png_size(bytes: &[u8]) -> (u32, u32) {
    assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"), "a PNG");
    let word = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    assert_eq!(&bytes[12..16], b"IHDR", "the header chunk comes first");
    (word(16), word(20))
}

#[test]
fn render_view_answers_with_the_png_and_writes_nothing() {
    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let runtime = tempfile::tempdir().expect("runtime dir");
    let before = without_journals(snapshot(&fx.dir));
    let out = run_cli_env(
        &[
            "run",
            fx.project.to_str().unwrap(),
            "--allow",
            "network-read",
        ],
        // render_view draws only an open document (docs/CLI.md, "Rendering a view").
        jsonl(&[
            json!({"id": "open_document", "args": {"path": "main.snxsch"}}),
            json!({"id": "render_view", "args": {
                "document": "main.snxsch", "width": "160", "height": "120", "theme": "dark"
            }}),
        ]),
        &[("XDG_RUNTIME_DIR", runtime.path())],
    );
    assert_eq!(out.code, Some(0), "{}\n{}", out.stdout, out.stderr);
    let line = &out.lines[1];
    assert_eq!(line["status"], "answered", "{}\n{}", out.stdout, out.stderr);
    let data = &line["data"];
    assert_eq!(
        (data["width"].as_u64(), data["height"].as_u64()),
        (Some(160), Some(120))
    );
    assert_eq!(data["theme"], "dark");
    assert_eq!(data["media_type"], "image/png");
    assert!(data.get("path").is_none(), "no file is named: {data}");

    let text = data["png_base64"].as_str().expect("base64 text");
    let bytes = BASE64.decode(text).expect("valid base64");
    assert_eq!(png_size(&bytes), (160, 120));
    assert!(
        !runtime
            .path()
            .join("signex-agent")
            .join("render-view")
            .exists(),
        "no render folder is made"
    );
    assert_eq!(
        without_journals(snapshot(&fx.dir)),
        before,
        "the project is unchanged"
    );
}

#[test]
fn network_read_is_a_capability_the_help_lists_and_a_run_parses() {
    let help = run_cli(&["--help"], "");
    assert_eq!(help.code, Some(0));
    assert!(help.stdout.contains("network-read"), "{}", help.stdout);
    assert!(help.stdout.contains("a run is offline"), "{}", help.stdout);

    let (_guard, root) = temp_root();
    let fx = fixture(&root);
    let project = fx.project.to_str().unwrap();
    let bad = run_cli(&["run", project, "--allow", "network-write"], "");
    assert_eq!(bad.code, Some(2), "{}", bad.stderr);
    assert!(
        bad.stderr.contains("`network-write` is not a capability"),
        "{}",
        bad.stderr
    );
    assert!(bad.stderr.contains("network-read"), "{}", bad.stderr);
}
