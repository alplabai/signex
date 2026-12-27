//! The checks a headless run and an attached run both make before a command
//! goes anywhere: each edit of an `apply_edits` call authorized as a command of
//! its own, and every `document` operand resolved by the app and confined.

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_app::command::catalog::OperandKind;
use signex_commands::agent::{
    edit_list_text, parse_documents, parse_edit_list, parse_expect_revisions, parse_revisions,
};

use crate::policy::{Approved, Policy};
use crate::protocol::Request;
use signex_app::keymap::capability::capability_of;

/// The files the `document` operands of `approved` name, resolved by the app
/// (`resolve`: an id or a path to the file it is held as, or the app's reason)
/// and each checked like a path operand (inside the allowed folders, no link
/// out, within the size cap). An operand that names no document is refused.
/// With `hide_path` a refusal does not name the file the app resolved: an
/// attached run asked about an id of another open project must not learn where
/// that project's file is.
pub fn named_document_paths(
    policy: &Policy,
    roots: &[PathBuf],
    approved: &Approved,
    hide_path: bool,
    mut resolve: impl FnMut(&str) -> Result<PathBuf, String>,
) -> Result<Vec<PathBuf>, String> {
    let writes = capability_of(approved.meta).is_some_and(|capability| capability.writes_files());
    let mut paths = Vec::new();
    let mut named: Vec<(&str, String)> = Vec::new();
    for (name, text) in &approved.operands {
        let is_document = approved
            .meta
            .operands
            .iter()
            .any(|operand| operand.name == *name && operand.kind == OperandKind::Document);
        if is_document {
            named.push((name, text.clone()));
        } else if name == "expect_revisions"
            && matches!(
                approved.command.as_str(),
                "apply_edits" | "restore_revisions"
            )
        {
            // The keys of a cross-sheet call's revisions name documents too,
            // and so do a restore's (#3931).
            let keys = parse_expect_revisions(text)?;
            named.extend(
                keys.into_iter()
                    .map(|(document, _)| (name.as_str(), document)),
            );
        } else if name == "documents" && approved.command.as_str() == "revert" {
            // A revert moves every sheet of its group, so each is named and
            // confined like the `document` operand (#2178).
            let list = parse_documents(text)?;
            named.extend(list.into_iter().map(|document| (name.as_str(), document)));
        } else if name == "revisions" && approved.command.as_str() == "restore_revisions" {
            // Every document a restore puts back is named and confined like
            // the `document` operand (#3894).
            let keys = parse_revisions(text)?;
            named.extend(
                keys.into_iter()
                    .map(|(document, _)| (name.as_str(), document)),
            );
        }
    }
    for (name, text) in &named {
        let path = resolve(text).map_err(|why| format!("operand `{name}`: {why}"))?;
        policy.check_resolved(&path, roots, writes).map_err(|why| {
            if hide_path {
                format!(
                    "operand `{name}`: the document it names is not inside the folders \
                         this run may use (--allow-path adds one)"
                )
            } else {
                format!("operand `{name}`: {why}")
            }
        })?;
        paths.push(path);
    }
    Ok(paths)
}

/// The commands whose `sheets` list a project's sheets, not the sheets an
/// edit changed: they are judged by the run's folders, not by the names in
/// the call, which names only the project file (#4186, #4187).
pub(crate) const PROJECT_SHEET_LISTS: &[&str] = &["document_info", "project_settings"];

/// Keep, in the `sheets` list of an answer of `command`, only the entries
/// for documents this call named itself (`named`, already confined),
/// compared by full resolved path (`path`, as the app holds the sheet): the
/// answer never lists a sheet outside the run's folders, whatever the app says,
/// and a same-named file in another folder is not one the call named. Fail
/// closed: an entry with no `path`, or none named, is dropped. The same
/// holds for the other sheets each edit of `edit_steps` lists (#4132). A
/// command of [`PROJECT_SHEET_LISTS`] keeps instead every entry whose `path`
/// is `inside` the run's folders; any other command, one added later
/// included, keeps only the named ones.
pub(crate) fn scrub_sheets(
    command: &str,
    data: &mut Value,
    named: &[PathBuf],
    inside: &dyn Fn(&str) -> bool,
) {
    if let Some(Value::Array(steps)) = data.get_mut("edit_steps") {
        for step in steps {
            if let Some(Value::Array(sheets)) = step.get_mut("sheets") {
                keep_named(sheets, named);
            }
        }
    }
    let Some(Value::Array(sheets)) = data.get_mut("sheets") else {
        return;
    };
    if PROJECT_SHEET_LISTS.contains(&command) {
        sheets.retain(|entry| entry["path"].as_str().is_some_and(inside));
    } else {
        keep_named(sheets, named);
    }
}

/// Keep the entries of `sheets` whose `path` is one of `named`.
fn keep_named(sheets: &mut Vec<Value>, named: &[PathBuf]) {
    sheets.retain(|entry| {
        entry["path"]
            .as_str()
            .is_some_and(|path| named.iter().any(|named| named == Path::new(path)))
    });
}

