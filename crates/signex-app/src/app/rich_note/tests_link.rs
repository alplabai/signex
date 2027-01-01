//! #3248: a note's link opens a document or picture of the project and
//! nothing else. A program, a shortcut or a bundle is refused by its name; a
//! link to another file, a path that leads out of the project, a folder or
//! a file marked as a program is refused when the disk is read, before any
//! viewer runs. A link a Fixed box clips does not take Ctrl+click.

use std::path::Path;

use signex_i18n::RenderTranslatable;
use signex_notebook::note::PlacedNote;
use signex_types::schematic::{NoteSize, RichNoteLayout, TextNote};

use super::commands::link_opened_answer;
use super::tests::{app_with, note_id, rich_note, send};
use super::tests_commands::{refusal, run};
use super::{LinkFailure, LinkRefusal, LinkTarget, checked_project_file, resolve_link};
use crate::app::Message;
use crate::app::command::CommandOutcome;

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("folder");
    std::fs::write(path, bytes).expect("written");
}

#[test]
fn a_program_a_shortcut_or_a_bundle_is_not_opened_from_a_link() {
    let folder = Path::new("/projects/buck");
    for program in [
        "run.command",
        "tools/setup.command",
        "x.bat",
        "x.cmd",
        "x.exe",
        "x.lnk",
        "x.url",
        "x.desktop",
        "x.sh",
        "Terminal.app",
        "page.html",
        "docs",
        "run.pdf.exe",
    ] {
        assert_eq!(
            resolve_link(program, folder),
            Err(LinkRefusal::NotViewable),
            "{program}"
        );
    }
    assert_eq!(
        resolve_link("docs/Guide.PDF", folder),
        Ok(LinkTarget::ProjectFile(folder.join("docs/Guide.PDF")))
    );
}

#[test]
fn a_file_link_opens_only_a_regular_file_under_the_project_folder() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path().join("project");
    write(&project.join("docs/guide.pdf"), b"%PDF-1.7\n");
    std::fs::create_dir_all(project.join("docs/folder.pdf")).expect("folder");
    let checked =
        |relative: &str| checked_project_file(&project.join(relative), &project).map(|_| ());
    assert_eq!(checked("docs/guide.pdf"), Ok(()));
    assert_eq!(checked("docs/gone.pdf"), Err(LinkRefusal::Missing));
    assert_eq!(checked("docs/folder.pdf"), Err(LinkRefusal::NotAFile));
}

#[cfg(unix)]
#[test]
fn a_symlinked_or_executable_document_is_refused_before_any_viewer_runs() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path().join("project");
    let outside = dir.path().join("outside");
    write(&outside.join("h.pdf"), b"%PDF-1.7\n");
    write(&project.join("docs/real.pdf"), b"%PDF-1.7\n");
    symlink(outside.join("h.pdf"), project.join("docs/h.pdf")).expect("file link");
    symlink(&outside, project.join("linked")).expect("folder link");
    let program = project.join("docs/run.pdf");
    write(&program, b"#!/bin/sh\n");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("mode");

    // The name alone passes: the disk decides.
    assert!(matches!(
        resolve_link("docs/h.pdf", &project),
        Ok(LinkTarget::ProjectFile(_))
    ));
    let checked =
        |relative: &str| checked_project_file(&project.join(relative), &project).map(|_| ());
    assert_eq!(checked("docs/h.pdf"), Err(LinkRefusal::Symlink));
    assert_eq!(checked("linked/h.pdf"), Err(LinkRefusal::OutsideProject));
    assert_eq!(checked("docs/run.pdf"), Err(LinkRefusal::Executable));
    assert_eq!(checked("docs/real.pdf"), Ok(()));
}

/// Ctrl+click on a symlinked document: the task refuses it, and the viewer
/// (refused anyway in a test) is never asked.
#[cfg(unix)]
#[test]
fn ctrl_click_on_a_symlinked_document_is_refused_in_its_task() {
    use super::{LinkFailure, RichNoteMsg};
    use crate::app::TextEditMsg;
    let dir = tempfile::tempdir().expect("tempdir");
    let outside = tempfile::tempdir().expect("outside");
    write(&outside.path().join("h.pdf"), b"%PDF-1.7\n");
    std::fs::create_dir_all(dir.path().join("docs")).expect("docs");
    std::os::unix::fs::symlink(outside.path().join("h.pdf"), dir.path().join("docs/h.pdf"))
        .expect("link");
    let mut app = app_with(
        dir.path(),
        rich_note("See #link(\"docs/h.pdf\")[the datasheet]."),
    );
    app.configure_headless(Default::default());
    let task = app
        .launch_note_link(&dir.path().join("main.snxsch"), "docs/h.pdf")
        .expect("the name passes");
    let landed = crate::task_driver::TaskDriver::new()
        .outputs(task)
        .expect("the task settles");
    let failures: Vec<_> = landed
        .into_iter()
        .filter_map(|message| match message {
            Message::TextEdit(TextEditMsg::RichNote(RichNoteMsg::LinkOpened {
                failure, ..
            })) => Some(failure),
            _ => None,
        })
        .collect();
    assert_eq!(
        failures,
        [Some(LinkFailure::Refused(LinkRefusal::Symlink))],
        "refused before the opener"
    );
}

#[test]
fn open_rich_note_link_refuses_a_program_the_note_links_to() {
    let dir = tempfile::tempdir().expect("tempdir");
    write(&dir.path().join("tools/setup.command"), b"#!/bin/sh\n");
    let mut app = app_with(
        dir.path(),
        rich_note("#link(\"tools/setup.command\")[Datasheet]"),
    );
    app.configure_headless(Default::default());
    let reason = refusal(run(
        &mut app,
        "open_rich_note_link",
        &["target=tools/setup.command"],
    ));
    assert!(reason.contains("not a document or picture"), "{reason}");
}

