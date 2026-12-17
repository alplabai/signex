//! Which rules `check_erc` and `check_drc` run, as `rule_set.rule_source`
//! reports (#3600). #3625 (Hakan, 2026-12-06 and 2026-12-07, ADR-0006 N11)
//! reverts #3600's default: the CLI is hermetic, so a project that stores no
//! rules is checked with the built-in defaults; `signex-cli run --rules
//! user_default` or `--rules <name>` reads a profile of the person's once
//! before the run boots, and only reads it. A temp home stands in for the
//! user's: `dirs::config_dir` reads `XDG_CONFIG_HOME` on Linux and `HOME` on
//! macOS, and a binary built with the test redirect takes the same folder
//! from `TEST_USER_CONFIG_ROOT_ENV`.
#![cfg(unix)]

use crate::support;

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_types::pcb::{NetDef, Point, Segment};
use signex_types::project::{ErcRules, ProjectRules, RuleProfile};
use support::{Output, jsonl, pins_fixture, run_cli_env, snapshot, temp_root};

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
    write_profile(root, "User Default", true)
}

/// The profile `name` in the user's library under `root`: with `quiet`, ERC
/// `unused_pin` and DRC clearance off, else the built-in defaults.
fn write_profile(root: &Path, name: &str, quiet: bool) -> Vec<u8> {
    let mut profile = RuleProfile::new(name, "1", ErcRules::default());
    if quiet {
        profile
            .erc
            .severity
            .insert("unused_pin".into(), "off".into());
        profile
            .drc
            .severity
            .insert("builtin::clearance".into(), "off".into());
    }
    let bytes = profile.to_json_bytes();
    let file = profiles_dir(root).join(signex_app::rule_profiles::file_name_for(name));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, &bytes).unwrap();
    bytes
}

/// The rule-profile library in the user's config root `root`.
fn profiles_dir(root: &Path) -> PathBuf {
    root.join("rule-profiles")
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
    run_as_user(
        home,
        &["run", project.to_str().unwrap()],
        &[
            json!({"id": "check_erc", "args": {"document": "main.snxsch"}}),
            json!({"id": "check_drc", "args": {"document": "board.snxpcb"}}),
        ],
    )
}

/// `signex-cli <args>` running `commands`, with `home` as the user's home.
fn run_as_user(home: &Path, args: &[&str], commands: &[Value]) -> Output {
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
    run_cli_env(args, jsonl(commands), &env)
}

