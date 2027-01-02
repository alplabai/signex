//! #3076: every writer of a project file (`.snxprj`) asks the document lease
//! hook. The writers are found by a source scan for the ways a project's
//! data is reached mutably or its saved file is patched, and each must be in
//! [`WRITERS`]: asked by named functions that call the hook, or exempt with
//! the reason. A new writer fails the scan until it is listed, so it cannot
//! skip the hook unseen. The behaviour of each family is tested next to it.

use std::path::Path;

/// How a writer is covered.
enum Writer {
    /// The functions `(file, fn)` that ask the hook before this change; each
    /// one's body must call it.
    Asked(&'static [(&'static str, &'static str)]),
    /// Not a write of a held project file, for the reason given.
    Exempt(&'static str),
}

use Writer::{Asked, Exempt};

const ADD: &str = "app/handlers/dock/project_navigation/add.rs";
const RENAME: &str = "app/handlers/dock/project_navigation/rename.rs";
const REMOVE: &str = "app/handlers/dock/project_navigation/remove.rs";
const SAVE_AS: &str = "app/handlers/document_files/save_as_project.rs";
const SWITCH: &str = "app/project_git/switch.rs";
const REOPEN: &str = "app/project_git/reopen.rs";
const BODIES: &str = "app/state/project_bodies.rs";
const ON_BODIES: &str = "app/project_bodies.rs";
const ON_RENAME: &[(&str, &str)] = &[(RENAME, "handle_rename_submit")];
const ON_REMOVE: &[(&str, &str)] = &[(REMOVE, "refuse_remove")];
const ON_SAVE_AS: &[(&str, &str)] = &[(SAVE_AS, "follow_save_as_in_project")];
const ON_RENAME_OR_SAVE_AS: &[(&str, &str)] = &[
    (RENAME, "handle_rename_submit"),
    (SAVE_AS, "follow_save_as_in_project"),
];
const OTHER_MAP: Writer = Exempt("a map of its own named `projects`, not the loaded projects");
const SAVE: Writer = Exempt("part of Save, which the hook is never asked about");
const ENCODE_ONLY: Writer = Exempt("encodes the project in memory and writes no project file");

/// Every function that reaches a loaded project mutably or patches a saved
/// project file: `(file under src/, fn, how it is covered)`.
#[rustfmt::skip]
const WRITERS: &[(&str, &str, Writer)] = &[
    ("app/agent/journal/queue.rs", "drained", OTHER_MAP),
    ("app/agent/journal/queue.rs", "hold_until_started", OTHER_MAP),
    ("app/agent/journal/queue.rs", "moved", OTHER_MAP),
    ("app/agent/journal/queue.rs", "push", OTHER_MAP),
    ("app/agent/journal/queue.rs", "start_idle", OTHER_MAP),
    ("app/agent/journal/queue.rs", "take_for_quit", OTHER_MAP),
    ("app/agent/journal/queue.rs", "take_pending", OTHER_MAP),
    ("app/board_reuse/store.rs", "answer_read_failure", OTHER_MAP),
    ("app/board_reuse/store.rs", "answer_unread", OTHER_MAP),
    ("app/board_reuse/store.rs", "end_write", OTHER_MAP),
    ("app/board_reuse/store.rs", "retry_answered_failure", OTHER_MAP),
    ("app/board_reuse/store.rs", "retry_failed_read", OTHER_MAP),
    ("app/design_reuse/store.rs", "apply_project_template_to",
        Exempt("a new project's first write: the template goes on the file just made, before it is loaded")),
    ("app/diff_pair_classes/update.rs", "apply_diff_pair_classes",
        Asked(&[("app/diff_pair_classes/update.rs", "apply_diff_pair_classes")])),
    ("app/fab_outputs/update.rs", "store_fab_kinds",
        Asked(&[("app/fab_outputs/update.rs", "store_fab_kinds")])),
    ("app/handlers/autosave_project.rs", "project_autosave_bytes",
        Exempt("the autosave sidecar beside the project file, never the file itself")),
    ("app/handlers/autosave_project.rs", "restore_project_copy",
        Asked(&[("app/handlers/autosave_recovery.rs", "restore_loaded")])),
    ("app/handlers/board_net_classes/mod.rs", "edit_board_net_classes",
        Asked(&[("app/handlers/board_net_classes/mod.rs", "edit_board_net_classes")])),
    ("app/handlers/board_net_classes/mod.rs", "step_board_net_classes",
        Asked(&[("app/handlers/board_net_classes/mod.rs", "step_board_net_classes")])),
    ("app/handlers/canvas/child_sheet_create.rs", "register_child_sheet_in_project",
        Asked(&[("app/handlers/canvas/child_sheet_create.rs", "link_and_open_child_sheet")])),
    (ADD, "register_project_file",
        Asked(&[("app/document_setup/template_sheet.rs", "open_made_sheet")])),
    ("app/dispatch/library/registration.rs", "handle_create_library_at_path",
        Asked(&[("app/dispatch/library/registration.rs", "handle_create_library_at_path")])),
    ("app/handlers/dock/net_classes.rs", "handle_net_class_message_on",
        Asked(&[("app/handlers/dock/net_classes.rs", "handle_net_class_message_on")])),
    ("app/handlers/dock/project_navigation/add_io.rs", "create_sheet_with_entry",
        Asked(&[(ADD, "handle_add_new_schematic_picked")])),
    ("app/handlers/dock/project_navigation/project_rename.rs", "rekey_project_folder",
        Asked(ON_RENAME)),
    ("app/handlers/dock/project_navigation/project_rename.rs", "rekey_renamed_project_file",
        Asked(ON_RENAME)),
    (REMOVE, "prune_removed_entry", Asked(ON_REMOVE)),
    ("app/handlers/dock/project_navigation/rename_apply.rs", "apply_document_rename",
        Asked(ON_RENAME)),
    ("app/handlers/dock/project_navigation/rename_library.rs", "apply_library_rename",
        Asked(ON_RENAME)),
    ("app/handlers/document_files/new_project.rs", "new_project_files",
        Exempt("a new project's first content, made before the project is loaded")),
    ("app/handlers/document_files/new_project.rs", "seed_project_rules",
        Exempt("writes a new project's file before the project is loaded")),
    ("app/handlers/document_files/new_project.rs", "write_setup",
        Exempt("writes a new project's file before the project is loaded")),
        ("app/handlers/document_files/project_store_save.rs", "begin_project_store_write", SAVE),
    ("app/handlers/document_files/store_create.rs", "list_sheet",
        Asked(&[(ADD, "handle_add_new_schematic_picked")])),
    (SAVE_AS, "repoint_in_memory", Asked(ON_SAVE_AS)),
    ("app/handlers/erc/rules_edit.rs", "replace_rule_state_of",
        Asked(&[("app/handlers/erc/rules_edit.rs", "replace_rule_state_of")])),
    ("app/path_op_jobs/delete.rs", "entry_dropped", Asked(ON_REMOVE)),
    ("app/path_op_jobs/retarget.rs", "patched_entry", Asked(ON_RENAME_OR_SAVE_AS)),
    ("app/project_entry_disk.rs", "patch_entry",
        Exempt("the disk patch helpers themselves; their callers are listed")),
    ("app/project_entry_disk.rs", "write_patched",
        Exempt("the disk patch helpers themselves; their callers are listed")),
    (REOPEN, "finish_project_reopen", Asked(&[(REOPEN, "reopen_project")])),
    (SWITCH, "run_switch", Asked(&[
        (SWITCH, "start_branch_switch"),
        (SWITCH, "switch_job_paths"),
        (SWITCH, "leased_documents_under"),
    ])),
    ("app/project_save_as/plan.rs", "copy_bytes",
        Exempt("Save As Project writes a new project file, not a loaded one")),
    ("app/runtime/panel_ctx.rs", "refresh_main_panel_ctx",
        Exempt("the Projects panel's own list, not the loaded projects")),
    ("app/project_tab/bom_alternates.rs", "apply_bom_alternate",
        Asked(&[("app/project_tab/bom_alternates.rs", "apply_bom_alternate")])),
    ("app/project_tab/fonts/mod.rs", "apply_project_font",
        Asked(&[("app/project_tab/fonts/mod.rs", "apply_project_font")])),
    ("app/project_tab/rails.rs", "apply_project_rail",
        Asked(&[("app/project_tab/rails.rs", "apply_project_rail")])),
    ("app/project_tab/requirements/mod.rs", "apply_project_requirement",
        Asked(&[("app/project_tab/requirements/mod.rs", "apply_project_requirement")])),
    ("app/project_tab/update.rs", "apply_project_general",
        Asked(&[("app/project_tab/update.rs", "apply_project_general")])),
    ("app/project_tab/update.rs", "apply_project_section",
        Asked(&[("app/project_tab/update.rs", "apply_project_section")])),
    ("app/state/dirty/project_history.rs", "record_project_saved_state", ENCODE_ONLY),
    ("app/state/dirty/project_history.rs", "sync_project_history_dirty", ENCODE_ONLY),
    ("app/state/document.rs", "project_by_id_mut", Exempt("the accessor itself")),
    ("app/state/document_identity.rs", "give_new_id",
        Exempt("an id repair at load: not an edit, marks nothing dirty, written by a Save")),
    ("app/state/document_identity.rs", "store_rekeyed_waivers",
        Asked(&[("app/document_ids/waivers.rs", "rekey_unless_held")])),
    // A whole Update asks before any sheet write, so it lands wholly or not.
    (BODIES, "adopt_project_body", Asked(&[
        (ON_BODIES, "adopt_into_project_table"),
        ("app/dispatch/library/updates.rs", "apply_reads"),
        ("app/dispatch/library/updates/project.rs", "adopt_across_project"),
    ])),
    (BODIES, "hoist_sheet_bodies", Asked(&[(
        "app/handlers/document_files/sheet_save.rs", "plan_sheet_save",
    )])),
    (BODIES, "note_project_bodies_on_disk", SAVE),
    ("app/state/project_case.rs", "apply_case_probe",
        Exempt("the volume's case rule, which is not saved")),
    ("app/state/project_checklist.rs", "apply_project_checklist",
        Asked(&[("app/project_tab/checklist/mod.rs", "apply_project_checklist")])),
    ("app/state/project_entries.rs", "drop_listed_file", Asked(ON_REMOVE)),
    ("app/state/project_entries.rs", "follow_renamed_file", Asked(ON_RENAME)),
    ("app/state/project_entries.rs", "repoint_listed_file", Asked(ON_RENAME_OR_SAVE_AS)),
    ("app/state/project_extension_data.rs", "apply_project_extension_data",
        Asked(&[("app/project_tab/extension_sections.rs", "store_extension_data")])),
    ("app/state/project_files.rs", "list_child_sheet",
        Asked(&[("app/handlers/canvas/child_sheet_create.rs", "link_and_open_child_sheet")])),
    ("app/state/project_files.rs", "list_file", Asked(&[
        (ADD, "register_written_schematic"),
        (ADD, "handle_add_existing_files_copied"),
        ("app/document_setup/template_sheet.rs", "open_made_sheet"),
    ])),
    ("app/state/project_files.rs", "list_added_files",
        Asked(&[(ADD, "handle_add_existing_files_copied")])),
    ("app/state/project_files.rs", "list_made_sheet",
        Asked(&[("app/document_setup/template_sheet.rs", "open_made_sheet")])),
    ("app/state/project_files.rs", "list_written_sheet",
        Asked(&[(ADD, "register_written_schematic")])),
    ("app/state/project_files.rs", "name_new_board",
        Asked(&[("app/update_pcb/new_pcb.rs", "make_new_pcb")])),
    ("app/state/project_libraries.rs", "change_library_entries",
        Asked(&[("app/dispatch/library/recovery.rs", "held_projects_listing")])),
    ("app/state/project_libraries.rs", "follow_renamed_library", Asked(ON_RENAME)),
    ("app/state/project_libraries.rs", "list_library_unless",Asked(&[
        ("app/dispatch/library/library_import.rs", "add_imported_library_to_project"),
        ("app/dispatch/library/registration.rs", "register_standalone_library_on_project"),
        ("app/handlers/document_files/save.rs", "attach_library_for_path"),
    ])),
    ("app/state/project_libraries.rs", "list_pending_library",
        Asked(&[("app/dispatch/library/registration.rs", "handle_create_library_at_path")])),
    ("app/state/project_modules.rs", "apply_project_modules",
        Asked(&[("app/project_tab/layout/modules.rs", "apply_project_modules")])),
    ("app/state/project_steps.rs", "take_general_step",
        Asked(&[("app/project_tab/update.rs", "step_project_tab_history")])),
    ("app/state/project_task.rs", "apply_project_task",
        Asked(&[("app/todo_panel/mod.rs", "apply_project_task")])),
    ("app/state/recovery_install.rs", "take_project_copy",
        Asked(&[("app/handlers/autosave_recovery.rs", "restore_loaded")])),
    ("app/state/save_landing.rs", "register_created_library", SAVE),
    ("app/state/save_landing.rs", "project_save_landed", SAVE),
    ("app/state/sheet_steps.rs", "apply_pick", Asked(&[
        ("app/handlers/editing_commands/sheet_on.rs", "step_sheet_on"),
        ("app/handlers/editing_commands.rs", "active_pick_refused"),
    ])),
    ("app/update_pcb/new_pcb.rs", "make_new_pcb",
        Asked(&[("app/update_pcb/new_pcb.rs", "make_new_pcb")])),
    ("persist/project_save.rs", "run_project_write", SAVE),
];

/// The ways a loaded project is reached mutably or a saved one is patched.
const WRITE_SITES: &[&str] = &[
    "project_by_id_mut(",
    "projects.get_mut(",
    "projects.iter_mut(",
    "projects.first_mut(",
    "projects.last_mut(",
    "write_project(",
    "add_sheet_entry(",
    "remove_entries(",
    "repoint_entries(",
    "retarget_library_entries(",
    // A saved project file written by a patcher of its own.
    "encode_project(",
    // A checkout of the tree holding the open projects' files.
    "switch_branch(",
    // A project closed and loaded again from its changed file.
    "reopen_project(",
    // The core's changes of what a project lists that take no `held` answer:
    // their callers ask.
    ".list_file(",
    ".list_made_sheet(",
    ".list_child_sheet(",
    ".name_new_board(",
    ".list_pending_library(",
    ".repoint_listed_file(",
    ".follow_renamed_file(",
    ".follow_renamed_library(",
    ".drop_listed_file(",
    ".take_project_copy(",
];

/// The methods that change the value they are called on: a call of one on a
/// loaded project's place expression is a write.
const MUTATORS: &[&str] = &[
    "append",
    "clear",
    "dedup",
    "drain",
    "entry",
    "extend",
    "get_or_insert_with",
    "insert",
    "pop",
    "push",
    "push_str",
    "remove",
    "replace",
    "resize",
    "retain",
    "set",
    "sort",
    "sort_by",
    "sort_by_key",
    "sort_unstable",
    "split_off",
    "swap",
    "swap_remove",
    "take",
    "truncate",
];

/// The compound and plain assignment operators.
const ASSIGNS: &[&str] = &[
    "=", "+=", "-=", "*=", "/=", "%=", "|=", "&=", "^=", "<<=", ">>=",
];

/// The calls that ask the hook, directly or through a refusal helper.
const ASKS: &[&str] = &[
    "refuse_file_list_change(",
    "refuse_remove_in_read_only_project(",
    "refuse_add_in_read_only_project(",
    "leased_sheets(",
    "drop_held_parents(",
    "lease_refusal_line(",
    "leased_documents_under(",
    "switch_job_paths(",
];

pub(super) fn src() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

pub(super) fn is_test_file(rel: &str) -> bool {
    let mut parts: Vec<&str> = rel.split('/').collect();
    let stem = parts.pop().unwrap_or("").trim_end_matches(".rs");
    let test_dir = parts.iter().any(|d| *d == "tests" || d.ends_with("_tests"));
    test_dir || stem == "tests" || stem.ends_with("_tests") || stem.starts_with("tests_")
}

/// The `.rs` files under `dir`, as paths relative to `src/` with `/`.
pub(super) fn rust_files(dir: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).expect("read src dir").flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let rel = path.strip_prefix(src()).expect("under src");
            let parts: Vec<_> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect();
            out.push(parts.join("/"));
        }
    }
}

