//! End to end (#4158, Hakan 2026-12-21, option A): `check_erc`, `check_drc`
//! and `check_requirements` with `baseline=` through the real `signex-cli`
//! binary, in all four combinations of a complete and an incomplete earlier
//! and current run. One process keeps the run history; between its replies
//! the test changes a closed file on disk (a page, the board), and each
//! answer's `incomplete` shows the run read the changed file.

use crate::support;

use std::path::Path;

use serde_json::{Value, json};
use support::{Live, pins_fixture, temp_root};

use crate::board_route_coverage::{set_board, write_outlined_board};
use crate::check_erc::add_page;

/// The five runs of one session: complete, complete, incomplete,
/// incomplete, complete, each compared with the one before.
struct Session {
    answers: Vec<Value>,
}

/// Run `command` five times in one process, making the checked input
/// complete or not with `set` before each run; the `data` of each answer.
fn session(
    project: &Path,
    command: impl Fn(Option<usize>) -> Value,
    set: impl Fn(bool),
) -> Session {
    let mut live = Live::start(&["run", project.to_str().unwrap()]);
    let mut answers = Vec::new();
    for (at, complete) in [true, true, false, false, true].into_iter().enumerate() {
        set(complete);
        let baseline = (at > 0).then_some(at);
        let line = live.send(&command(baseline));
        assert_eq!(line["status"], "answered", "run {}: {line}", at + 1);
        let data = line["data"].clone();
        assert_eq!(data["run"], at + 1, "{data}");
        assert_eq!(
            data["incomplete"],
            !complete,
            "run {} read its input: {data}",
            at + 1
        );
        answers.push(data);
    }
    live.finish();
    Session { answers }
}

impl Session {
    fn baseline(&self, run: usize) -> &Value {
        &self.answers[run - 1]["baseline"]
    }

    /// Every comparison in the shape option A decided; `code` is the code
    /// of the gap the incomplete runs report. A `null` side is read with
    /// `get`: indexing answers `Null` for a missing field too.
    fn assert_option_a(&self, code: &str) {
        // complete -> complete: as before, no qualifier.
        let cc = self.baseline(2);
        assert_eq!(cc.as_object().map(|b| b.len()), Some(3), "{cc}");
        assert!(cc["new"].is_array() && cc["gone"].is_array(), "{cc}");

        // complete -> incomplete: `gone` is not established.
        let ci = self.baseline(3);
        assert!(ci["new"].is_array(), "{ci}");
        assert_eq!(ci.get("gone"), Some(&Value::Null), "{ci}");
        assert!(ci["unobserved"].is_array(), "{ci}");
        assert!(ci.get("unconfirmed").is_none(), "{ci}");
        assert_coverage(ci, "certain", "uncertain", &["current"], code);

        // incomplete -> incomplete: neither side is.
        let ii = self.baseline(4);
        assert_eq!(ii.get("new"), Some(&Value::Null), "{ii}");
        assert!(ii["unconfirmed"].is_array(), "{ii}");
        assert_eq!(ii.get("gone"), Some(&Value::Null), "{ii}");
        assert!(ii["unobserved"].is_array(), "{ii}");
        assert_coverage(ii, "uncertain", "uncertain", &["baseline", "current"], code);

        // incomplete -> complete: `new` is not established.
        let ic = self.baseline(5);
        assert_eq!(ic.get("new"), Some(&Value::Null), "{ic}");
        assert!(ic["unconfirmed"].is_array(), "{ic}");
        assert!(
            ic["gone"].is_array() && ic.get("unobserved").is_none(),
            "{ic}"
        );
        assert_coverage(ic, "uncertain", "certain", &["baseline"], code);
    }
}

fn assert_coverage(baseline: &Value, novelty: &str, resolution: &str, passes: &[&str], code: &str) {
    let coverage = &baseline["coverage"];
    assert_eq!(coverage["status"], "incomplete", "{baseline}");
    assert_eq!(coverage["novelty"], novelty, "{baseline}");
    assert_eq!(coverage["resolution"], resolution, "{baseline}");
    let reasons = coverage["reasons"].as_array().expect("reasons");
    for pass in passes {
        assert!(
            reasons.iter().any(|r| r["pass"] == *pass),
            "{pass}: {baseline}"
        );
    }
    assert!(
        reasons
            .iter()
            .all(|r| passes.contains(&r["pass"].as_str().unwrap_or_default())),
        "{baseline}"
    );
    assert!(
        reasons
            .iter()
            .all(|r| r["code"] == code && r["message"].is_string()),
        "{baseline}"
    );
}

