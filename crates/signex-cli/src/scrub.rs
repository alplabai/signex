//! What an attached run may see of the running app's answer (#1924). The app
//! answers a query across every project it has open; this run may only see
//! the documents inside its own folders, so the CLI, which owns the policy,
//! filters the answer before it prints it: an object that names a file outside
//! them is dropped, and so is the object that holds it (an element whose
//! document is outside is dropped, a `resolve` of such an id answers
//! "unknown", as for an id that does not exist).

use std::path::{Component, Path};

use serde_json::{Map, Value, json};
use signex_app::command::catalog::{
    CommandMetadata, PathKey, PathShape, all_command_ids, metadata_for_str,
};
use signex_commands::agent::Event;
use signex_types::lexical_path::resolve_declared;

/// Whether a listed object may be shown, given what is inside.
type Judge = fn(&Map<String, Value>, &dyn Fn(&str) -> bool) -> bool;

/// [`scrub_command`] for an answer whose command is not known to the caller:
/// the path keys of every catalog command together. Fail closed, so a key one
/// command declares is judged in every answer.
pub fn scrub_data(data: Value, inside: &dyn Fn(&str) -> bool) -> Option<Value> {
    let mut keys: Vec<PathKey> = Vec::new();
    for key in all_command_ids()
        .filter_map(metadata_for_str)
        .flat_map(|command| command.path_keys.iter().copied())
    {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    scrub_keys(&keys, data, inside)
}

/// `data`, the answer of `command`, without what names a document or file
/// `inside` does not accept, or `None` when the answer itself is such a
/// document or element. Only the keys the command's catalog row declares in
/// `path_keys` are judged; everything else is the answer's own data and is
/// left whole: a `path` inside an undeclared key (an instance path) is not a
/// file. `document_info` answers each library's `path` resolved and has it
/// judged like a sheet's; `project_settings` answers it as stored and has it
/// judged where it resolves (see [`library_ok`]).
pub fn scrub_command(
    command: &CommandMetadata,
    data: Value,
    inside: &dyn Fn(&str) -> bool,
) -> Option<Value> {
    scrub_keys(command.path_keys, data, inside)
}

/// What the declared `keys` of `data` hold, kept only if inside. A `count`
/// beside exactly one `Documents` or `Elements` list is recomputed.
fn scrub_keys(keys: &[PathKey], data: Value, inside: &dyn Fn(&str) -> bool) -> Option<Value> {
    let Value::Object(mut map) = data else {
        return Some(data);
    };
    for PathKey { key, shape } in keys {
        let judged: Option<Judge> = match shape {
            PathShape::Document => Some(document_ok),
            PathShape::Element => Some(element_ok),
            _ => None,
        };
        if let (Some(keep), Some(Value::Object(object))) = (judged, map.get(*key))
            && !keep(object, inside)
        {
            return None;
        }
    }
    // The folder a stored library path is read against: the answer's own
    // project file's.
    let project_dir = map
        .get("project")
        .and_then(Value::as_str)
        .and_then(|project| Path::new(project).parent())
        .map(Path::to_path_buf);
    // Fail closed: a listed document or element is kept only if it says whose
    // it is, and what it says is then proven.
    for PathKey { key, shape } in keys {
        let Some(Value::Array(items)) = map.get_mut(*key) else {
            continue;
        };
        match shape {
            PathShape::Documents | PathShape::Sheets => items.retain(|item| {
                item.as_object()
                    .is_some_and(|object| document_ok(object, inside))
            }),
            PathShape::Elements => items.retain(|item| {
                item.as_object()
                    .is_some_and(|object| element_ok(object, inside))
            }),
            PathShape::Files => items.retain(|item| item.as_str().is_some_and(inside)),
            PathShape::Libraries => {
                items.retain(|item| library_ok(item, project_dir.as_deref(), inside));
            }
            PathShape::Document | PathShape::Element => {}
        }
    }
    let listed = keys
        .iter()
        .filter(|path| matches!(path.shape, PathShape::Documents | PathShape::Elements))
        .filter_map(|path| map.get(path.key).and_then(Value::as_array))
        .map(Vec::len)
        .collect::<Vec<_>>();
    if let ([len], true) = (
        listed.as_slice(),
        map.get("count").is_some_and(Value::is_number),
    ) {
        map.insert("count".into(), json!(len));
    }
    Some(Value::Object(map))
}

/// An element is shown only if its `document` is.
fn element_ok(element: &Map<String, Value>, inside: &dyn Fn(&str) -> bool) -> bool {
    element
        .get("document")
        .and_then(Value::as_object)
        .is_some_and(|document| document_ok(document, inside))
}

/// Whether an object that names a document may be shown. It must say whose it
/// is, by a `path` key: a string is inside if that path is; a null (a sheet
/// never saved) is shown only if the project that owns it (`project.path`) is
/// inside. A `project` it names must be inside too. With no proof it is hidden.
fn document_ok(document: &Map<String, Value>, inside: &dyn Fn(&str) -> bool) -> bool {
    let project = document
        .get("project")
        .and_then(|project| project.get("path"))
        .and_then(Value::as_str);
    let own = match document.get("path") {
        Some(Value::String(path)) => inside(path),
        Some(_) => project.is_some_and(inside),
        None => false,
    };
    own && project.is_none_or(inside)
}

/// Whether a library object may be shown. Its `path` is as the project stores
/// it and is judged where the app resolves it: an absolute one as it is, a
/// relative one against the project's folder `dir` only when its `kind` is
/// `project_local` ([`resolve_declared`]; the app reads a relative shared or
/// global one from its working folder, `ProjectData::resolve_library_path`).
/// Fail closed: a path that does not resolve to an absolute one with no `..`
/// left (no `path`, an empty one, a relative one of another kind or with no
/// project folder) is hidden.
fn library_ok(library: &Value, dir: Option<&Path>, inside: &dyn Fn(&str) -> bool) -> bool {
    let Some(stored) = library.get("path").and_then(Value::as_str) else {
        return false;
    };
    if stored.is_empty() {
        return false;
    }
    let project_local = library.get("kind").and_then(Value::as_str) == Some("project_local");
    let base = dir.filter(|_| project_local).unwrap_or(Path::new(""));
    let resolved = resolve_declared(base, Path::new(stored));
    resolved.is_absolute()
        && !resolved
            .components()
            .any(|part| part == Component::ParentDir)
        && resolved.to_str().is_some_and(inside)
}

/// The files a `changed` list names that `inside` accepts.
pub fn scrub_changed(changed: Vec<String>, inside: &dyn Fn(&str) -> bool) -> Vec<String> {
    changed.into_iter().filter(|path| inside(path)).collect()
}

/// The `events` of a reply whose document `inside` accepts, by the rule of
/// [`scrub_changed`]. Fail closed: a document whose path is not text is left
/// out.
pub(crate) fn scrub_events(events: Vec<Event>, inside: &dyn Fn(&str) -> bool) -> Vec<Event> {
    events
        .into_iter()
        .filter(|event| {
            let path = event.document_path();
            path.as_deref().and_then(Path::to_str).is_some_and(inside)
        })
        .collect()
}

/// What a refusal says when its text names a file outside the run's folders.
pub(crate) const OUTSIDE_REASON: &str =
    "the answer names files outside the folders this run may use";

/// `reason`, the app's free text, kept only when every path it holds can be
/// judged whole: the same generic refusal a scrubbed answer gets otherwise, so
/// an error reason cannot show where another project's library is (#3568).
/// Fail closed: the app quotes a path in backticks (spaces and all), so a
/// backticked span is one path, accepted only if absolute and `inside`; path-like
/// text anywhere else cannot be parsed whole and replaces the reason.
pub(crate) fn scrub_reason(
    reason: Option<String>,
    inside: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let text = reason?;
    let pieces: Vec<&str> = text.split('`').collect();
    let judged = pieces.iter().enumerate().all(|(index, piece)| {
        // An odd piece with a backtick after it is a closed span; an unclosed
        // tail is plain text.
        let quoted = index % 2 == 1 && index + 1 < pieces.len();
        !names_a_path(piece) || (quoted && is_absolute(piece) && inside(piece))
    });
    Some(if judged {
        text
    } else {
        OUTSIDE_REASON.to_string()
    })
}

/// Whether `text` holds anything path-like: a `/` or `\` (which also covers
/// `~/`, `\\server\share` and relative paths), a drive prefix (`C:`) or a
/// `file:` scheme.
fn names_a_path(text: &str) -> bool {
    if text.contains(['/', '\\']) {
        return true;
    }
    let bytes = text.as_bytes();
    (0..bytes.len()).any(|at| {
        let word_start = at == 0 || !bytes[at - 1].is_ascii_alphanumeric();
        word_start
            && ((bytes[at].is_ascii_alphabetic() && bytes.get(at + 1) == Some(&b':'))
                || bytes[at..]
                    .get(..5)
                    .is_some_and(|head| head.eq_ignore_ascii_case(b"file:")))
    })
}

/// `/dir`, `C:\dir` or `C:/dir`: a path that needs no base to be read. A UNC
/// start (`//` or `\\`) is not one.
fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    let rooted = match bytes {
        [b'/', rest @ ..] => rest.first() != Some(&b'/'),
        [drive, b':', b'\\' | b'/', ..] => drive.is_ascii_alphabetic(),
        _ => false,
    };
    rooted && !path.starts_with("/\\")
}

