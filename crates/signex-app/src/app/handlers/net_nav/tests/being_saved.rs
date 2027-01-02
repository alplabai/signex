//! A step or a jump to a sheet whose save still runs (#4564): nothing opens,
//! and the view, its selection and the way back stay as they were.

use signex_types::schematic::SelectedKind;

use super::fixture::*;
use crate::app::NetNavMsg;
use crate::test_scope::OwnLines;

const REFUSED: &str = "is still running, so it was not opened";

#[test]
fn back_to_a_sheet_being_saved_stays_and_can_be_taken_after_the_save() {
    let mut p = project();
    p.save_closed_mid();
    p.select(ROOT_R1, SelectedKind::Symbol);
    let (root, mid) = (p.root.clone(), p.mid.clone());
    let picked = p.selected();
    let caught = OwnLines::begin();

    p.send_opening(NetNavMsg::SheetBackRequested);

    assert!(caught.said(REFUSED));
    assert!(!p.has_tab(&mid));
    assert_eq!(p.active(), Some(root.clone()));
    assert_eq!(p.selected(), picked);
    let history = &p.app.document_view.net_nav.history;
    assert_eq!(
        history.peek(false),
        Some(mid.as_path()),
        "still a step back"
    );
    assert_eq!(history.peek(true), None, "and no step was taken");

    p.end_save();
    p.send_opening(NetNavMsg::SheetBackRequested);
    assert_eq!(p.active(), Some(mid));
    let history = &p.app.document_view.net_nav.history;
    assert_eq!(history.peek(true), Some(root.as_path()));
}

#[test]
fn a_jump_to_a_partner_on_a_sheet_being_saved_keeps_the_view_and_the_selection() {
    let mut p = project();
    p.save_closed_mid();
    p.select(ROOT_VCC, SelectedKind::Label);
    let (root, mid) = (p.root.clone(), p.mid.clone());
    let picked = p.selected();
    let caught = OwnLines::begin();

    p.send_settled(NetNavMsg::PartnerJumpRequested);

    assert!(caught.said(REFUSED), "the partner is on that sheet");
    assert!(!p.has_tab(&mid));
    assert_eq!(p.active(), Some(root));
    assert_eq!(p.selected(), picked);
    let history = &p.app.document_view.net_nav.history;
    assert_eq!(history.peek(false), Some(mid.as_path()));

    p.end_save();
    p.send_opening(NetNavMsg::PartnerJumpRequested);
    assert_eq!(p.active(), Some(mid));
}
