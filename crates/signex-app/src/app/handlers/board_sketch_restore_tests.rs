//! #4562: Restore of a board's recovery copy and an open sketch of that
//! board. Changes the board has not taken keep the copy out, as unsaved edits
//! of the board do; a sketch without changes does not. Real files, and the
//! copy is read by the real recovery store.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;
use signex_types::format::SnxPcb;
use signex_types::pcb::Point as BoardPoint;

use super::tests::{board_sketch_data, draw_closed_outline, send, sketching};
use crate::app::path_ops::settle_task;
use crate::app::{Message, Signex};
use crate::autosave::{AutosaveMsg, RecoveryChoice, RecoveryOffer, sidecar};

/// A board open in sketch mode, and an earlier run's copy of it with another
/// outline, on offer.
struct Offered {
    app: Signex,
    board: PathBuf,
    copy: PathBuf,
    copied_outline: Vec<BoardPoint>,
    _tmp: tempfile::TempDir,
}

fn offered() -> Offered {
    let (mut app, tmp) = sketching();
    crate::test_adapter::saves_to_disk(&mut app);
    let board = app.active_tab_path().expect("the board tab");
    assert_eq!(app.board_sketch_owed(), None, "fixture: nothing owed");

    let recovery = tmp.path().join("recovery");
    std::fs::create_dir(&recovery).expect("the recovery folder");
    let mut copied = app.document_state.pcb_board(&board).expect("held").clone();
    copied.outline = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
        .into_iter()
        .map(|(x, y)| BoardPoint::new(x, y))
        .collect();
    let copied_outline = copied.outline.clone();
    let copy = sidecar::sidecar_path(&recovery, &board);
    let text = SnxPcb::new(copied).write_string().expect("encodes");
    std::fs::write(&copy, text).expect("the copy");

    let autosave = &mut app.document_state.autosave;
    autosave.set_dir(Some(recovery));
    autosave.offer(RecoveryOffer {
        path: board.clone(),
        age_secs: 0,
        older_than_file: false,
        saved_age_secs: Some(0),
        checked_at: std::time::SystemTime::UNIX_EPOCH,
    });
    Offered {
        app,
        board,
        copy,
        copied_outline,
        _tmp: tmp,
    }
}

impl Offered {
    /// Draw an outline in the sketch, not applied to the board.
    fn draw(&mut self) {
        draw_closed_outline(&mut self.app);
        assert_eq!(self.app.board_sketch_owed().as_ref(), Some(&self.board));
    }

    fn outline(&self) -> Vec<BoardPoint> {
        let board = self.app.document_state.pcb_board(&self.board);
        board.expect("held").outline.clone()
    }

    fn offer(&self) -> Option<&Path> {
        let offer = self.app.document_state.autosave.current_offer();
        offer.map(|offer| offer.path.as_path())
    }

    /// Run `restore` with the sketch holding changes: the board, the sketch
    /// and the copy stay, and the person is told why.
    fn assert_kept_out_of_an_edited_sketch(&mut self, restore: iced::Task<Message>) {
        let (sketch, outline) = (board_sketch_data(&self.app), self.outline());
        let on_disk = std::fs::read(&self.copy).expect("the copy");

        settle_task(&mut self.app, restore);

        assert_eq!(self.app.board_sketch_owed().as_ref(), Some(&self.board));
        assert_eq!(board_sketch_data(&self.app), sketch, "the sketch is there");
        assert_eq!(self.outline(), outline, "the board is as it was");
        let kept = std::fs::read(&self.copy).expect("the copy is kept");
        assert_eq!(kept, on_disk);
        assert_eq!(self.offer(), Some(self.board.as_path()), "on offer again");
        let notice = self.app.document_view.error_notice.as_ref();
        let detail = notice.expect("the person is told").detail.render_en_us();
        assert!(detail.contains("was edited"), "{detail}");
    }
}

fn restore() -> Message {
    Message::Autosave(AutosaveMsg::Recovery(RecoveryChoice::Restore))
}

#[test]
fn a_sketch_changed_before_restore_is_clicked_keeps_the_copy_out() {
    let mut f = offered();
    f.draw();

    let restoring = f.app.update(restore());

    f.assert_kept_out_of_an_edited_sketch(restoring);
}

#[test]
fn a_sketch_changed_while_the_copy_is_read_keeps_the_copy_out() {
    let mut f = offered();
    let restoring = f.app.update(restore());
    f.draw();

    f.assert_kept_out_of_an_edited_sketch(restoring);
}

#[test]
fn a_sketch_without_changes_lets_the_copy_in() {
    let mut f = offered();
    assert_ne!(f.outline(), f.copied_outline, "fixture");

    send(&mut f.app, restore());

    assert_eq!(f.outline(), f.copied_outline, "the copy is in");
    assert!(f.app.document_state.is_document_dirty(&f.board));
    assert!(f.app.document_view.error_notice.is_none());
    assert_eq!(f.offer(), None);
}