/// Authorize every edit of `approved` (an `apply_edits` call; any other
/// command has none) like a command of its own (not `gui_only`, the `edit`
/// capability held, every path operand confined and still the same path), then
/// write the edit list back with the checked paths. `resolve` is the last
/// check of an edit, made on its authorized form: a headless run resolves the
/// `document` operands through its app there.
pub fn authorize_edits(
    policy: &Policy,
    base: &Path,
    roots: &[PathBuf],
    approved: &mut Approved,
    mut resolve: impl FnMut(&Approved) -> Result<(), String>,
) -> Result<(), String> {
    if approved.command.as_str() != "apply_edits" {
        return Ok(());
    }
    let Some(at) = approved
        .operands
        .iter()
        .position(|(name, _)| name == "edits")
    else {
        return Ok(());
    };
    let mut edits = parse_edit_list(&approved.operands[at].1)?;
    for (index, edit) in edits.iter_mut().enumerate() {
        let why = |reason: String| format!("edit {} (`{}`): {reason}", index + 1, edit.id);
        let request = Request {
            id: edit.id.clone(),
            operands: edit.operands.clone(),
        };
        let checked = policy.authorize(&request, base, roots).map_err(&why)?;
        policy.recheck(&checked, roots).map_err(&why)?;
        resolve(&checked).map_err(&why)?;
        edit.operands = checked.operands;
    }
    approved.operands[at].1 = edit_list_text(&edits);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::confine::canonical;
    use crate::input::Limits;
    use crate::protocol::request_from_args;
    use serde_json::json;
    use signex_app::keymap::capability::Capability;

    fn policy() -> Policy {
        Policy {
            mode: signex_app::keymap::permission::AgentPermissionMode::AutoEdit,
            capabilities: Capability::DEFAULT.into_iter().collect(),
            allow_paths: Vec::new(),
            limits: Limits::default(),
        }
    }

    /// A revert as the run approves it, naming `documents` besides `document`.
    fn revert(policy: &Policy, roots: &[PathBuf], documents: &[&Path]) -> Approved {
        let list = json!(
            documents
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
        );
        let args: Vec<String> = vec![
            format!("document={}", documents[0].display()),
            "group=1".into(),
            format!("documents={list}"),
        ];
        let request = request_from_args("revert", &args).unwrap();
        policy
            .authorize(&request, &roots[0], roots)
            .expect("the request is well formed")
    }

    /// #2178: a revert moves every sheet of its group, so each entry of
    /// `documents` is confined like the `document` operand: a run whose folders
    /// exclude sheet B cannot name it, and so cannot revert a group spanning it.
    #[test]
    fn every_sheet_a_revert_names_is_confined_to_the_runs_folders() {
        let (inside, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = canonical(inside.path()).unwrap();
        let a = root.join("a.snxsch");
        let b = canonical(outside.path()).unwrap().join("b.snxsch");
        for file in [&a, &b] {
            std::fs::write(file, "x").unwrap();
        }
        let roots = vec![root];
        let policy = policy();
        let resolve = |text: &str| Ok(PathBuf::from(text));

        let both = revert(&policy, &roots, &[&a, &b]);
        let refused = named_document_paths(&policy, &roots, &both, true, resolve).unwrap_err();
        assert!(refused.contains("operand `documents`"), "{refused}");
        assert!(!refused.contains("b.snxsch"), "{refused}");

        let only_a = revert(&policy, &roots, &[&a]);
        let named = named_document_paths(&policy, &roots, &only_a, true, resolve).unwrap();
        assert_eq!(named, [a.clone(), a]);
    }

    /// A restore as the run approves it: `document` and every document of
    /// `revisions`, each at revision 1.
    fn restore(policy: &Policy, roots: &[PathBuf], documents: &[&Path]) -> Approved {
        let revisions: serde_json::Map<String, Value> = documents
            .iter()
            .map(|p| (p.display().to_string(), json!(1)))
            .collect();
        let args: Vec<String> = vec![
            format!("document={}", documents[0].display()),
            format!("revisions={}", Value::Object(revisions)),
        ];
        let request = request_from_args("restore_revisions", &args).unwrap();
        policy
            .authorize(&request, &roots[0], roots)
            .expect("the request is well formed")
    }

    /// #3894: a restore puts back every document of `revisions`, so each is
    /// confined like the `document` operand: a run whose folders exclude
    /// sheet B cannot name it, and so cannot put it back.
    #[test]
    fn every_document_a_restore_names_is_confined_to_the_runs_folders() {
        let (inside, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = canonical(inside.path()).unwrap();
        let a = root.join("a.snxsch");
        let b = canonical(outside.path()).unwrap().join("b.snxsch");
        for file in [&a, &b] {
            std::fs::write(file, "x").unwrap();
        }
        let roots = vec![root];
        let policy = policy();
        let resolve = |text: &str| Ok(PathBuf::from(text));

        let both = restore(&policy, &roots, &[&a, &b]);
        let refused = named_document_paths(&policy, &roots, &both, true, resolve).unwrap_err();
        assert!(refused.contains("operand `revisions`"), "{refused}");
        assert!(!refused.contains("b.snxsch"), "{refused}");

        let only_a = restore(&policy, &roots, &[&a]);
        let named = named_document_paths(&policy, &roots, &only_a, true, resolve).unwrap();
        assert_eq!(named, [a.clone(), a]);
    }

    /// A restore of sheet A whose `expect_revisions` names `expected`, as the
    /// run approves it.
    fn restore_expecting(
        policy: &Policy,
        roots: &[PathBuf],
        a: &Path,
        expected: &Path,
    ) -> Approved {
        let args: Vec<String> = vec![
            format!("document={}", a.display()),
            format!("revisions={}", json!({ a.display().to_string(): 1 })),
            format!(
                "expect_revisions={}",
                json!({ expected.display().to_string(): 1 })
            ),
        ];
        let request = request_from_args("restore_revisions", &args).unwrap();
        policy
            .authorize(&request, &roots[0], roots)
            .expect("the request is well formed")
    }

    /// #3931: the keys of a restore's `expect_revisions` are confined as its
    /// `revisions` keys are: a sheet outside the run's folders is refused
    /// without being named.
    #[test]
    fn every_document_a_restore_expects_is_confined_to_the_runs_folders() {
        let (inside, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = canonical(inside.path()).unwrap();
        let a = root.join("a.snxsch");
        let b = canonical(outside.path()).unwrap().join("b.snxsch");
        for file in [&a, &b] {
            std::fs::write(file, "x").unwrap();
        }
        let roots = vec![root];
        let policy = policy();
        let resolve = |text: &str| Ok(PathBuf::from(text));

        let outside_key = restore_expecting(&policy, &roots, &a, &b);
        let refused =
            named_document_paths(&policy, &roots, &outside_key, true, resolve).unwrap_err();
        assert!(refused.contains("operand `expect_revisions`"), "{refused}");
        assert!(!refused.contains("b.snxsch"), "{refused}");

        let inside_key = restore_expecting(&policy, &roots, &a, &a);
        let named = named_document_paths(&policy, &roots, &inside_key, true, resolve).unwrap();
        assert_eq!(named, [a.clone(), a.clone(), a]);
    }

    /// The answer never lists a sheet the call did not name itself.
    #[test]
    fn the_sheets_of_an_answer_keep_only_the_documents_the_call_named() {
        // Paths from real folders, absolute on every OS.
        let (p, q, other) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        let text =
            |dir: &tempfile::TempDir, file: &str| dir.path().join(file).display().to_string();
        let named = [p.path().join("a.snxsch")];
        let mut data = json!({"reverted": true, "sheets": [
            {"document": "a.snxsch", "path": text(&p, "a.snxsch"), "revision": 3},
            {"document": "b.snxsch", "path": text(&q, "b.snxsch"), "revision": 9},
            // The same file name in a folder the call never named.
            {"document": "a.snxsch", "path": text(&other, "a.snxsch"), "revision": 5},
            {"document": "a.snxsch", "revision": 1},
        ]});
        let everywhere = |_: &str| true;
        scrub_sheets("revert", &mut data, &named, &everywhere);
        assert_eq!(
            data["sheets"],
            json!([{"document": "a.snxsch", "path": text(&p, "a.snxsch"), "revision": 3}])
        );
        let mut none = json!({"changed": false});
        scrub_sheets("revert", &mut none, &named, &everywhere);
        assert_eq!(none, json!({"changed": false}));
    }

    /// #4186, #4187: a project's sheet list keeps every sheet inside the
    /// run's folders, though the call named only the project file; a sheet
    /// outside them, or with no `path`, is dropped. `apply_edits`, `revert`
    /// and a command no list names still keep only the named sheets.
    #[test]
    fn a_project_sheet_list_keeps_the_sheets_inside_the_runs_folders() {
        let (run, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let text =
            |dir: &tempfile::TempDir, file: &str| dir.path().join(file).display().to_string();
        let named = [run.path().join("P.snxprj")];
        let inside = |path: &str| Path::new(path).starts_with(run.path());
        let sheets = json!({"sheets": [
            {"name": "main", "path": text(&run, "main.snxsch")},
            {"name": "power", "path": text(&run, "power.snxsch")},
            {"name": "shared", "path": text(&other, "shared.snxsch")},
            {"name": "unresolved", "file": "lost.snxsch"},
        ]});
        for command in PROJECT_SHEET_LISTS {
            let mut data = sheets.clone();
            scrub_sheets(command, &mut data, &named, &inside);
            assert_eq!(
                data["sheets"],
                json!([
                    {"name": "main", "path": text(&run, "main.snxsch")},
                    {"name": "power", "path": text(&run, "power.snxsch")},
                ]),
                "{command}"
            );
        }
        for command in ["apply_edits", "revert", "a_command_added_later"] {
            let mut data = sheets.clone();
            scrub_sheets(command, &mut data, &named, &inside);
            assert_eq!(data["sheets"], json!([]), "{command}");
        }
    }
}