/// The lines before an inline `#[cfg(test)] mod … {`, with each `.method`
/// continuation line joined onto the line it continues.
pub(super) fn production_lines(text: &str) -> Vec<String> {
    let raw: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    for (i, line) in raw.iter().enumerate() {
        let next = raw.get(i + 1).map_or("", |l| l.trim());
        let inline_mod = next.contains("mod ") && next.ends_with('{');
        if line.trim() == "#[cfg(test)]" && inline_mod {
            break;
        }
        match (line.trim().starts_with('.'), out.last_mut()) {
            (true, Some(last)) => last.push_str(line.trim()),
            _ => out.push((*line).to_string()),
        }
    }
    out
}

/// The name of the function a line declares, if any.
pub(super) fn declared_fn(line: &str) -> Option<&str> {
    let at = line
        .match_indices("fn ")
        .find(|(at, _)| *at == 0 || line[..*at].ends_with(|c: char| c.is_whitespace()))?;
    let rest = &line[at.0 + 3..];
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;
    (end > 0).then(|| &rest[..end])
}

fn is_write_site(line: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with("//") || trimmed.starts_with("use ") {
        return false;
    }
    let declares = |site: &str| line.contains(&format!("fn {site}"));
    let named = WRITE_SITES.iter().any(|s| line.contains(s) && !declares(s));
    let indexed = (line.match_indices("projects[")).any(|(at, _)| mutates(&line[at..]));
    named || indexed || borrows_projects(line) || mut_method_on_list(line)
}

