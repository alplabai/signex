//! Why a save may not start now, through each save's own start: which reason
//! is named when several hold at once, and what a refused or queued save
//! leaves. The kinds name them in different orders; each order is pinned.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::RenderTranslatable as _;

use super::overwrite::overwrite_at;
use super::overwrite_tests::{open_unsaved, said};
use super::page_save_tests::{generated, report_of};
use super::restore_kinds_tests::{stored_file, stored_text};
use super::save_port_tests::{Scene, edit, encoded, scene};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::settle;
use crate::app::path_ops::{PathOpKind, PendingPathOps};
use crate::app::state::CaseFold;
use crate::app::state::document_kinds::not_saved_by_path;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;

/// A reason that passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reason {
    /// A rename of the file runs.
    PathOp,
    /// A project-wide read holds the file.
    Read,
    /// A delete of another file of the project runs.
    Delete,
    /// The project's folder is renamed.
    Moves,
    Switch,
    Restore,
}
use Reason::{Delete, Moves, PathOp, Read, Restore, Switch};

/// Make exactly `reasons` hold for the save of `path`.
fn hold(s: &mut Scene, path: &Path, reasons: &[Reason]) {
    let folder = s.dir.path().to_path_buf();
    let docs = &mut s.app.document_state;
    docs.pending_path_ops = PendingPathOps::default();
    docs.project_folder_renames.clear();
    docs.branch_switch = None;
    docs.pending_restores = Default::default();
    for reason in reasons {
        let (kind, held) = match reason {
            PathOp => (PathOpKind::Rename, path.to_path_buf()),
            Read => (PathOpKind::ProjectRead, path.to_path_buf()),
            Delete => (PathOpKind::Delete, folder.join("other.snxsch")),
            Moves => {
                docs.project_folder_renames.insert(s.project);
                continue;
            }
            Switch => {
                docs.branch_switch = Some(folder.clone());
                continue;
            }
            Restore => {
                let begun = docs.pending_restores.begin(path.to_path_buf());
                begun.expect("no other restore of it runs");
                continue;
            }
        };
        (docs.pending_path_ops).begin(kind, vec![held], CaseFold::PRESERVE);
    }
}

/// The reason the refusal `why` names.
fn named(why: &str) -> Option<Reason> {
    [
        ("A rename of", PathOp),
        ("A project-wide read of", Read),
        ("A delete of", Delete),
        ("is being renamed", Moves),
        ("A branch switch of", Switch),
        ("A History restore of", Restore),
        ("is being restored from History", Restore),
    ]
    .into_iter()
    .find_map(|(words, reason)| why.contains(words).then_some(reason))
}

/// With all of `order` holding for `path`, the first is named; once it
/// passed, the next.
fn refuses_in_order(
    s: &mut Scene,
    path: &Path,
    order: &[Reason],
    save: &mut impl FnMut(&mut Signex) -> Result<(), String>,
) {
    let name = path.display();
    for from in 0..order.len() {
        hold(s, path, &order[from..]);
        let why = save(&mut s.app).expect_err("the save is refused");
        assert_eq!(named(&why), Some(order[from]), "{name}: {why}");
    }
}

/// As [`refuses_in_order`]; with none left the save starts.
fn names_in_order(
    s: &mut Scene,
    path: &Path,
    order: &[Reason],
    mut save: impl FnMut(&mut Signex) -> Result<(), String>,
) {
    refuses_in_order(s, path, order, &mut save);
    hold(s, path, &[]);
    assert_eq!(save(&mut s.app), Ok(()), "{}", path.display());
}

/// A begun save, its write not run.
fn begun<T>(save: anyhow::Result<T>) -> Result<(), String> {
    save.map(drop).map_err(|error| format!("{error:#}"))
}