/// #3275: `open_rich_note_link` is answered once its launch ran, not when
/// the launch task is built. A file the disk refuses, or a launch that
/// fails (a test launches nothing), is refused with why.
#[test]
fn open_rich_note_link_is_answered_only_once_the_launch_ran() {
    let dir = tempfile::tempdir().expect("tempdir");
    write(&dir.path().join("docs/real.pdf"), b"%PDF-1.7\n");
    let text = "#link(\"docs/real.pdf\")[a] #link(\"docs/gone.pdf\")[b] \
                #link(\"https://example.com/a\")[c]";
    let mut app = app_with(dir.path(), rich_note(text));
    app.configure_headless(Default::default());
    for (target, needle) in [
        ("docs/gone.pdf", "is not in the project folder"),
        ("docs/real.pdf", "does not launch"),
        ("https://example.com/a", "does not launch"),
    ] {
        let operand = format!("target={target}");
        let outcome = run(&mut app, "open_rich_note_link", &[operand.as_str()]);
        let reason = match &outcome {
            CommandOutcome::Disabled { reason } => reason.render_en_us(),
            _ => String::new(),
        };
        assert!(
            reason.contains(needle),
            "{target}: answered before the launch ran: {outcome:?}"
        );
    }
}

/// A launch that ran answers what the command said it opens; one that
/// failed is refused with the link's reason.
#[test]
fn a_launch_that_ran_answers_and_one_that_failed_is_refused() {
    let answer = serde_json::json!({ "target": "docs/h.pdf", "opens": "file" });
    assert_eq!(
        link_opened_answer("docs/h.pdf", None, &answer),
        Ok(answer.clone())
    );
    let refused = LinkFailure::Refused(LinkRefusal::Symlink);
    let reason = link_opened_answer("docs/h.pdf", Some(&refused), &answer)
        .map_or_else(|why| why.render_en_us(), |_| String::new());
    assert!(
        reason.contains("a link to another file"),
        "answered: {reason:?}"
    );
    let failed = LinkFailure::Launch("no viewer".into());
    let reason = link_opened_answer("docs/h.pdf", Some(&failed), &answer)
        .map_or_else(|why| why.render_en_us(), |_| String::new());
    assert!(reason.contains("no viewer"), "answered: {reason:?}");
}

/// A Fixed box note whose link is past its bottom edge: the link is not
/// drawn, so Ctrl+click there falls through to the selection; the same
/// note sized to its text opens the link.
#[test]
fn a_link_a_fixed_box_clips_does_not_take_ctrl_click() {
    let text = "Top line\n\nSecond paragraph\n\nThird paragraph\n\n#link(\"a.pdf\")[deep link]";
    let fixed = TextNote {
        rich: RichNoteLayout {
            size: NoteSize::FixedBox,
            width_mm: 50.8,
            height_mm: 2.54,
            ..RichNoteLayout::default()
        },
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
        ..rich_note(text)
    };
    let link_point = |note: TextNote| {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut app = app_with(dir.path(), note.clone());
        send(&mut app, Message::noop());
        let shown = app
            .ui_state
            .rich_notes
            .renders
            .get(note_id())
            .expect("shown");
        let drawing = shown.drawing.clone().expect("compiled");
        let link = drawing.links.first().expect("a link").clone();
        let placed = PlacedNote::of(&note, Some(drawing.as_ref()));
        let [x0, y0, x1, y1] = link.rect;
        let at = placed.text_to_sheet([(x0 + x1) / 2.0, (y0 + y1) / 2.0]);
        (
            placed.keeps(link.rect),
            app.rich_note_link_at(at[0], at[1]).is_some(),
        )
    };
    assert_eq!(link_point(fixed), (false, false), "clipped: no link there");
    assert_eq!(
        link_point(rich_note(text)),
        (true, true),
        "drawn: the link opens"
    );
}

/// The viewer is handed the canonical path the checks read, not the path
/// as joined, so a folder on the way cannot be swapped for a link between
/// the check and the launch (#3248 review).
#[test]
fn the_viewer_gets_the_canonical_path_the_checks_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path().join("project");
    write(&project.join("docs/guide.pdf"), b"%PDF-1.7\n");
    let real = project
        .join("docs/guide.pdf")
        .canonicalize()
        .expect("canonical");
    let checked = checked_project_file(&project.join("docs/./guide.pdf"), &project);
    assert_eq!(
        checked,
        Ok(crate::recent_projects::strip_verbatim_prefix(real))
    );
}

/// A launcher may pick the viewer by content, so a `.pdf` or a picture that
/// holds something else (a web page) is refused; text types are not read
/// (#3248 review).
#[test]
fn a_pdf_or_picture_that_holds_something_else_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let project = dir.path().join("project");
    let page = b"<!doctype html><script>alert(1)</script>";
    write(&project.join("docs/page.pdf"), page);
    write(&project.join("docs/page.png"), page);
    write(
        &project.join("docs/shot.png"),
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR",
    );
    write(
        &project.join("docs/photo.JPG"),
        b"\xFF\xD8\xFF\xE0\0\x10JFIF",
    );
    write(&project.join("docs/notes.txt"), page);
    let checked =
        |relative: &str| checked_project_file(&project.join(relative), &project).map(|_| ());
    assert_eq!(checked("docs/page.pdf"), Err(LinkRefusal::NotItsType));
    assert_eq!(checked("docs/page.png"), Err(LinkRefusal::NotItsType));
    assert_eq!(checked("docs/shot.png"), Ok(()));
    assert_eq!(checked("docs/photo.JPG"), Ok(()));
    assert_eq!(checked("docs/notes.txt"), Ok(()), "text is not sniffed");
}
