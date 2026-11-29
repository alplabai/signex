//! The sandbox rules decided 2026-11-27 (Q64, Q65, Q67, Q71): where a cell
//! may write, native code, the Windows path forms, the two-path events, the
//! per-project-folder question and the label the editor writes on Run.
//! The same rules against the real runtime are pinned in
//! `signex-cell-runtime` `tests/escapes.rs`.

use std::collections::BTreeSet;

use crate::cell::{
    Access, RefusalKind, RunInputs, SANDBOX_RULE, SandboxPolicy, Trust, TrustAnswers,
    TrustQuestion, TrustSession, cells_in, classify, is_native_file, label_unlabelled,
};

/// The inputs a project folder's answer is kept with
/// ([`crate::cell::RunInputs`]), in the tests that are not about them.
fn cells_inputs() -> RunInputs {
    RunInputs {
        cells: "the cells' hash".into(),
        ..RunInputs::default()
    }
}

fn policy() -> SandboxPolicy {
    SandboxPolicy::new("/work/buck-3v3").with_read_only("/opt/signex/python")
}

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| v.to_string()).collect()
}

fn kind(event: &str, values: &[&str]) -> Option<RefusalKind> {
    policy()
        .check_event(event, &args(values))
        .err()
        .map(|refusal| refusal.kind)
}

/// Caner, 2026-11-28: a cell writes only under `notebook/cell-output/` and
/// `.signex/cells/`. Before, all of `notebook/` was a cell's to write; the
/// cases that wrote `notebook/out/`, `notebook/plots` and
/// `notebook/old.csv` are refused now, and the same writes under
/// `notebook/cell-output/` are the allowed ones.
#[test]
fn a_cell_writes_only_under_cell_output_and_signex_cells() {
    let allowed = [
        ("open", vec!["notebook/cell-output/out/ripple.csv", "w"]),
        (
            "open",
            vec!["/work/buck-3v3/.signex/cells/ripple.svg", "wb"],
        ),
        ("os.mkdir", vec!["notebook/cell-output/plots"]),
        (
            "os.remove",
            vec!["/work/buck-3v3/notebook/cell-output/old.csv"],
        ),
    ];
    for (event, values) in allowed {
        assert_eq!(kind(event, &values), None, "{event} {values:?}");
    }
    let refused = [
        ("open", vec!["/work/buck-3v3/out/ripple.csv", "w"]),
        ("open", vec!["README.md", "a"]),
        (
            "os.remove",
            vec!["/work/buck-3v3/.signex/notebook-cells.json"],
        ),
        ("os.mkdir", vec!["/work/buck-3v3/.signex/other"]),
        // The rest of notebook/: the notebook, its chapters and
        // attachments, a helper a cell imports, a folder next to them.
        ("open", vec!["notebook/out/ripple.csv", "w"]),
        ("os.mkdir", vec!["notebook/plots"]),
        ("os.remove", vec!["/work/buck-3v3/notebook/old.csv"]),
        ("open", vec!["notebook/chapters/power.typ", "w"]),
        ("open", vec!["notebook/attachments/scope.csv", "a"]),
        ("open", vec!["notebook/helpers.py", "w"]),
        ("open", vec!["notebook/cell-output-not/x.csv", "w"]),
    ];
    for (event, values) in refused {
        let got = kind(event, &values);
        assert_eq!(
            got,
            Some(RefusalKind::WriteNotAllowed),
            "{event} {values:?}"
        );
    }
    // Reading anywhere in the project stays allowed.
    assert_eq!(kind("open", &["/work/buck-3v3/power.snxsch", "r"]), None);
    assert_eq!(kind("open", &["notebook/attachments/scope.csv", "r"]), None);
}

