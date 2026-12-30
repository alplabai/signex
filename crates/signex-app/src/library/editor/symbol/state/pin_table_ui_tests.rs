use super::*;

const SHEET: &str = "1\tOUTA\tO\tOutput channel A\n\
                     2\t\u{2013}INA\tI\tInverting input channel A\n\
                     \n\
                     4\tV\u{2013}\tP\tNegative supply\n";

fn draft(text: &str) -> PasteDraft {
    PasteDraft {
        content: text_editor::Content::with_text(text),
        ..PasteDraft::default()
    }
}

#[test]
fn rows_are_read_through_the_default_column_map() {
    let rows = draft(SHEET).rows();
    assert_eq!(rows.len(), 3, "the blank line is skipped");
    assert_eq!(rows[0].number.as_deref(), Some("1"));
    assert_eq!(rows[0].name.as_deref(), Some("OUTA"));
    assert_eq!(rows[0].electrical, Some(PinDirection::Output));
    assert_eq!(rows[0].description.as_deref(), Some("Output channel A"));
    assert_eq!(rows[1].name.as_deref(), Some("\u{2212}INA"));
    assert_eq!(rows[2].electrical, Some(PinDirection::PowerInput));
    assert_eq!(rows[2].part, None);
}

#[test]
fn a_remapped_column_is_read_as_its_new_field() {
    let mut ui = PinTableUi {
        paste: Some(draft("1\tOUTA\t2\t3.5")),
        ..PinTableUi::default()
    };
    assert!(ui.apply(&PinTableMsg::PasteColumnMapped(2, PasteField::Part)));
    assert!(ui.apply(&PinTableMsg::PasteColumnMapped(3, PasteField::Length)));
    let rows = ui.paste.as_ref().map(PasteDraft::rows).unwrap_or_default();
    assert_eq!(rows[0].part, Some(2));
    assert_eq!(rows[0].length, Some(3.5));
    assert_eq!(rows[0].electrical, None);
}

#[test]
fn ticks_bulk_fields_and_the_paste_box_are_tab_state() {
    let mut ui = PinTableUi::default();
    assert!(ui.apply(&PinTableMsg::RowChecked(2, true)));
    assert!(ui.apply(&PinTableMsg::RowChecked(5, true)));
    assert!(ui.apply(&PinTableMsg::RowChecked(2, false)));
    assert_eq!(ui.checked.iter().copied().collect::<Vec<_>>(), [5]);
    assert!(ui.apply(&PinTableMsg::AllChecked(vec![0, 1], true)));
    assert_eq!(ui.checked.len(), 3);
    // Untick all unticks the listed rows only; row 5 is filtered out.
    assert!(ui.apply(&PinTableMsg::AllChecked(vec![0, 1], false)));
    assert_eq!(ui.checked.iter().copied().collect::<Vec<_>>(), [5]);
    assert!(ui.apply(&PinTableMsg::AllChecked(vec![5], false)));
    assert!(ui.checked.is_empty());
    assert!(ui.apply(&PinTableMsg::BulkLengthChanged("5.08".into())));
    assert!(ui.apply(&PinTableMsg::BulkHiddenPicked(Some(true))));
    assert_eq!(ui.bulk.length, "5.08");
    assert_eq!(ui.bulk.hidden, Some(true));
    assert!(ui.apply(&PinTableMsg::PasteToggled));
    assert!(ui.paste.is_some());
    assert!(ui.apply(&PinTableMsg::PasteModePicked(PasteMode::Append)));
    assert_eq!(ui.paste.as_ref().map(|p| p.mode), Some(PasteMode::Append));
    assert!(ui.apply(&PinTableMsg::PasteCancelled));
    assert!(ui.paste.is_none());
    assert!(ui.apply(&PinTableMsg::IssuesOnlyToggled));
    assert!(ui.issues_only);
}

#[test]
fn symbol_edits_are_left_to_the_caller() {
    let mut ui = PinTableUi::default();
    for msg in [
        PinTableMsg::BulkApplied,
        PinTableMsg::AddPinPressed,
        PinTableMsg::DeleteSelectedPressed,
        PinTableMsg::PasteApplied,
    ] {
        assert!(!ui.apply(&msg), "{msg:?}");
    }
    assert_eq!(ui, PinTableUi::default());
}

#[test]
fn ticks_of_pins_that_are_gone_are_dropped() {
    let mut ui = PinTableUi::default();
    ui.checked.extend([1, 4, 7]);
    ui.keep_checks_below(5);
    assert_eq!(ui.checked.iter().copied().collect::<Vec<_>>(), [1, 4]);
}

#[test]
fn ticks_left_after_a_delete_follow_their_pins() {
    let mut ui = PinTableUi::default();
    ui.checked.extend([0, 1, 2, 3, 6]);
    ui.forget_removed(&[0, 3].into_iter().collect());
    assert_eq!(ui.checked.iter().copied().collect::<Vec<_>>(), [0, 1, 4]);
}

/// #2817: `edit_symbol_pins` reads its `paste` text through the same map
/// as the Paste rows box, so both read a sheet alike.
#[test]
fn the_box_and_a_bare_column_map_read_the_same_rows() {
    let mut box_draft = draft("1\tOUTA\t2\t3.5\textra");
    box_draft.columns = vec![
        PasteField::Number,
        PasteField::Name,
        PasteField::Part,
        PasteField::Length,
    ];
    let bare = read_mapped(&box_draft.content.text(), &box_draft.columns);
    assert_eq!(bare, box_draft.rows());
    assert_eq!(bare[0].part, Some(2));
    assert_eq!(bare[0].length, Some(3.5));
    assert_eq!(bare[0].description, None, "column 5 is past the defaults");
    assert_eq!(field_at(&[], 1), PasteField::Name, "the default map");
    assert_eq!(field_at(&[], 9), PasteField::Ignore);
    assert_eq!(read_mapped(SHEET, &[]), draft(SHEET).rows());
}
