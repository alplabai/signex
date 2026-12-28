//! #4367, #4381 review: a part pasted into another project notes its picture
//! only once it has landed, and a save before the picture's read lands keeps
//! the sheet unsaved, so a close or quit cannot drop the copy it owes.

use std::path::{Path, PathBuf};

use signex_types::schematic::{SchImage, SelectedItem, SelectedKind};

use super::tests::{app_in, empty_sheet, land_image_messages, write};
use super::tests_symbol::{picture_of, png_bytes, sheet_with_part};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{EditMsg, Message, PasteIntent, PasteRequest, Signex};

/// Project A holds the picture on disk and a part that draws it; the part is
/// copied and the paste armed on a new sheet of project B, not placed yet.
struct ArmedPaste {
    app: Signex,
    target: PathBuf,
    image: SchImage,
    bytes: Vec<u8>,
    /// Project A's folder: bound by each test, so it outlives the reads.
    a: tempfile::TempDir,
    b: tempfile::TempDir,
}

fn armed_paste() -> ArmedPaste {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    let part = uuid::Uuid::from_u128(0x4381_0007);
    let mut sheet = sheet_with_part(&image, false);
    sheet.symbols[0].uuid = part;
    let (mut app, _) = app_in(a.path(), sheet);
    write(&a.path().join(&image.file), &bytes);

    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(part, SelectedKind::Symbol)];
    // The task writes the system clipboard, which needs a window.
    let _ = app.update(Message::Edit(EditMsg::Copy));
    assert!(app.interaction_state.clipboard.is_some(), "control: copied");

    let target = b.path().join("b.snxsch");
    add_sheet_with(&mut app, &target, empty_sheet());
    app.document_state.settings.paste_designators = crate::paste_prefs::PasteDesignators::Keep;
    // The task reads the system clipboard: its answer is given by hand.
    let _ = app.update(Message::Edit(EditMsg::Paste));
    let request = PasteRequest {
        intent: PasteIntent::Paste,
        epoch: app.interaction_state.placement_epoch,
        path: Some(target.clone()),
        dialog: 0,
        from_agent: false,
    };
    let task = app.update(Message::Edit(EditMsg::PasteTextRead {
        request,
        text: None,
    }));
    land_image_messages(&mut app, task);
    assert!(
        app.interaction_state.placement.is_some(),
        "control: the paste is on the cursor"
    );
    ArmedPaste {
        app,
        target,
        image,
        bytes,
        a,
        b,
    }
}

fn b_holds(b: &Path, image: &SchImage) -> bool {
    b.join(&image.file).exists()
}

/// Start and land the pasted pictures' reads, place after place (the
/// target's own folder, then the other projects), until none is left: each
/// landed read's update starts the next one, and its task is landed too.
fn land_pasted_reads(app: &mut Signex) {
    let mut tasks = vec![app.request_image_loads()];
    for _ in 0..8 {
        let Some(task) = tasks.pop() else {
            return;
        };
        for message in crate::persist::run_task::outputs(task) {
            if matches!(message, Message::Edit(EditMsg::Images(_))) {
                tasks.push(app.update(message));
            }
        }
    }
}

/// Click the armed paste down on B.
fn click(app: &mut Signex) -> iced::Task<Message> {
    app.update(Message::CanvasEvent(crate::canvas::CanvasEvent::Clicked {
        world_x: 101.6,
        world_y: 101.6,
    }))
}

#[test]
fn a_picture_the_target_project_already_holds_needs_no_copy() {
    let ArmedPaste {
        mut app,
        target,
        image,
        bytes,
        a: _a,
        b,
    } = armed_paste();
    write(&b.path().join(&image.file), &bytes);
    let task = click(&mut app);
    assert!(
        !app.document_state.pasted_pictures.is_empty(),
        "control: the picture is noted"
    );
    land_image_messages(&mut app, task);
    land_pasted_reads(&mut app);

    assert!(app.document_state.pasted_pictures.is_empty(), "read landed");
    let root = app.image_root(&target);
    assert!(
        !(app.document_state.image_copies.iter()).any(|copy| copy.root == root),
        "B's own file is read first, so no copy is owed"
    );
    assert!(
        !app.ui_state.image_cache.has_warned(&target),
        "nothing said"
    );
    app.try_save_dirty_path(&target)
        .expect("control: B is saved");
    assert!(
        !app.document_state.is_document_dirty(&target),
        "nothing keeps B unsaved"
    );
}

#[test]
fn a_cancelled_paste_reads_nothing_and_says_nothing() {
    let ArmedPaste {
        mut app,
        target,
        image,
        a: _a,
        b,
        ..
    } = armed_paste();
    assert!(
        app.document_state.pasted_pictures.is_empty(),
        "nothing is noted before the part lands"
    );

    // What Esc does to a part on the cursor.
    app.cancel_placement_session();
    let task = app.finish_update();
    land_image_messages(&mut app, task);
    assert!(
        app.interaction_state.placement.is_none(),
        "control: the paste is cancelled"
    );
    let task = app.request_image_loads();
    land_image_messages(&mut app, task);

    assert!(
        app.document_state.pasted_pictures.is_empty(),
        "no read queued"
    );
    let root = app.image_root(&target);
    assert!(
        !(app.document_state.image_copies.iter()).any(|copy| copy.root == root),
        "no copy owed to B"
    );
    assert!(
        !app.ui_state.image_cache.has_warned(&target),
        "nothing said"
    );
    assert!(!b_holds(b.path(), &image), "nothing written");
}

#[test]
fn a_save_before_the_pasted_picture_is_read_keeps_the_sheet_unsaved() {
    let ArmedPaste {
        mut app,
        target,
        image,
        bytes,
        a: _a,
        b,
    } = armed_paste();
    let read = click(&mut app);
    let pasted = app.document_state.engines[&target].document().clone();
    assert_eq!(pasted.symbols.len(), 1, "control: the part landed in B");
    assert!(
        (app.document_state.pasted_pictures.iter()).any(|p| p.sheet == target),
        "control: the picture's read is pending: {:?}",
        app.document_state.pasted_pictures
    );

    // Saved while the read is still running: the sheet owes the picture, so
    // it stays unsaved and the close and quit gates ask about it.
    app.try_save_dirty_path(&target)
        .expect("control: B is saved");
    assert!(target.exists(), "control: B's sheet is written");
    assert!(!b_holds(b.path(), &image), "control: no copy yet");
    assert!(
        app.document_state.is_document_dirty(&target),
        "a sheet whose pasted picture is still being read reads unsaved"
    );

    // The read lands: the copy is owed, and the next save writes it.
    land_image_messages(&mut app, read);
    land_pasted_reads(&mut app);
    assert!(
        app.document_state.pasted_pictures.is_empty(),
        "read landed: {:?}, B warned {}",
        app.document_state.pasted_pictures,
        app.ui_state.image_cache.has_warned(&target)
    );
    assert!(
        app.document_state.is_document_dirty(&target),
        "the copy is owed until a save writes it"
    );
    app.try_save_dirty_path(&target)
        .expect("control: B is saved again");
    assert!(b_holds(b.path(), &image), "the copy is written");
    assert_eq!(
        std::fs::read(b.path().join(&image.file)).unwrap(),
        bytes,
        "the copy is A's picture"
    );
    assert!(
        !app.document_state.is_document_dirty(&target),
        "nothing is owed any more"
    );
}