#[test]
fn a_cell_never_writes_a_signex_document() {
    let documents = [
        "notebook/design.snxnbk",
        "notebook/chapters/power.SNXNBK",
        // Inside the folder a cell writes in, a document is still refused.
        "notebook/cell-output/x.snxsch",
        "notebook/cell-output/x.snxprj",
        "notebook/cell-output/x.snxpcb",
        // Windows drops trailing dots and spaces, and a stream names the file.
        "notebook/cell-output/x.snxsch.",
        "notebook/cell-output/x.snxsch .",
        "notebook/cell-output/x.snxsch:stream",
        // An 8.3 short name keeps the extension's first letters.
        "notebook/cell-output/DESIGN~1.SNX",
    ];
    for path in documents {
        let got = kind("open", &[path, "w"]);
        assert_eq!(got, Some(RefusalKind::WriteNotAllowed), "{path}");
    }
    assert_eq!(kind("open", &["notebook/design.snxnbk", "r"]), None);
}

#[test]
fn os_open_flags_that_write_are_writes() {
    // O_WRONLY and O_RDWR are 1 and 2 everywhere.
    for flags in ["1", "2", "65"] {
        let access = classify("open", &args(&["README.md", "None", flags]));
        let write = matches!(access, Some(Access::File { write: true, .. }));
        assert!(write, "flags {flags}");
    }
    let read = classify("open", &args(&["README.md", "None", "0"]));
    assert!(matches!(read, Some(Access::File { write: false, .. })));
    assert_eq!(
        kind("open", &["README.md", "None", "1"]),
        Some(RefusalKind::WriteNotAllowed)
    );
}

#[test]
fn both_paths_of_a_rename_link_or_copy_are_checked() {
    let cases = [
        (
            "os.rename",
            ["notebook/cell-output/a.csv", "../elsewhere/a.csv"],
        ),
        (
            "os.rename",
            ["notebook/cell-output/a.csv", "notebook/design.snxnbk"],
        ),
        (
            "os.rename",
            ["notebook/cell-output/a.csv", "notebook/a.csv"],
        ),
        (
            "os.link",
            ["power.snxsch", "notebook/cell-output/power.txt"],
        ),
        ("os.symlink", ["/etc/passwd", "notebook/cell-output/passwd"]),
        (
            "shutil.copyfile",
            ["notebook/cell-output/a.csv", "power.snxsch"],
        ),
        (
            "shutil.copyfile",
            ["/etc/passwd", "notebook/cell-output/passwd"],
        ),
        (
            "shutil.copyfile",
            ["power.snxsch", "notebook/power-copy.txt"],
        ),
    ];
    for (event, [first, second]) in cases {
        assert!(
            kind(event, &[first, second]).is_some(),
            "{event} {first} {second}"
        );
    }
    assert_eq!(
        kind(
            "os.rename",
            &["notebook/cell-output/a.csv", "notebook/cell-output/b.csv"]
        ),
        None
    );
    assert_eq!(
        kind(
            "shutil.copyfile",
            &["power.snxsch", "notebook/cell-output/power-copy.txt"]
        ),
        None,
        "reading a document to copy it is a read"
    );
}

#[test]
fn native_code_is_refused_unless_it_is_the_runtimes_own() {
    for module in [
        "ctypes",
        "ctypes.util",
        "_ctypes",
        "cffi",
        "_cffi_backend",
        "_testcapi",
        "_xxsubinterpreters",
        "_interpreters",
    ] {
        assert_eq!(
            kind("import", &[module, "None"]),
            Some(RefusalKind::NativeCode),
            "{module}"
        );
    }
    for event in ["ctypes.dlopen", "ctypes.dlsym", "os.add_dll_directory"] {
        assert_eq!(
            kind(event, &["x"]),
            Some(RefusalKind::NativeCode),
            "{event}"
        );
    }
    let outside = "/work/buck-3v3/notebook/evil.cpython-312-x86_64-linux-gnu.so";
    assert_eq!(
        kind("import", &["evil", outside]),
        Some(RefusalKind::NativeCode)
    );
    let own = "/opt/signex/python/lib/numpy/_core/_multiarray_umath.so";
    assert_eq!(
        kind("import", &["numpy._core._multiarray_umath", own]),
        None
    );
    assert_eq!(
        kind(
            "import",
            &["json", "/opt/signex/python/lib/json/__init__.py"]
        ),
        None
    );
    assert!(is_native_file("x.PYD") && is_native_file("x.dll") && !is_native_file("x.py"));
    let refusal = policy()
        .check(&Access::NativeCode {
            call: "import ctypes".into(),
            path: None,
        })
        .unwrap_err();
    assert_eq!(
        refusal.error_text(),
        "PermissionError: cells cannot load native code."
    );
    assert!(SANDBOX_RULE.contains("load native code"));
}