/// Keys of `data`'s findings on a sheet whose path ends in `name`.
fn keys_on(data: &Value, name: &str) -> Vec<Value> {
    (data["findings"].as_array().expect("findings").iter())
        .filter(|f| f["sheet"].as_str().is_some_and(|s| s.ends_with(name)))
        .map(|f| f["key"].clone())
        .collect()
}

fn contains_all(list: &Value, keys: &[Value]) -> bool {
    list.as_array()
        .is_some_and(|l| keys.iter().all(|k| l.contains(k)))
}

/// A project whose second page `extra.snxsch` (a copy of the first, so it
/// has findings) reads, or is bytes that do not read as a sheet.
fn page_fixture(root: &Path) -> (support::Fixture, impl Fn(bool)) {
    let fx = pins_fixture(root);
    add_page(&fx.project, "extra.snxsch");
    let (sheet, page) = (fx.sheet.clone(), fx.dir.join("extra.snxsch"));
    let set = move |readable: bool| {
        if readable {
            std::fs::copy(&sheet, &page).expect("a readable page");
        } else {
            std::fs::write(&page, "not a sheet").expect("an unreadable page");
        }
    };
    (fx, set)
}

fn with_baseline(id: &str, args: Value, baseline: Option<usize>) -> Value {
    let mut args = args;
    if let Some(run) = baseline {
        args["baseline"] = json!(run.to_string());
    }
    json!({"id": id, "args": args})
}

#[test]
fn check_erc_qualifies_a_comparison_with_an_incomplete_run() {
    let (_guard, root) = temp_root();
    let (fx, set) = page_fixture(&root);
    let session = session(
        &fx.project,
        |b| with_baseline("check_erc", json!({"document": "main.snxsch"}), b),
        set,
    );
    session.assert_option_a("unclassified");
    // The page's findings: unobserved when it was not read, unconfirmed
    // when the baseline did not read it.
    let on_page = keys_on(&session.answers[1], "extra.snxsch");
    assert!(!on_page.is_empty(), "{}", session.answers[1]);
    assert!(
        contains_all(&session.baseline(3)["unobserved"], &on_page),
        "{}",
        session.baseline(3)
    );
    assert!(
        contains_all(&session.baseline(5)["unconfirmed"], &on_page),
        "{}",
        session.baseline(5)
    );
    // Neither run 3 nor run 4 read the page, so neither saw its findings:
    // they are no candidate either way, and nothing else differs.
    let ii = session.baseline(4);
    assert_eq!(ii["unconfirmed"], json!([]), "{ii}");
    assert_eq!(ii["unobserved"], json!([]), "{ii}");
    assert!(
        on_page
            .iter()
            .all(|k| !keys_on(&session.answers[3], "extra.snxsch").contains(k)),
        "{}",
        session.answers[3]
    );
}

#[test]
fn check_requirements_qualifies_a_comparison_with_an_incomplete_run() {
    let (_guard, root) = temp_root();
    let (fx, set) = page_fixture(&root);
    let mut data = signex_types::project::parse_project(&fx.project).expect("project");
    data.requirements =
        serde_json::from_value(json!([{"id": "erc", "kind": "erc_clean", "allow_warnings": true}]))
            .expect("requirements");
    signex_types::project::write_project(&fx.project, &data).expect("project");
    let session = session(
        &fx.project,
        |b| with_baseline("check_requirements", json!({"document": "demo.snxprj"}), b),
        set,
    );
    session.assert_option_a("unclassified");
}

#[test]
fn check_drc_qualifies_a_comparison_with_an_incomplete_run() {
    let (_guard, root) = temp_root();
    let fx = pins_fixture(&root);
    let board = fx.dir.join("board.snxpcb");
    write_outlined_board(&board, true);
    set_board(&fx.project, "board.snxpcb");
    // A shelved pour is not checked; an unshelved one whose fill fails is
    // a gap of the run. The board has an outline: without one, every run
    // would leave the part-outside-board rule unchecked (#4095).
    let session = session(
        &fx.project,
        |b| with_baseline("check_drc", json!({"document": "board.snxpcb"}), b),
        |complete| write_outlined_board(&board, complete),
    );
    session.assert_option_a("drc-note-pour-not-filled");
}