/// Begin the save of the document at `path` by its kind's own start.
fn own_start(app: &mut Signex, path: &Path) -> Result<(), String> {
    let person = app.window_subject();
    let extension = path.extension().and_then(|e| e.to_str());
    match extension.expect("a kind's extension") {
        "snxsch" => begun(app.begin_schematic_save_unchecked(path.to_path_buf())),
        "snxpcb" => begun(app.begin_pcb_save_unchecked(path.to_path_buf())),
        "snxprj" => begun(app.begin_project_save_at(path, person)),
        "snxblk" => (app.begin_block_diagram_save(path).map(drop)).map_err(|why| why.english()),
        "snxout" => begun(app.begin_output_job_save(path, person, None)),
        "snxnbk" => begun(app.begin_notebook_save_at(path, person)),
        _ => begun(app.save_primitive_tab_at(path)),
    }
}

/// Overwrite on the File Changed on Disk card; a refusal is a card.
fn overwrite(app: &mut Signex, path: &Path) -> Result<(), String> {
    app.document_view.error_notice = None;
    drop(overwrite_at(app, path));
    let card = said(app);
    if card.is_empty() { Ok(()) } else { Err(card) }
}

/// `save_document` that names `path`.
fn by_command(app: &mut Signex, path: &Path) -> (Result<(), String>, Task<Message>) {
    let command = AppCommandId::new("save_document").expect("a command");
    let operand = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[&operand]).expect("operands parse");
    let (outcome, task) = app.run_operands(&command, &args);
    let result = match outcome {
        CommandOutcome::Ran => Ok(()),
        CommandOutcome::Disabled { reason } => Err(reason.render_en_us()),
        other => panic!("save_document of {}: {other:?}", path.display()),
    };
    (result, task)
}

/// `save` of an unsaved document of each of `extensions` names `order`.
fn saves_name(
    extensions: &[&str],
    order: &[Reason],
    save: fn(&mut Signex, &Path) -> Result<(), String>,
) {
    for extension in extensions {
        let mut s = scene();
        let path = open_unsaved(&mut s, extension);
        names_in_order(&mut s, &path, order, |app| save(app, &path));
    }
}

const EVERY_KIND: [&str; 8] = [
    "snxsch", "snxpcb", "snxprj", "snxblk", "snxout", "snxnbk", "snxsym", "snxfpt",
];
const DRAFTS: [&str; 2] = ["snxsym", "snxfpt"];
/// A board and a notebook: a save by path never writes them.
const NOT_BY_PATH: [&str; 2] = ["snxpcb", "snxnbk"];

/// A save asked by path names a folder that moves last, whatever the kind.
#[test]
fn a_save_by_path_names_the_reasons_in_one_order() {
    let order = [PathOp, Switch, Restore, Moves];
    let by_path = ["snxsch", "snxprj", "snxblk", "snxout", "snxsym", "snxfpt"];
    saves_name(&by_path, &order, |app, path| {
        begun(app.begin_document_path_save(path))
    });
}

/// A board and a notebook are refused for what passes first, and then for
/// good, whether their folder moves or not.
#[test]
fn a_save_by_path_of_a_board_or_a_notebook_names_what_passes_and_never_starts() {
    for extension in NOT_BY_PATH {
        let mut s = scene();
        let path = open_unsaved(&mut s, extension);
        let mut save = |app: &mut Signex| begun(app.begin_document_path_save(&path));
        refuses_in_order(&mut s, &path, &[PathOp, Switch, Restore], &mut save);
        for left in [&[Moves][..], &[]] {
            hold(&mut s, &path, left);
            let never = Err(not_saved_by_path().to_string());
            assert_eq!(save(&mut s.app), never, "{extension}, {left:?}");
        }
    }
}

#[test]
fn each_kinds_own_start_names_the_reasons_in_its_order() {
    saves_name(&["snxsch", "snxpcb"], &[PathOp, Moves, Switch], own_start);
    saves_name(&["snxprj"], &[Moves, PathOp, Delete, Switch], own_start);
    saves_name(&["snxblk"], &[Switch, PathOp, Moves, Restore], own_start);
    saves_name(&["snxout"], &[Switch, PathOp, Moves], own_start);
    // The switch is asked before the notebook's text is touched.
    saves_name(&["snxnbk"], &[Switch, Moves, PathOp], own_start);
    saves_name(&DRAFTS, &[Switch, Restore, PathOp, Moves], own_start);
}