#[test]
fn windows_verbatim_unc_and_drive_forms_are_read_as_their_plain_form() {
    let p = SandboxPolicy::new("\\\\?\\C:\\Work\\buck-3v3");
    let check = |path: &str, write: bool| {
        p.check(&Access::File {
            call: "open".into(),
            path: path.into(),
            write,
        })
        .err()
        .map(|refusal| refusal.kind)
    };
    // Cells write only under notebook/cell-output (Caner, 2026-11-28).
    assert_eq!(
        check("C:\\Work\\buck-3v3\\notebook\\cell-output\\x.csv", true),
        None
    );
    assert_eq!(
        check("\\\\?\\c:\\Work\\buck-3v3\\power.snxsch", false),
        None
    );
    let outside = [
        "\\\\server\\share\\x.csv",
        "\\\\?\\UNC\\server\\share\\x.csv",
        "\\\\.\\C:\\Windows\\win.ini",
        "D:\\Work\\buck-3v3\\x.csv",
        "C:x.csv",
        "C:\\Work\\buck-3v3\\..\\other\\x.csv",
    ];
    for path in outside {
        assert_eq!(
            check(path, false),
            Some(RefusalKind::OutsideProject),
            "{path}"
        );
    }
}

#[test]
fn every_project_folder_asks_once_on_its_first_run() {
    let mut answers = TrustAnswers::default();
    let project = "/work/buck-3v3";
    let own = "/work/buck-3v3/notebook/design.snxnbk";
    let shared = "/downloads/review/design.snxnbk";
    let none = TrustSession::default();
    let cells = &cells_inputs();
    assert_eq!(
        answers.to_run(own, project, cells, none),
        (Trust::Unasked, Some(TrustQuestion::Project))
    );
    assert_eq!(
        answers.to_run(shared, project, cells, none),
        (Trust::Unasked, Some(TrustQuestion::Notebook)),
        "the notebook's question comes first"
    );
    answers.record_project(project, cells, true);
    assert_eq!(
        answers.to_run(own, project, cells, none),
        (Trust::Trusted, None)
    );
    assert_eq!(
        answers.to_run(shared, project, cells, none).1,
        Some(TrustQuestion::Notebook),
        "a trusted folder does not trust a notebook from outside it"
    );
    answers.record(shared, true);
    assert_eq!(
        answers.to_run(shared, project, cells, none),
        (Trust::Trusted, None)
    );
    answers.record_project(project, cells, false);
    assert_eq!(
        answers.to_run(own, project, cells, none),
        (Trust::Refused, None)
    );
    answers.forget_project(project);
    assert_eq!(answers.project_trust(project, cells), Trust::Unasked);
    let kept: TrustAnswers =
        serde_json::from_value(serde_json::to_value(&answers).unwrap()).unwrap();
    assert_eq!(kept, answers);
}