/// `check_erc` then `check_drc` in a run with `--rules <rules>`.
fn check_both_with(project: &Path, home: &Path, rules: &str) -> Output {
    run_as_user(
        home,
        &["run", project.to_str().unwrap(), "--rules", rules],
        &[
            json!({"id": "check_erc", "args": {"document": "main.snxsch"}}),
            json!({"id": "check_drc", "args": {"document": "board.snxpcb"}}),
        ],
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

/// #3628: a live run (`support::Live`) gets an empty `HOME`, config folder
/// and test user config root of its own, as `run_cli_env` gives a one-shot
/// run, so it never reads the developer's own profiles. Read from the run's
/// environment, which only Linux shows (`/proc`).
#[cfg(target_os = "linux")]
#[test]
fn a_live_run_has_an_empty_home_of_its_own() {
    let (_guard, root) = temp_root();
    let fx = support::fixture(&root);
    let mut live = support::Live::start(&["run", fx.project.to_str().unwrap(), "--keep-going"]);
    // An answer means the child is the running binary, past its exec.
    let open = live.send(&json!({"id": "open_document", "args": {"path": "main.snxsch"}}));
    assert_eq!(open["status"], "answered", "{open}");

    let environ = std::fs::read(format!("/proc/{}/environ", live.pid())).expect("its environment");
    let vars: Vec<(String, String)> = environ
        .split(|byte| *byte == 0)
        .filter_map(|entry| {
            let entry = String::from_utf8_lossy(entry);
            let (name, value) = entry.split_once('=')?;
            Some((name.to_string(), value.to_string()))
        })
        .collect();
    let var = |name: &str| {
        vars.iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone())
    };
    let home = var("HOME").expect("HOME is set");
    assert_ne!(Some(home.as_str()), std::env::var("HOME").ok().as_deref());
    assert_eq!(var("XDG_CONFIG_HOME"), Some(format!("{home}/.config")));
    assert_eq!(
        var(signex_app::config_root::TEST_USER_CONFIG_ROOT_ENV),
        Some(format!("{home}/user-config"))
    );
    live.finish();
}

// The four tests below were #3600's. Hakan's decisions of 2026-12-06 and
// 2026-12-07 on #3625 (ADR-0006 N11, a hermetic CLI) revert its default:
// without `--rules` a run never reads the person's profile and runs the
// built-in defaults; `--rules user_default` reads `User Default` once before
// the run boots, and only reads it.

/// Why the whole run was refused before any command ran (#3625): a non-zero
/// exit, no result line, the reason on stderr; or a panic naming what came
/// back.
fn run_refusal(out: &Output) -> &str {
    assert_ne!(out.code, Some(0), "{}\n{}", out.stdout, out.stderr);
    assert!(out.lines.is_empty(), "a command ran: {}", out.stdout);
    &out.stderr
}

#[test]
fn without_rules_a_project_is_checked_with_the_built_in_defaults_not_user_default() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    let stored = write_user_default(&user_root);
    let project = project(&root, false);

    let out = check_both(&project, &home);
    let (erc, drc) = answers(&out);

    // #3625: the same command gives the same result on every machine.
    assert!(has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
    assert!(has_rule(drc, "builtin::clearance"), "{}", out.stdout);
    for report in [erc, drc] {
        assert_eq!(report["rule_set"]["rule_source"], "built_in_defaults");
        assert_eq!(
            report["rule_set"]["source"], "machine",
            "the old field stays"
        );
        let note = report["rule_set"]["rule_source_note"].as_str().unwrap();
        assert!(note.contains("no rule profile was named"), "{note}");
    }

    // Named, `User Default` is used.
    let named = check_both_with(&project, &home, "user_default");
    let (erc, drc) = answers(&named);
    assert!(!has_rule(erc, "builtin::unused_pin"), "{}", named.stdout);
    assert!(!has_rule(drc, "builtin::clearance"), "{}", named.stdout);
    let profile = RuleProfile::from_json_bytes(&stored).unwrap();
    for report in [erc, drc] {
        assert_eq!(report["rule_set"]["rule_source"], "user_default");
        assert_eq!(report["rule_set"]["rule_profile"], "User Default");
        assert!(report["rule_set"].get("rule_source_note").is_none());
    }
    assert_eq!(drc["rule_set"]["sha256"], profile.drc.sha256_hex());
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
        assert!(note.contains("no rule profile was named"), "{note}");
    }
    // #3625: naming a profile that does not exist refuses the run.
    let named = check_both_with(&project, &home, "user_default");
    let reason = run_refusal(&named);
    assert!(reason.contains("\"User Default\""), "{reason}");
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
    let named = check_both_with(&project, &home, "user_default");

    for out in [&out, &named] {
        let (erc, drc) = answers(out);
        assert!(has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
        assert!(has_rule(drc, "builtin::clearance"), "{}", out.stdout);
        for report in [erc, drc] {
            assert_eq!(report["rule_set"]["rule_source"], "project");
            assert_eq!(report["rule_set"]["source"], "project");
        }
    }
    // #3625: named but not used, and the report says so.
    let (erc, _) = answers(&named);
    let note = erc["rule_set"]["rule_source_note"].as_str().unwrap();
    assert!(note.contains("\"User Default\" was not used"), "{note}");
    let (erc, _) = answers(&out);
    assert!(erc["rule_set"].get("rule_source_note").is_none());
}

#[test]
fn an_unreadable_user_default_profile_is_refused_only_when_named_and_left_as_it_is() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    let file = user_default_file(&user_root);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"{ not json").unwrap();
    let project = project(&root, false);

    // #3625: not named, it is not read, so nothing warns about it.
    let out = check_both(&project, &home);
    let (erc, drc) = answers(&out);
    assert!(has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
    for report in [erc, drc] {
        assert_eq!(report["rule_set"]["rule_source"], "built_in_defaults");
        let note = report["rule_set"]["rule_source_note"].as_str().unwrap();
        assert!(!note.contains("could not be read"), "{note}");
    }

    // Named, the run is refused with why.
    let named = check_both_with(&project, &home, "user_default");
    let reason = run_refusal(&named);
    assert!(reason.contains("could not be read"), "{reason}");
    assert_eq!(std::fs::read(&file).unwrap(), b"{ not json");
}