/// A `…mut…` method called on the project list itself (`projects.` then
/// `split_first_mut(`, `as_mut_slice(`, `chunks_mut(`, ...).
fn mut_method_on_list(line: &str) -> bool {
    line.match_indices("projects.").any(|(at, site)| {
        let before = line[..at].chars().next_back();
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            return false;
        }
        let rest = &line[at + site.len()..];
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
        end.is_some_and(|end| {
            rest[end..].starts_with('(') && rest[..end].split('_').any(|word| word == "mut")
        })
    })
}

/// `&mut` of the project list or of a place expression indexing it.
fn borrows_projects(line: &str) -> bool {
    line.match_indices("&mut ").any(|(at, _)| {
        let rest = &line[at + 5..];
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, ')' | ';' | ',' | '{'));
        let operand = &rest[..end.unwrap_or(rest.len())];
        operand.ends_with("projects") || operand.contains("projects[")
    })
}

/// Does `place`, a place expression and what follows it on the line, assign
/// to it or call a mutating method on it?
fn mutates(place: &str) -> bool {
    let mut depth = 0usize;
    let mut end = place.len();
    for (i, c) in place.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => {
                end = i;
                break;
            }
            ')' | ']' | '}' => depth -= 1,
            ';' | ',' if depth == 0 => {
                end = i;
                break;
            }
            c if c.is_whitespace() && depth == 0 => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    let (chain, tail) = place.split_at(end);
    let tail = tail.trim_start();
    let compares = tail.starts_with("==") || tail.starts_with("=>");
    let assigns = !compares && ASSIGNS.iter().any(|op| tail.starts_with(op));
    assigns || calls_a_mutator(chain)
}

