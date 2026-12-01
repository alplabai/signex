use super::*;
use crate::library::editor::footprint::state::FootprintEditorState;

/// Pads at `at`, numbered `numbers`.
fn pads(at: &[(f64, f64)], numbers: &[&str]) -> Vec<crate::library::editor::footprint::EditorPad> {
    let mut state = FootprintEditorState::empty();
    let mut content = crate::library::editor::footprint::state::FootprintContent::empty();
    for (x, y) in at {
        state.add_pad_at(&mut content, *x, *y);
    }
    for (pad, number) in content.pads.iter_mut().zip(numbers) {
        pad.number = (*number).to_string();
    }
    content.pads
}

/// Mockup row 220's SOIC-8: the right column numbered the wrong way.
fn soic8_wrong() -> Vec<crate::library::editor::footprint::EditorPad> {
    let ys = [-1.905, -0.635, 0.635, 1.905];
    let mut at: Vec<(f64, f64)> = ys.iter().map(|y| (-2.7, *y)).collect();
    at.extend(ys.iter().map(|y| (2.7, *y)));
    pads(&at, &["1", "2", "3", "4", "5", "6", "7", "8"])
}

#[test]
fn the_next_number_counts_the_clicks_with_prefix_and_suffix() {
    let mut session = RenumberSession {
        start: "5".into(),
        prefix: "P".into(),
        ..RenumberSession::default()
    };
    assert_eq!(session.next_label().as_deref(), Some("P5"));
    session.done.push(DoneClick {
        at_mm: (0.0, 0.0),
        undo_depth: None,
    });
    assert_eq!(session.next_label().as_deref(), Some("P6"));
    session.start = "x".into();
    assert_eq!(session.next_label(), None);
    session.start = "1".into();
    session.step = "0".into();
    assert_eq!(session.next_label(), None);
}

#[test]
fn a_next_number_still_on_an_unclicked_pad_is_flagged() {
    let pads = pads(&[(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)], &["1", "2", "3"]);
    let mut session = RenumberSession {
        start: "2".into(),
        ..RenumberSession::default()
    };
    assert!(session.next_is_taken(&pads));
    session.done.push(DoneClick {
        at_mm: (1.0, 0.0),
        undo_depth: None,
    });
    // 3 is the next number now, and pad 3 has not been clicked.
    assert!(session.next_is_taken(&pads));
    session.start = "9".into();
    session.done.clear();
    assert!(!session.next_is_taken(&pads));
}

#[test]
fn down_then_up_changes_only_the_right_column() {
    let pads = soic8_wrong();
    let session = RenumberSession {
        mode: RenumberMode::Reenumerate,
        order: EnumerateOrder::DownThenUp,
        ..RenumberSession::default()
    };
    let all: Vec<usize> = (0..8).collect();
    let preview = session.preview(&pads, &all);
    assert!(preview.is_valid);
    assert_eq!(preview.kept, 4);
    let changes: Vec<(&str, &str)> = preview
        .rows
        .iter()
        .map(|r| (r.before.as_str(), r.after.as_str()))
        .collect();
    assert_eq!(changes, [("5", "8"), ("6", "7"), ("7", "6"), ("8", "5")]);
    assert!(preview.duplicates.is_empty());
    assert_eq!(preview.path, [0, 1, 2, 3, 7, 6, 5, 4]);
}

#[test]
fn numbers_outside_the_selection_that_would_repeat_are_named() {
    let pads = soic8_wrong();
    let session = RenumberSession {
        mode: RenumberMode::Reenumerate,
        order: EnumerateOrder::DownThenUp,
        ..RenumberSession::default()
    };
    // Only the right column is selected: 1..4 would be on both columns.
    let preview = session.preview(&pads, &[4, 5, 6, 7]);
    assert_eq!(preview.duplicates, ["1", "2", "3", "4"]);
}

#[test]
fn an_unreadable_start_or_an_empty_selection_turns_apply_off() {
    let pads = soic8_wrong();
    let mut session = RenumberSession::default();
    assert!(!session.preview(&pads, &[]).is_valid);
    session.start = "?".into();
    assert!(!session.preview(&pads, &[0, 1]).is_valid);
}

#[test]
fn the_pin_mapped_to_a_changing_pad_is_listed() {
    let pads = soic8_wrong();
    let mut session = RenumberSession {
        order: EnumerateOrder::DownThenUp,
        ..RenumberSession::default()
    };
    session.pin_names.insert("5".into(), "SDA".into());
    let all: Vec<usize> = (0..8).collect();
    let preview = session.preview(&pads, &all);
    assert_eq!(preview.rows[0].mapped_pin.as_deref(), Some("SDA"));
    assert_eq!(preview.rows[1].mapped_pin, None);
}