// #3625 (decision of 2026-12-07): `--rules <name>` checks with a profile of
// the person's library, named by its name, after the project's own rules;
// it is read once before the run boots, and only read.

#[test]
fn a_named_profile_beats_the_users_default_profile() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    write_user_default(&user_root);
    let loud = write_profile(&user_root, "Loud", false);
    let project = project(&root, false);

    let out = check_both_with(&project, &home, "Loud");
    let (erc, drc) = answers(&out);

    assert!(has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
    assert!(has_rule(drc, "builtin::clearance"), "{}", out.stdout);
    for report in [erc, drc] {
        assert_eq!(report["rule_set"]["rule_source"], "named_profile");
        assert_eq!(report["rule_set"]["rule_profile"], "Loud");
        assert_eq!(report["rule_set"]["profile"], "Loud");
        assert!(report["rule_set"].get("rule_source_note").is_none());
    }
    let after = std::fs::read(profiles_dir(&user_root).join("loud.snxrules")).unwrap();
    assert_eq!(after, loud, "a named profile is only read");
}

#[test]
fn a_named_profile_applies_its_own_rules() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    write_profile(&user_root, "Quiet", true);
    let project = project(&root, false);

    let out = check_both_with(&project, &home, "Quiet");
    let (erc, drc) = answers(&out);

    assert!(!has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
    assert!(!has_rule(drc, "builtin::clearance"), "{}", out.stdout);
    assert_eq!(erc["rule_set"]["rule_source"], "named_profile");
    assert_eq!(drc["rule_set"]["rule_source"], "named_profile");
}

/// #3625: the ERC `sha256` is the hash of the named profile's rules: the
/// same for two profiles with the same rules, another for other rules.
#[test]
fn the_erc_sha256_is_the_named_profiles() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    write_user_default(&user_root);
    write_profile(&user_root, "Quiet", true);
    write_profile(&user_root, "Loud", false);
    let project = project(&root, false);

    let sha = |rules: &str| {
        let out = check_both_with(&project, &home, rules);
        let (erc, _) = answers(&out);
        erc["rule_set"]["sha256"]
            .as_str()
            .expect("sha256")
            .to_string()
    };
    let (quiet, same_rules, loud) = (sha("Quiet"), sha("user_default"), sha("Loud"));
    let built_in = {
        let out = check_both(&project, &home);
        let (erc, _) = answers(&out);
        erc["rule_set"]["sha256"]
            .as_str()
            .expect("sha256")
            .to_string()
    };

    assert_eq!(quiet.len(), 64, "{quiet}");
    assert_eq!(quiet, same_rules, "the same rules, the same hash");
    assert_ne!(quiet, loud);
    assert_eq!(loud, built_in, "the built-in rules, the built-in hash");
}

/// #3625: `User Default` by its own name is the same as `user_default`.
#[test]
fn the_user_default_profile_can_be_named_by_its_name() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    write_user_default(&user_root(&home));
    let project = project(&root, false);

    let out = check_both_with(&project, &home, "User Default");
    let (erc, drc) = answers(&out);

    assert!(!has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
    assert!(!has_rule(drc, "builtin::clearance"), "{}", out.stdout);
    for report in [erc, drc] {
        assert_eq!(report["rule_set"]["rule_source"], "user_default");
        assert_eq!(report["rule_set"]["rule_profile"], "User Default");
    }
}