#[test]
fn a_reports_start_names_the_folder_before_the_file() {
    let mut s = generated(scene());
    let report = report_of(&s);
    names_in_order(&mut s, &report, &[Moves, PathOp, Switch], |app| {
        let person = app.window_subject();
        begun(app.begin_generated_report_save_at(&report, person))
    });
}

/// `save_document` takes a board and a diagram to their own start.
#[test]
fn save_document_names_a_boards_and_a_diagrams_own_order() {
    saves_name(&["snxpcb"], &[PathOp, Moves, Switch], |app, path| {
        by_command(app, path).0
    });
    let order = [Switch, PathOp, Moves, Restore];
    saves_name(&["snxblk"], &order, |app, path| by_command(app, path).0);
}

/// Overwrite of a library draft skips the questions of its plain save.
#[test]
fn a_library_drafts_overwrite_names_the_file_first() {
    saves_name(&DRAFTS, &[PathOp, Switch, Restore, Moves], overwrite);
}

#[test]
fn a_library_write_names_the_file_then_the_folder_then_the_switch() {
    let mut s = scene();
    let library = s.dir.path().join("parts.snxlib");
    names_in_order(&mut s, &library, &[PathOp, Moves, Switch], |app| {
        let person = app.window_subject();
        begun(app.admit_library_write(&library, person))
    });
}

/// Both files of a Save As are asked, the restore of either before the rest.
/// Then the document's own file is asked everything first: with a rename of
/// the target only, the folder both lie in is named before it.
#[test]
fn a_save_as_of_a_sheet_or_a_board_names_the_reasons_of_both_files() {
    for extension in ["snxsch", "snxpcb"] {
        for (held_is_target, order) in [
            (false, &[Switch, Restore, PathOp, Moves]),
            (true, &[Switch, Restore, Moves, PathOp]),
        ] {
            let mut s = scene();
            let from = open_unsaved(&mut s, extension);
            let target = from.with_file_name(format!("copy.{extension}"));
            let held = if held_is_target { &target } else { &from };
            names_in_order(&mut s, held, order, |app| {
                begun(app.save_sheet_as(&from, target.clone()))
            });
        }
    }
}

/// A restore of the draft's own file is not asked. A refusal after the draft
/// took the new name gives the old one back, or the next ask would not find
/// it.
#[test]
fn a_save_as_of_a_library_draft_names_the_reasons_of_both_files() {
    for extension in DRAFTS {
        for (held_is_target, order) in [
            (false, &[PathOp, Switch, Moves][..]),
            (true, &[PathOp, Switch, Restore, Moves][..]),
        ] {
            let mut s = scene();
            let from = open_unsaved(&mut s, extension);
            let target = from.with_file_name(format!("copy.{extension}"));
            let held = if held_is_target { &target } else { &from };
            names_in_order(&mut s, held, order, |app| {
                begun(app.handle_save_primitive_as(&from, &target))
            });
        }
    }
}

/// An open document is saved through a project-wide read, which then drops
/// itself; a project and a library draft wait for it.
#[test]
fn a_project_wide_read_holds_only_a_project_and_a_library_draft() {
    for extension in EVERY_KIND {
        let mut s = scene();
        let path = open_unsaved(&mut s, extension);
        hold(&mut s, &path, &[Read]);
        let started = own_start(&mut s.app, &path);
        if matches!(extension, "snxprj" | "snxsym" | "snxfpt") {
            let why = started.expect_err("the save is refused");
            assert_eq!(named(&why), Some(Read), "{extension}: {why}");
        } else {
            assert_eq!(started, Ok(()), "{extension}");
        }
    }
}

/// While a library draft's own write runs, a plain save of it queues, but
/// not during a branch switch; Overwrite is refused.
#[test]
fn a_branch_switch_refuses_a_library_draft_that_would_queue() {
    for extension in DRAFTS {
        let mut s = scene();
        let path = open_unsaved(&mut s, extension);
        let running = s.app.save_primitive_tab_at(&path).expect("it begins");
        assert_eq!(own_start(&mut s.app, &path), Ok(()), "{extension}: queued");
        let why = overwrite(&mut s.app, &path).expect_err("refused");
        assert!(why.contains("a save is still running"), "{why}");

        hold(&mut s, &path, &[Switch]);
        let why = own_start(&mut s.app, &path).expect_err("refused");
        assert_eq!(named(&why), Some(Switch), "{extension}: {why}");
        drop(running);
    }
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).expect("the file")
}

