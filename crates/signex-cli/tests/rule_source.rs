//! #3600 (decision of 2026-12-06): a project that stores no rules of its own
//! is checked with the user's `User Default` rule profile, as in the window;
//! with none, the built-in defaults, and the report says so. The profile is
//! read, never written. A temp home stands in for the user's:
//! `dirs::config_dir` reads `XDG_CONFIG_HOME` on Linux and `HOME` on macOS,
//! and a binary built with the test redirect takes the same folder from
//! `TEST_USER_CONFIG_ROOT_ENV` (as `keymap_commands.rs` does).
#![cfg(unix)]

mod support;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_types::pcb::{NetDef, Point, Segment};
use signex_types::project::{ErcRules, ProjectRules, RuleProfile};
use support::{Output, jsonl, pins_fixture, run_cli_env, temp_root};

/// The user's config root under the temp home `home`, as the binary
/// resolves it.
fn user_root(home: &Path) -> PathBuf {
    let base = if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else {
        home.join(".config")
    };
    signex_app::config_root::config_root_for_dir(&base)
}

/// The `User Default` file in the user's config root `root`.
fn user_default_file(root: &Path) -> PathBuf {
    root.join("rule-profiles").join("user-default.snxrules")
}

/// A `User Default` profile turning ERC `unused_pin` and DRC clearance off.
fn write_user_default(root: &Path) -> Vec<u8> {
    let mut profile = RuleProfile::new("User Default", "1", ErcRules::default());
    profile
        .erc
        .severity
        .insert("unused_pin".into(), "off".into());
    profile
        .drc
        .severity
        .insert("builtin::clearance".into(), "off".into());
    let bytes = profile.to_json_bytes();
    let file = user_default_file(root);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, &bytes).unwrap();
    bytes
}

/// GND and VCC tracks 0.1 mm apart, under the Standard setup's clearance.
fn write_board(path: &Path) {
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.nets = vec![
        NetDef {
            number: 1,
            name: "GND".into(),
        },
        NetDef {
            number: 2,
            name: "VCC".into(),
        },
    ];
    board.segments = [(1, 0.0), (2, 0.35)]
        .into_iter()
        .map(|(net, y)| Segment {
            locked: false,
            attributes: Default::default(),
            uuid: uuid::Uuid::from_u128(0x3600 + u128::from(net)),
            start: Point::new(0.0, y),
            end: Point::new(10.0, y),
            width: 0.25,
            layer: "TopCopper".into(),
            net,
            unknown_columns: Default::default(),
        })
        .collect();
    let text = signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode");
    std::fs::write(path, text).expect("write board");
}

/// The pins fixture with a board, and the project storing default rules of
/// its own when `own_rules`.
fn project(root: &Path, own_rules: bool) -> PathBuf {
    let fx = pins_fixture(root);
    write_board(&fx.dir.join("board.snxpcb"));
    let mut data = signex_types::project::parse_project(&fx.project).expect("project");
    data.pcb_file = Some("board.snxpcb".into());
    if own_rules {
        data.rules = Some(ProjectRules::default());
    }
    signex_types::project::write_project(&fx.project, &data).expect("project");
    fx.project
}

/// `check_erc` then `check_drc`, with `home` as the user's home.
fn check_both(project: &Path, home: &Path) -> Output {
    let config = home.join(".config");
    let root = user_root(home);
    let env = [
        ("HOME", home),
        ("XDG_CONFIG_HOME", config.as_path()),
        (
            signex_app::config_root::TEST_USER_CONFIG_ROOT_ENV,
            root.as_path(),
        ),
    ];
    run_cli_env(
        &["run", project.to_str().unwrap()],
        jsonl(&[
            json!({"id": "check_erc", "args": {"document": "main.snxsch"}}),
            json!({"id": "check_drc", "args": {"document": "board.snxpcb"}}),
        ]),
        &env,
    )
}

fn has_rule(report: &Value, rule: &str) -> bool {
    report["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .any(|f| f["rule"] == rule)
}

/// Both answers, or a panic naming what came back.
fn answers(out: &Output) -> (&Value, &Value) {
    for line in &out.lines[..2] {
        assert_eq!(line["status"], "answered", "{}\n{}", out.stdout, out.stderr);
    }
    (&out.lines[0]["data"], &out.lines[1]["data"])
}

#[test]
fn a_project_without_rules_is_checked_with_the_users_default_profile() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    let stored = write_user_default(&user_root);
    let project = project(&root, false);

    let out = check_both(&project, &home);
    let (erc, drc) = answers(&out);

    assert!(!has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
    assert_eq!(erc["rule_set"]["rule_source"], "user_default");
    assert_eq!(erc["rule_set"]["source"], "machine", "the old field stays");
    assert!(erc["rule_set"].get("rule_source_note").is_none());
    assert!(!has_rule(drc, "builtin::clearance"), "{}", out.stdout);
    assert_eq!(drc["rule_set"]["rule_source"], "user_default");
    let after = std::fs::read(user_default_file(&user_root)).unwrap();
    assert_eq!(after, stored, "the user's profile is never written");
}

#[test]
fn with_no_user_default_profile_the_built_in_defaults_are_used_and_named() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    let project = project(&root, false);

    let out = check_both(&project, &home);
    let (erc, drc) = answers(&out);

    assert!(has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
    assert!(has_rule(drc, "builtin::clearance"), "{}", out.stdout);
    for report in [erc, drc] {
        assert_eq!(report["rule_set"]["rule_source"], "built_in_defaults");
        let note = report["rule_set"]["rule_source_note"].as_str().unwrap();
        assert!(note.contains("does not exist"), "{note}");
    }
    assert!(
        !user_root.join("rule-profiles").exists(),
        "no profile is created"
    );
}

#[test]
fn a_project_with_its_own_rules_ignores_the_users_default_profile() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    write_user_default(&user_root);
    let project = project(&root, true);

    let out = check_both(&project, &home);
    let (erc, drc) = answers(&out);

    assert!(has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
    assert!(has_rule(drc, "builtin::clearance"), "{}", out.stdout);
    for report in [erc, drc] {
        assert_eq!(report["rule_set"]["rule_source"], "project");
        assert_eq!(report["rule_set"]["source"], "project");
        assert!(report["rule_set"].get("rule_source_note").is_none());
    }
}

#[test]
fn an_unreadable_user_default_profile_is_reported_and_left_as_it_is() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    let file = user_default_file(&user_root);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"{ not json").unwrap();
    let project = project(&root, false);

    let out = check_both(&project, &home);
    let (erc, drc) = answers(&out);

    assert!(has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
    for report in [erc, drc] {
        assert_eq!(report["rule_set"]["rule_source"], "built_in_defaults");
        let note = report["rule_set"]["rule_source_note"].as_str().unwrap();
        assert!(note.contains("could not be read"), "{note}");
        let warnings = report["warnings"].as_array().expect("warnings");
        assert!(
            warnings.iter().any(|w| w.as_str() == Some(note)),
            "{}",
            out.stdout
        );
    }
    assert_eq!(std::fs::read(&file).unwrap(), b"{ not json");
}