/// Does the method chain call a [`MUTATORS`] method or a `…_mut` one?
fn calls_a_mutator(chain: &str) -> bool {
    chain.match_indices('.').any(|(at, _)| {
        let rest = &chain[at + 1..];
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
        end.is_some_and(|end| {
            let name = &rest[..end];
            rest[end..].starts_with('(') && (MUTATORS.contains(&name) || name.ends_with("_mut"))
        })
    })
}

/// Every `(file, fn)` holding a write site, in production code.
fn scanned_writers() -> std::collections::BTreeSet<(String, String)> {
    let mut files = Vec::new();
    rust_files(&src(), &mut files);
    let mut found = std::collections::BTreeSet::new();
    for rel in files.into_iter().filter(|f| !is_test_file(f)) {
        let text = std::fs::read_to_string(src().join(&rel)).expect("read source");
        let mut current = String::new();
        for line in production_lines(&text) {
            if let Some(name) = declared_fn(&line) {
                current = name.to_string();
            }
            if is_write_site(&line) {
                found.insert((rel.clone(), current.clone()));
            }
        }
    }
    found
}

/// The body of `fn name` in `file`: up to the `}` at its own indent.
pub(super) fn fn_body(file: &str, name: &str) -> Option<String> {
    let text = std::fs::read_to_string(src().join(file)).ok()?;
    let mut lines = text.lines();
    let head = lines.by_ref().find(|l| declared_fn(l) == Some(name))?;
    let indent = &head[..head.len() - head.trim_start().len()];
    let close = format!("{indent}}}");
    Some(
        lines
            .take_while(|l| *l != close)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

pub(super) fn asks_the_hook(body: &str) -> bool {
    let refusal = body.match_indices("refuse_").any(|(at, _)| {
        let ident = &body[at..];
        let end = ident.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'));
        end.is_some_and(|end| ident[..end].ends_with("leased") && ident[end..].starts_with('('))
    });
    refusal || ASKS.iter().any(|ask| body.contains(ask))
}

#[test]
fn every_project_file_writer_is_listed() {
    let scanned = scanned_writers();
    let listed: std::collections::BTreeSet<(String, String)> = WRITERS
        .iter()
        .map(|(file, name, _)| (file.to_string(), name.to_string()))
        .collect();
    let unlisted: Vec<_> = scanned.difference(&listed).collect();
    assert!(
        unlisted.is_empty(),
        "project-file writers missing from WRITERS (ask the lease hook, then list them): \
         {unlisted:?}"
    );
    let gone: Vec<_> = listed.difference(&scanned).collect();
    assert!(
        gone.is_empty(),
        "WRITERS entries with no write site left: {gone:?}"
    );
}

/// The project template write is exempt as a new project's first write, so
/// it may be called only from New Project's `write_into`, before the project
/// is loaded. A call from anywhere else would write a loaded, possibly held,
/// project file without asking.
#[test]
fn the_template_write_is_called_only_by_new_project() {
    let mut files = Vec::new();
    rust_files(&src(), &mut files);
    let mut callers = Vec::new();
    for rel in files.into_iter().filter(|f| !is_test_file(f)) {
        let text = std::fs::read_to_string(src().join(&rel)).expect("read source");
        let mut current = String::new();
        for line in production_lines(&text) {
            if let Some(name) = declared_fn(&line) {
                current = name.to_string();
            }
            let calls = line.contains("apply_project_template_to(")
                && !line.contains("fn apply_project_template_to(");
            if calls {
                callers.push((rel.clone(), current.clone()));
            }
        }
    }
    let new_project = "app/handlers/document_files/new_project.rs";
    assert_eq!(callers, [(new_project.to_owned(), "write_into".to_owned())]);
}

#[test]
fn every_listed_asker_calls_the_lease_hook() {
    let mut silent = Vec::new();
    for (file, name, writer) in WRITERS {
        let askers = match writer {
            Asked(askers) => askers,
            Exempt(reason) => {
                assert!(
                    !reason.trim().is_empty(),
                    "{file} {name}: exempt with no reason"
                );
                continue;
            }
        };
        assert!(!askers.is_empty(), "{file} {name}: no asker named");
        for (asker_file, asker) in *askers {
            match fn_body(asker_file, asker) {
                Some(body) if asks_the_hook(&body) => {}
                Some(_) => silent.push(format!("{asker_file} {asker} (for {name})")),
                None => silent.push(format!("{asker_file} {asker} not found (for {name})")),
            }
        }
    }
    assert!(
        silent.is_empty(),
        "askers that do not ask the hook: {silent:?}"
    );
}

/// The scan itself: a write site written the way the code writes them is
/// found, a declaration and a comment are not.
#[test]
fn the_scan_finds_a_chained_write_and_skips_declarations() {
    let text = concat!(
        "    fn writer(&mut self) {\n",
        "        let p = self\n",
        "            .document_state\n",
        "            .projects\n",
        "            .iter_mut()\n",
        "            .find(|p| p.id == id);\n",
        "    }\n",
    );
    let lines = production_lines(text);
    assert!(lines.iter().any(|l| is_write_site(l)));
    assert_eq!(declared_fn(&lines[0]), Some("writer"));
    assert!(!is_write_site("    pub fn project_by_id_mut(&mut self) {"));
    assert!(!is_write_site("    // self.projects.iter_mut()"));
    assert!(is_write_site(
        "        let e = &mut self.document_state.projects[i];"
    ));
    assert!(is_write_site(
        "        self.document_state.projects[idx].data.pcb_file = None;"
    ));
    assert!(is_write_site("        ds.projects[i].data.sheets.push(e);"));
    assert!(is_write_site("        ds.projects[i].data.revision += 1;"));
    assert!(is_write_site(
        "        let s = ds.projects[i].data.sheets.iter_mut();"
    ));
    assert!(is_write_site(
        "        for p in &mut self.document_state.projects {"
    ));
    assert!(is_write_site("        let bytes = encode_project(&data)?;"));
    assert!(is_write_site(
        "        repo_branches::switch_branch(&root, &to, &held)?;"
    ));
    assert!(!is_write_site(
        "        if ds.projects[i].data.name == name {"
    ));
    assert!(!is_write_site(
        "        let d = ds.projects[i].data.clone();"
    ));
    assert!(!is_write_site(
        "        let n = ds.projects[f(i)].data.sheets.len();"
    ));
    assert!(!is_write_site("        match ds.projects[i].kind {"));
    // Any `…mut…` method on the list itself, not only the listed four.
    assert!(is_write_site(
        "        let (first, _) = ds.projects.split_first_mut()?;"
    ));
    assert!(is_write_site(
        "        let all = ds.projects.as_mut_slice();"
    ));
    assert!(is_write_site(
        "        for pair in ds.projects.chunks_mut(2) {"
    ));
    let chained = production_lines(
        "        let all = ds\n            .projects\n            .as_mut_slice();\n",
    );
    assert!(chained.iter().any(|l| is_write_site(l)));
    assert!(!is_write_site("        let n = ds.projects.len();"));
    assert!(!is_write_site(
        "        let s = ds.subprojects.as_mut_slice();"
    ));
    assert!(!asks_the_hook("self.refuse_child_sheet(why);"));
    assert!(asks_the_hook(
        "self.refuse_child_sheet_if_project_leased(id)?;"
    ));
}