/// During a switch and during a folder rename a save of any kind leaves the
/// file and the document as they were: asked by path, or by the kind's own
/// start where a save by path never writes.
#[test]
fn a_refused_save_of_any_kind_leaves_the_file_and_the_edits() {
    for extension in EVERY_KIND {
        for reason in [Switch, Moves] {
            let mut s = scene();
            let path = open_unsaved(&mut s, extension);
            let is_dirty = |s: &Scene| s.app.document_state.is_document_dirty(&path);
            let before = (read(&path), s.writes(), is_dirty(&s));
            hold(&mut s, &path, &[reason]);
            let refused = if NOT_BY_PATH.contains(&extension) {
                own_start(&mut s.app, &path)
            } else {
                begun(s.app.begin_document_path_save(&path))
            };

            let why = refused.expect_err("the save is refused");
            assert_eq!(named(&why), Some(reason), "{extension}: {why}");
            let after = (read(&path), s.writes(), is_dirty(&s));
            assert_eq!(after, before, "{extension}, {reason:?}");
            let saves = &s.app.document_state.document_saves;
            assert!(!saves.is_saving(&path), "{extension}: nothing is held");
        }
    }
}

/// The document `name` with an edit and a restore of its `first` version
/// running: the file, and the restore's work, not run yet.
fn restoring(s: &mut Scene, name: &str, first: &str) -> (PathBuf, Task<Message>) {
    let (sha, path) = stored_file(s, name, first, &format!("{first}\n"));
    if name.ends_with(".snxsch") {
        edit(&mut s.app, &path, 1);
    }
    s.app.document_state.mark_document_dirty(&path);
    // The first click asks, the second one restores.
    drop(s.app.click_restore_on_listed_history(&sha));
    let restore = s.app.click_restore_on_listed_history(&sha);
    assert!(
        s.app.document_state.pending_restores.contains(&path),
        "{name}: the restore runs"
    );
    (path, restore)
}

/// `save` asked while a restore of `name` runs writes nothing beside it: the
/// restored version is what the file and the document hold.
fn never_writes_beside_a_restore(
    name: &str,
    save: impl FnOnce(&mut Signex, &Path) -> Task<Message>,
) {
    let mut s = scene();
    let first = stored_text(&s, name);
    let (path, restore) = restoring(&mut s, name, &first);
    let asked = save(&mut s.app, &path);
    settle(&mut s.app, asked);
    assert_eq!(s.writes(), 0, "{name}: it waits or is refused");

    settle(&mut s.app, restore);
    assert_eq!(read(&path), first.as_bytes(), "{name}");
    let docs = &s.app.document_state;
    assert!(!docs.is_document_dirty(&path), "{name}: it is the file's");
    assert!(!docs.document_saves.is_saving(&path), "{name}");
    if name.ends_with(".snxsch") {
        assert_eq!(encoded(&s.app, &path), first.as_bytes(), "{name}");
    }
}

#[test]
fn an_overwrite_during_a_restore_never_writes_beside_it() {
    for name in ["flow.snxsch", "flow.snxpcb", "flow.snxblk"] {
        never_writes_beside_a_restore(name, overwrite_at);
    }
}

/// Nobody asks the restore for a board, so it is queued; a diagram is
/// refused.
#[test]
fn save_document_during_a_restore_never_writes_beside_it() {
    never_writes_beside_a_restore("flow.snxpcb", |app, path| {
        let (begun, task) = by_command(app, path);
        assert_eq!(begun, Ok(()), "queued behind the restore");
        task
    });
    never_writes_beside_a_restore("flow.snxblk", |app, path| {
        let (begun, task) = by_command(app, path);
        let why = begun.expect_err("refused");
        assert_eq!(named(&why), Some(Restore), "{why}");
        task
    });
}