/// The answer of `resolve` for an id that is not known.
pub(crate) fn unknown_id(id: &str) -> Value {
    json!({"found": false, "what": "unknown", "id": id})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inside(path: &str) -> bool {
        path.starts_with("/a/")
    }

    #[test]
    fn a_list_keeps_the_documents_inside_and_recounts() {
        let data = json!({"count": 3, "documents": [
            {"id": "1", "path": "/a/x.snxsch", "project": {"path": "/a/P.snxprj"}},
            {"id": "2", "path": "/b/y.snxsch"},
            {"id": "3", "path": "/a/z.snxsch", "project": {"path": "/b/Q.snxprj"}},
        ]});
        let kept = scrub_data(data, &inside).unwrap();
        assert_eq!(kept["count"], 1);
        assert_eq!(kept["documents"].as_array().unwrap().len(), 1);
        assert_eq!(kept["documents"][0]["id"], "1");
    }

    #[test]
    fn an_element_of_a_document_outside_is_dropped_and_not_loaded_is_filtered() {
        let element = |path: &str, text: &str| json!({"id": "e", "text": text, "document": {"id": "d", "path": path, "name": "n"}});
        let data = json!({"count": 2,
            "elements": [element("/a/x", "mine"), element("/b/y", "SECRET")],
            "not_loaded": ["/a/p", "/b/q"]});
        let kept = scrub_data(data, &inside).unwrap();
        assert_eq!(kept["count"], 1);
        assert_eq!(kept["elements"][0]["text"], "mine");
        assert_eq!(kept["not_loaded"], json!(["/a/p"]));
        assert!(!kept.to_string().contains("SECRET"));
    }

    #[test]
    fn an_answer_that_is_itself_outside_is_gone() {
        let outside = json!({"found": true, "what": "element",
            "element": {"id": "e", "document": {"path": "/b/y"}}});
        assert!(scrub_data(outside, &inside).is_none());
        let document = json!({"found": true, "what": "document", "document": {"path": "/b/y"}});
        assert!(scrub_data(document, &inside).is_none());
        let mine = json!({"found": true, "what": "document", "document": {"path": "/a/y"}});
        assert_eq!(scrub_data(mine.clone(), &inside), Some(mine));
        assert_eq!(unknown_id("u")["what"], "unknown");
    }

    /// The files a project's save writes are kept only when inside.
    #[test]
    fn a_projects_save_writes_are_filtered_to_what_is_inside() {
        let info = json!({"path": "/a/P.snxprj", "kind": "project",
            "save_writes": ["/a/libs/n.snxlib", "/b/theirs.snxlib", 7]});
        let kept = scrub_data(info, &inside).unwrap();
        assert_eq!(kept["save_writes"], json!(["/a/libs/n.snxlib"]));
    }

    /// An unsaved sheet has a null `path`: it is shown only if its project is
    /// proven inside; its elements say no project, so they are hidden.
    #[test]
    fn a_sheet_never_saved_is_shown_only_when_its_project_is_proven_inside() {
        let element = |text: &str| json!({"id": "e", "text": text, "document": {"id": "d", "path": null, "name": "n"}});
        let data = json!({"count": 4, "documents": [
            {"id": "mine", "path": null, "project": {"path": "/a/P.snxprj"}},
            {"id": "theirs", "path": null, "project": {"path": "/b/Q.snxprj"}},
            {"id": "loose", "path": null, "project": null},
            {"id": "nokey"},
        ]});
        let kept = scrub_data(data, &inside).unwrap();
        assert_eq!(kept["count"], 1);
        assert_eq!(kept["documents"][0]["id"], "mine");

        let elements = json!({"count": 2, "elements": [element("SECRET"), json!({"id": "x"})],
            "not_loaded": []});
        let kept = scrub_data(elements, &inside).unwrap();
        assert_eq!(kept["count"], 0);
        assert!(!kept.to_string().contains("SECRET"));
        let unsaved = json!({"found": true, "what": "element", "element": element("SECRET")});
        assert!(scrub_data(unsaved, &inside).is_none());
    }

    fn command(id: &str) -> &'static CommandMetadata {
        metadata_for_str(id).expect("a catalog command")
    }

    /// #2959: the keys the scrub judges are declared on the catalog rows, and
    /// these are the rows that declare any (the keys the scrub judged before
    /// the catalog held them), and the two answers that name their document as
    /// an object without being listed then (#3516).
    #[test]
    fn the_catalog_declares_the_path_keys_the_scrub_judged_before() {
        let document = PathKey::document;
        let sheets = PathKey::sheets("sheets");
        let expected: Vec<(&str, Vec<PathKey>)> = vec![
            ("list_documents", vec![PathKey::documents("documents")]),
            (
                "document_info",
                vec![
                    document("project"),
                    sheets,
                    PathKey::files("save_writes"),
                    // #4054: the libraries a project declares.
                    PathKey::sheets("libraries"),
                ],
            ),
            (
                "resolve",
                vec![document("document"), PathKey::element("element")],
            ),
            (
                "find_items",
                vec![
                    PathKey::documents("documents"),
                    PathKey::elements("elements"),
                    PathKey::files("not_loaded"),
                ],
            ),
            ("read_document", vec![document("document")]),
            ("render_view", vec![document("document")]),
            ("query_provenance", vec![document("document")]),
            ("apply_edits", vec![sheets]),
            ("revert", vec![sheets]),
            ("relink_image", vec![sheets]),
            (
                "project_settings",
                // #4054: the libraries the project declares, as stored.
                vec![sheets, PathKey::libraries("libraries")],
            ),
            // #3568: the library every library row answers names.
            ("query_library", vec![document("library")]),
            ("library_add_row", vec![document("library")]),
            ("library_set_row", vec![document("library")]),
            ("library_remove_row", vec![document("library")]),
            ("library_set_state", vec![document("library")]),
            ("library_set_part", vec![document("library")]),
        ];
        let mut declared: Vec<(&str, Vec<PathKey>)> = all_command_ids()
            .filter(|id| !command(id).path_keys.is_empty())
            .map(|id| (id, command(id).path_keys.to_vec()))
            .collect();
        declared.sort_by_key(|(id, _)| *id);
        let mut expected = expected;
        expected.sort_by_key(|(id, _)| *id);
        assert_eq!(declared, expected);
    }

    /// A command's answer is judged by its own declared keys: `list_documents`
    /// filters `documents`, and leaves a key only another command declares.
    #[test]
    fn a_command_scrubs_only_the_keys_its_row_declares() {
        let data = json!({"count": 2, "documents": [
            {"id": "1", "path": "/a/x.snxsch"},
            {"id": "2", "path": "/b/y.snxsch"},
        ], "sheets": [{"path": "/b/z"}]});
        let kept = scrub_command(command("list_documents"), data.clone(), &inside).unwrap();
        assert_eq!(kept["count"], 1);
        assert_eq!(kept["documents"].as_array().unwrap().len(), 1);
        // `sheets` is not a key of this command: left whole.
        assert_eq!(kept["sheets"], data["sheets"]);
        // A command that declares none leaves everything whole.
        let own = json!({"documents": [{"path": "/b/y"}], "element": {"id": "e"}});
        assert_eq!(
            scrub_command(command("save_all"), own.clone(), &inside),
            Some(own)
        );
    }

    /// `resolve` declares `document` and `element`: an answer outside is gone;
    /// `document_info` judges `project` and filters the save writes and sheets.
    #[test]
    fn declared_object_keys_drop_the_answer_and_declared_lists_are_filtered() {
        let outside = json!({"found": true, "what": "document", "document": {"path": "/b/y"}});
        assert!(scrub_command(command("resolve"), outside, &inside).is_none());
        let info = json!({"path": "/a/x", "project": {"path": "/b/Q.snxprj"}});
        assert!(scrub_command(command("document_info"), info, &inside).is_none());
        let project = json!({"path": "/a/P.snxprj", "project": null,
            "sheets": [{"path": "/a/s"}, {"path": "/b/s"}],
            "save_writes": ["/a/l", "/b/l"]});
        let kept = scrub_command(command("document_info"), project, &inside).unwrap();
        assert_eq!(kept["sheets"], json!([{"path": "/a/s"}]));
        assert_eq!(kept["save_writes"], json!(["/a/l"]));
    }

    /// #3516: `render_view` with no `document` draws the person's active tab,
    /// which may be another open project's: an answer naming a document
    /// outside, or a project outside, is gone; this run's drawing is whole.
    #[test]
    fn a_render_of_a_document_outside_is_gone() {
        let render = |path: &str, project: &str| {
            json!({"document": {"id": "d", "path": path, "kind": "schematic",
                "project": {"path": project}},
                "media_type": "image/png", "png_base64": "SECRET"})
        };
        let meta = command("render_view");
        assert!(scrub_command(meta, render("/b/y.snxsch", "/b/Q.snxprj"), &inside).is_none());
        assert!(scrub_command(meta, render("/a/y.snxsch", "/b/Q.snxprj"), &inside).is_none());
        let mine = render("/a/y.snxsch", "/a/P.snxprj");
        assert_eq!(scrub_command(meta, mine.clone(), &inside), Some(mine));
    }

    /// #3568: project A is attached and project B is open in the same app.
    /// Every library row's answer for B's library is gone, for A's it stays
    /// whole, and the scrub also drops the answer when run without the row
    /// (the fail-closed form).
    #[test]
    fn a_library_row_answer_of_another_projects_library_is_dropped() {
        let answer = |path: &str| {
            json!({
                "library": {"id": "1", "name": "parts", "path": path},
                "count": 1,
                "rows": [{"id": "r", "internal_pn": "SECRET-PN"}],
            })
        };
        for id in [
            "query_library",
            "library_add_row",
            "library_set_row",
            "library_remove_row",
            "library_set_state",
            "library_set_part",
        ] {
            let own = answer("/a/parts.snxlib");
            assert_eq!(
                scrub_command(command(id), own.clone(), &inside),
                Some(own),
                "{id}: the run's own library stays"
            );
            let other = answer("/b/parts.snxlib");
            assert!(
                scrub_command(command(id), other.clone(), &inside).is_none(),
                "{id}: another project's library is dropped"
            );
            assert!(scrub_data(other, &inside).is_none(), "{id}: fail closed");
        }
    }

    /// #3568: an error reason that names another project's library file is
    /// the generic refusal; one that names a file inside, or none, is kept.
    /// A library of B and a library that does not exist read alike.
    #[test]
    fn a_reason_naming_a_path_outside_is_the_generic_refusal() {
        let b = Some("library `/b/parts.snxlib` has no part `X-9`".to_string());
        assert_eq!(
            scrub_reason(b, &inside).as_deref(),
            Some(OUTSIDE_REASON),
            "a path outside"
        );
        let own = Some("library `/a/parts.snxlib` has no part `X-9`".to_string());
        assert_eq!(scrub_reason(own.clone(), &inside), own);
        let none = Some("library `0194` is not a library of the document's project".to_string());
        assert_eq!(scrub_reason(none.clone(), &inside), none);
        let windows = Some("cannot read C:\\other\\parts.snxlib.".to_string());
        assert_eq!(
            scrub_reason(windows, &inside).as_deref(),
            Some(OUTSIDE_REASON)
        );
        assert_eq!(scrub_reason(None, &inside), None);
    }

    /// #3568: the app quotes a path in backticks, spaces included; the span is
    /// judged whole.
    #[test]
    fn a_backticked_path_with_spaces_is_judged_whole() {
        let outside = Some("library `/b/my parts/a b.snxlib` has no part `X-9`".to_string());
        assert_eq!(
            scrub_reason(outside, &inside).as_deref(),
            Some(OUTSIDE_REASON)
        );
        let own = Some("library `/a/my parts/a b.snxlib` has no part `X-9`".to_string());
        assert_eq!(scrub_reason(own.clone(), &inside), own);
        // Text beside an accepted span that is path-like itself is not judged.
        let beside = Some("`/a/x.snxlib` and /b/y.snxlib".to_string());
        assert_eq!(
            scrub_reason(beside, &inside).as_deref(),
            Some(OUTSIDE_REASON)
        );
    }

    /// #3568: a path form that cannot be judged whole is the generic refusal,
    /// quoted or not.
    #[test]
    fn a_path_form_that_cannot_be_judged_is_the_generic_refusal() {
        for reason in [
            r"cannot read \\server\share\parts.snxlib",
            "cannot read `\\\\server\\share\\parts.snxlib`",
            "cannot read ~/x",
            "cannot read `~/x`",
            "cannot read file:///x",
            "cannot read `file:///x`",
            r"cannot read C:\x",
            "cannot read `C:\\x`",
            "cannot read ../x",
            "cannot read `../x`",
            "cannot read `a/x`",
            "cannot read `//a/x`",
            "cannot read `/a/x",
            "cannot read /a/x with `unclosed",
        ] {
            assert_eq!(
                scrub_reason(Some(reason.to_string()), &inside).as_deref(),
                Some(OUTSIDE_REASON),
                "{reason}"
            );
        }
    }

    /// #3568: a reason with nothing path-like reads as the app wrote it.
    #[test]
    fn a_reason_with_no_path_is_unchanged() {
        for reason in [
            "no document has the id",
            "library `0194` is not a library of the document's project",
            "operand `document`: expected a string, got `7`",
            "the profile: café is not a unit",
        ] {
            let text = Some(reason.to_string());
            assert_eq!(scrub_reason(text.clone(), &inside), text, "{reason}");
        }
    }

    /// `find_items` filters its not-loaded files and recounts its elements.
    #[test]
    fn find_items_filters_not_loaded_and_recounts() {
        let element = |path: &str| json!({"id": "e", "document": {"id": "d", "path": path}});
        let data = json!({"count": 2, "elements": [element("/a/x"), element("/b/y")],
            "not_loaded": ["/a/p", "/b/q"]});
        let kept = scrub_command(command("find_items"), data, &inside).unwrap();
        assert_eq!(kept["count"], 1);
        assert_eq!(kept["not_loaded"], json!(["/a/p"]));
    }

    /// The run's folder for the library cases: absolute on every host.
    fn run_folder() -> std::path::PathBuf {
        std::env::temp_dir().join("signex-scrub-run")
    }

    /// `project_settings` with the project file `project` and one library of
    /// `kind` at `stored`, scrubbed with `inside`: the libraries it keeps.
    fn scrubbed_libraries(
        project: &Path,
        kind: &str,
        stored: &str,
        inside: &dyn Fn(&str) -> bool,
    ) -> Value {
        let data = json!({"project": project.to_str().unwrap(),
            "libraries": [{"name": "l", "path": stored, "kind": kind}]});
        let kept = scrub_command(command("project_settings"), data, inside).unwrap();
        kept["libraries"].clone()
    }

    /// [`scrubbed_libraries`] of a `project_local` library, the project file
    /// in the run's folder, for a run that may use that folder.
    fn settings_libraries(stored: &str) -> Value {
        let folder = run_folder();
        let inside = |path: &str| Path::new(path).starts_with(&folder);
        scrubbed_libraries(&folder.join("P.snxprj"), "project_local", stored, &inside)
    }

    /// A relative project-local library inside the project's folder is
    /// shown, its path left as stored.
    #[test]
    fn a_relative_library_inside_the_project_folder_is_shown_as_stored() {
        let stored = json!([{"name": "l", "path": "libs/mine.snxlib", "kind": "project_local"}]);
        assert_eq!(settings_libraries("libs/mine.snxlib"), stored);
        let dotted = "./libs/../libs/mine.snxlib";
        assert_eq!(settings_libraries(dotted)[0]["path"], dotted);
    }

    /// The app reads a relative shared or global library from its working
    /// folder, not the project's: such a path is hidden even when it would
    /// lie inside the project folder.
    #[test]
    fn a_relative_library_that_is_not_project_local_is_hidden() {
        let folder = run_folder();
        let inside = |path: &str| Path::new(path).starts_with(&folder);
        let project = folder.join("P.snxprj");
        for kind in ["shared", "global"] {
            let kept = scrubbed_libraries(&project, kind, "libs/mine.snxlib", &inside);
            assert_eq!(kept, json!([]), "{kind}");
        }
        let absolute = folder.join("libs").join("mine.snxlib");
        let absolute = absolute.to_str().unwrap();
        let kept = scrubbed_libraries(&project, "shared", absolute, &inside);
        assert_eq!(kept[0]["path"], absolute);
    }

    /// A `../` path that leaves the project's folder is hidden.
    #[test]
    fn a_relative_library_that_leaves_the_project_folder_is_hidden() {
        assert_eq!(settings_libraries("../shared/theirs.snxlib"), json!([]));
        assert_eq!(settings_libraries("libs/../../theirs.snxlib"), json!([]));
        // A `..` left above the root is hidden whatever `inside` says.
        let root = std::env::temp_dir();
        let root = root.ancestors().last().unwrap().join("P.snxprj");
        let kept = scrubbed_libraries(&root, "project_local", "../x.snxlib", &|_| true);
        assert_eq!(kept, json!([]));
    }

    /// A relative project-local library of a project outside the run's
    /// folders resolves outside them and is hidden.
    #[test]
    fn a_library_of_a_project_outside_the_runs_folders_is_hidden() {
        let folder = run_folder();
        let inside = |path: &str| Path::new(path).starts_with(&folder);
        let project = std::env::temp_dir().join("elsewhere").join("Q.snxprj");
        let kept = scrubbed_libraries(&project, "project_local", "libs/x.snxlib", &inside);
        assert_eq!(kept, json!([]));
    }

    /// An absolute path is judged where it is: outside hidden (also when it
    /// names the run's folder and then leaves it), inside shown.
    #[test]
    fn an_absolute_library_is_judged_where_it_is() {
        let outside = std::env::temp_dir().join("elsewhere").join("t.snxlib");
        assert_eq!(settings_libraries(outside.to_str().unwrap()), json!([]));
        let leaving = run_folder().join("..").join("elsewhere").join("x.snxlib");
        assert_eq!(settings_libraries(leaving.to_str().unwrap()), json!([]));
        let inside = run_folder().join("libs").join("mine.snxlib");
        let inside = inside.to_str().unwrap();
        assert_eq!(settings_libraries(inside)[0]["path"], inside);
    }

    /// A path that cannot be resolved is hidden: none, an empty one, not a
    /// string, or a relative one with no project folder to read it against.
    #[test]
    fn a_library_path_that_cannot_be_resolved_is_hidden() {
        assert_eq!(settings_libraries(""), json!([]));
        let folder = run_folder();
        let inside = |path: &str| Path::new(path).starts_with(&folder);
        let data = json!({"project": folder.join("P.snxprj").to_str().unwrap(),
            "libraries": [{"name": "none", "kind": "project_local"},
                {"path": 7, "kind": "project_local"}, "libs/x.snxlib"]});
        let kept = scrub_command(command("project_settings"), data, &inside).unwrap();
        assert_eq!(kept["libraries"], json!([]));
        let unrooted = json!({"project": null,
            "libraries": [{"path": "libs/mine.snxlib", "kind": "project_local"}]});
        let kept = scrub_command(command("project_settings"), unrooted, &inside).unwrap();
        assert_eq!(kept["libraries"], json!([]));
        let relative_project = json!({"project": "P.snxprj",
            "libraries": [{"path": "libs/mine.snxlib", "kind": "project_local"}]});
        let kept = scrub_command(command("project_settings"), relative_project, &|_| true);
        assert_eq!(kept.unwrap()["libraries"], json!([]));
    }

    #[test]
    fn changed_keeps_only_files_inside() {
        let kept = scrub_changed(vec!["/a/x".into(), "/b/y".into()], &inside);
        assert_eq!(kept, ["/a/x"]);
    }

    #[test]
    fn events_keep_only_those_of_files_inside() {
        let event = |folder: &str| -> Event {
            serde_json::from_value(json!({
                "event": "document_changed",
                "document": {"root": "/", "names": [folder, "x"]},
                "collections": ["wires"],
                "cause": "edit",
            }))
            .expect("an event")
        };
        let in_a = |path: &str| Path::new(path).starts_with("/a");
        let kept = scrub_events(vec![event("a"), event("b")], &in_a);
        assert_eq!(kept, [event("a")]);
    }
}