/// #3625: the shipped profile by its name runs the built-in rules, reported
/// as a named profile, even with a `User Default` on the machine.
#[test]
fn the_shipped_profile_can_be_named() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    write_user_default(&user_root(&home));
    let project = project(&root, false);

    let out = check_both_with(&project, &home, "Signex Default");
    let (erc, drc) = answers(&out);

    assert!(has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
    assert!(has_rule(drc, "builtin::clearance"), "{}", out.stdout);
    for report in [erc, drc] {
        assert_eq!(report["rule_set"]["rule_source"], "named_profile");
        assert_eq!(report["rule_set"]["rule_profile"], "Signex Default");
    }
}

/// #3625: a name is compared as written; an empty one, another case, a
/// relative path, or a library file in the shipped name's place in another
/// case is refused.
#[test]
fn a_name_that_is_not_a_listed_profile_name_is_refused() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    let quiet = write_profile(&user_root, "Quiet", true);
    write_profile(&user_root, "signex default", true);
    let project = project(&root, false);

    let cases = [
        ("quiet", "no rule profile"),
        ("", "no rule profile"),
        ("../rule-profiles/quiet.snxrules", "no rule profile"),
        (
            "signex default",
            "the shipped profile's name in another case",
        ),
    ];
    for (rules, why) in cases {
        let out = check_both_with(&project, &home, rules);
        let reason = run_refusal(&out);
        assert!(reason.contains(why), "--rules {rules:?}: {reason}");
    }
    let file = profiles_dir(&user_root).join("quiet.snxrules");
    assert_eq!(std::fs::read(file).unwrap(), quiet, "only read");
}

#[test]
fn a_projects_own_rules_beat_a_named_profile() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    write_profile(&user_root, "Quiet", true);
    let project = project(&root, true);

    let out = check_both_with(&project, &home, "Quiet");
    let (erc, drc) = answers(&out);

    assert!(has_rule(erc, "builtin::unused_pin"), "{}", out.stdout);
    assert!(has_rule(drc, "builtin::clearance"), "{}", out.stdout);
    for report in [erc, drc] {
        assert_eq!(report["rule_set"]["rule_source"], "project");
        let note = report["rule_set"]["rule_source_note"].as_str().unwrap();
        assert!(note.contains("\"Quiet\" was not used"), "{note}");
    }
}

#[test]
fn an_unknown_profile_name_is_refused_never_a_silent_fallback() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    let user_default = write_user_default(&user_root);
    write_profile(&user_root, "Quiet", true);
    let project = project(&root, false);

    let out = check_both_with(&project, &home, "Nope");

    let reason = run_refusal(&out);
    assert!(reason.contains("\"Nope\""), "{reason}");
    assert!(reason.contains("no rule profile"), "{reason}");
    // The refusal lists the names there are.
    for name in ["user_default", "\"Quiet\"", "\"Signex Default\""] {
        assert!(reason.contains(name), "{name}: {reason}");
    }
    let after = std::fs::read(user_default_file(&user_root)).unwrap();
    assert_eq!(after, user_default);
}

#[test]
fn a_profile_path_is_not_a_profile_name() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    write_profile(&user_root, "Quiet", true);
    let file = profiles_dir(&user_root).join("quiet.snxrules");
    let project = project(&root, false);

    let out = check_both_with(&project, &home, file.to_str().unwrap());

    let reason = run_refusal(&out);
    assert!(reason.contains("no rule profile"), "{reason}");
}