#[test]
fn an_answer_for_this_session_stands_before_a_kept_one() {
    let mut answers = TrustAnswers::default();
    let project = "/work/buck-3v3";
    let own = "/work/buck-3v3/notebook/design.snxnbk";
    let shared = "/downloads/review/design.snxnbk";
    let once = TrustSession {
        notebook: Some(true),
        project: Some(true),
    };
    assert_eq!(
        answers.to_run(shared, project, &cells_inputs(), once),
        (Trust::Trusted, None)
    );
    let dont = TrustSession {
        notebook: None,
        project: Some(false),
    };
    answers.record_project(project, &cells_inputs(), true);
    assert_eq!(
        answers.to_run(own, project, &cells_inputs(), dont),
        (Trust::Refused, None)
    );
    let refused_notebook = TrustSession {
        notebook: Some(false),
        project: None,
    };
    answers.record(shared, true);
    assert_eq!(
        answers.to_run(shared, project, &cells_inputs(), refused_notebook),
        (Trust::Refused, None)
    );
    assert_eq!(
        answers,
        {
            let mut kept = TrustAnswers::default();
            kept.record_project(project, &cells_inputs(), true);
            kept.record(shared, true);
            kept
        },
        "a session answer is never kept"
    );
}

#[test]
fn run_writes_a_label_into_an_unlabelled_cell() {
    let text = "= A\n\
                #python[```python\nprint(1)\n```]\n\
                #python(label: \"cell-1\")[```python\nprint(2)\n```]\n\
                #python()[```python\nprint(3)\n```]\n\
                #python(echo: true)[```python\nprint(4)\n```]\n";
    let taken = BTreeSet::from(["cell-2".to_string()]);
    let edit = label_unlabelled(text, None, &taken).expect("three need one");
    assert_eq!(edit.labels, ["cell-3", "cell-4", "cell-5"]);
    assert!(
        edit.text
            .contains("#python(label: \"cell-3\")[```python\nprint(1)")
    );
    assert!(
        edit.text
            .contains("#python(label: \"cell-4\")[```python\nprint(3)")
    );
    assert!(
        edit.text
            .contains("#python(label: \"cell-5\", echo: true)[")
    );
    let (cells, _) = cells_in("design.snxnbk", &edit.text);
    assert_eq!(cells.len(), 4, "every cell runs now");
    assert_eq!(
        label_unlabelled(&edit.text, None, &taken),
        None,
        "nothing left"
    );
}

#[test]
fn run_cell_labels_only_the_cell_under_the_cursor() {
    let text = "#python[```python\nprint(1)\n```]\n\n#python[```python\nprint(2)\nprint(3)\n```]\n";
    let edit = label_unlabelled(text, Some(7), &BTreeSet::new()).expect("line 7 is in cell two");
    assert_eq!(edit.labels, ["cell-1"]);
    assert!(edit.text.starts_with("#python[```python\nprint(1)"));
    assert!(
        edit.text
            .contains("#python(label: \"cell-1\")[```python\nprint(2)")
    );
    assert_eq!(
        label_unlabelled(text, Some(4), &BTreeSet::new()),
        None,
        "line 4 is in none"
    );
}

#[test]
fn the_runtime_resolves_only_the_path_arguments() {
    use crate::cell::{path_positions, rules_on};
    assert_eq!(path_positions("open"), &[0]);
    assert_eq!(path_positions("os.rename"), &[0, 1]);
    assert_eq!(path_positions("shutil.copyfile"), &[0, 1]);
    assert_eq!(path_positions("import"), &[1]);
    assert!(path_positions("socket.connect").is_empty());
    for event in [
        "open",
        "os.remove",
        "socket.connect",
        "subprocess.Popen",
        "import",
        "ctypes.dlopen",
    ] {
        assert!(rules_on(event), "{event}");
    }
    for event in ["exec", "compile", "object.__getattr__", "sys.addaudithook"] {
        assert!(!rules_on(event), "{event}");
    }
}

#[test]
fn walking_the_heap_for_the_wrapped_loader_is_refused() {
    for event in ["gc.get_objects", "gc.get_referrers", "gc.get_referents"] {
        assert_eq!(kind(event, &[]), Some(RefusalKind::NativeCode), "{event}");
    }
}

#[test]
fn a_policy_is_made_again_from_its_roots() {
    let policy = policy();
    let again = SandboxPolicy::from_roots(policy.roots());
    assert_eq!(again, policy);
    assert_eq!(policy.roots().project, "/work/buck-3v3");
    assert_eq!(policy.roots().read_only, ["/opt/signex/python"]);
}