/// #3625: a named profile whose file does not read refuses the run, with
/// why, and the file is left as it is.
#[test]
fn an_unreadable_named_profile_refuses_the_run() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    let file = profiles_dir(&user_root).join("broken.snxrules");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"{ not json").unwrap();
    let project = project(&root, false);

    let out = check_both_with(&project, &home, "Broken");

    let reason = run_refusal(&out);
    assert!(reason.contains("could not be read"), "{reason}");
    assert!(reason.contains("broken.snxrules"), "{reason}");
    assert_eq!(std::fs::read(&file).unwrap(), b"{ not json");
}

/// #3625: a hermetic run (no `--rules`) leaves the person's rule-profile
/// folder byte for byte as it was, whatever it holds.
#[test]
fn a_hermetic_run_leaves_the_rule_profiles_folder_as_it_was() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    write_user_default(&user_root);
    write_profile(&user_root, "Quiet", true);
    let dir = profiles_dir(&user_root);
    std::fs::write(dir.join("broken.snxrules"), b"{ not json").unwrap();
    std::fs::write(dir.join("notes.txt"), b"not a profile").unwrap();
    let before = snapshot(&dir);
    let project = project(&root, false);

    let out = check_both(&project, &home);
    let (erc, _) = answers(&out);

    assert_eq!(erc["rule_set"]["rule_source"], "built_in_defaults");
    assert_eq!(snapshot(&dir), before, "the folder is not touched");
}

/// #3625: a project whose stored rule set this build cannot read is checked
/// with the profile `--rules` names, and its warning names that profile, not
/// "the User Default profile".
#[test]
fn an_unreadable_project_rule_set_warns_with_the_profile_that_ran() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    let user_root = user_root(&home);
    write_user_default(&user_root);
    write_profile(&user_root, "Quiet", true);
    let project = unreadable_rules_project(&root);

    let cases = [
        ("Quiet", "named_profile", "\"Quiet\""),
        ("user_default", "user_default", "\"User Default\""),
    ];
    for (rules, source, named) in cases {
        let out = check_both_with(&project, &home, rules);
        let (erc, _) = answers(&out);
        assert_eq!(erc["rule_set"]["rule_source"], source, "{}", out.stdout);
        let warning = unreadable_rules_warning(&out);
        assert!(warning.contains(named), "{warning}");
        assert!(!warning.contains("machine's ERC rules"), "{warning}");
    }
}

/// #3625: without `--rules` a run reads no profile, so the warning about a
/// project's unreadable rule set says the built-in defaults ran, not "the
/// User Default profile", even with one on the machine.
#[test]
fn an_unreadable_project_rule_set_in_a_hermetic_run_warns_with_the_built_in_defaults() {
    let (_guard, root) = temp_root();
    let (_home_guard, home) = temp_root();
    write_user_default(&user_root(&home));
    let project = unreadable_rules_project(&root);

    let out = check_both(&project, &home);
    let (erc, _) = answers(&out);

    assert_eq!(erc["rule_set"]["rule_source"], "built_in_defaults");
    let warning = unreadable_rules_warning(&out);
    assert!(warning.contains("built-in defaults"), "{warning}");
    assert!(!warning.contains("User Default"), "{warning}");
}

/// The pins fixture whose stored rule set a newer build wrote: kept for
/// re-save, never applied (#1180).
fn unreadable_rules_project(root: &Path) -> PathBuf {
    let project = project(root, false);
    let mut data = signex_types::project::parse_project(&project).expect("project");
    data.unknown =
        serde_json::from_value(json!({"rules": {"schema": 99, "erc": {}}})).expect("unknown keys");
    signex_types::project::write_project(&project, &data).expect("project");
    project
}

/// The ERC report's one warning about the project's unreadable rule set.
fn unreadable_rules_warning(out: &Output) -> String {
    let (erc, _) = answers(out);
    let warnings: Vec<&str> = erc["warnings"]
        .as_array()
        .expect("warnings")
        .iter()
        .filter_map(Value::as_str)
        .filter(|w| w.contains("cannot be read by this version"))
        .collect();
    assert_eq!(warnings.len(), 1, "{}", out.stdout);
    warnings[0].to_string()
}
