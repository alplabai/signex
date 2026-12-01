//! The Renumber Pads panel model (mockup row 220), read off the editor.

use crate::app::FootprintDocument;
use crate::panels::RenumberPanel;

/// The tool's panel while it runs; `None` otherwise.
pub(super) fn renumber_panel(editor: &FootprintDocument) -> Option<RenumberPanel> {
    let session = editor.gui.state.renumber.as_deref()?;
    let selected = editor.gui.state.selected_pad_indices(&editor.draft.content);
    let preview = session.preview(&editor.draft.content.pads, &selected);
    let left_out_numbers = preview
        .left_out
        .iter()
        .filter_map(|&i| editor.draft.content.pads.get(i))
        .map(|pad| pad.number.clone())
        .collect();
    Some(RenumberPanel {
        mode: session.mode,
        pad_count: editor.draft.content.pads.len(),
        done_count: session.done.len(),
        selected_count: selected.len(),
        start: session.start.clone(),
        step: session.step.clone(),
        prefix: session.prefix.clone(),
        suffix: session.suffix.clone(),
        is_start_valid: session.start_label().is_some(),
        is_step_valid: session.step_value().is_some(),
        next: session.next_label(),
        next_is_taken: session.next_is_taken(&editor.draft.content.pads),
        order: session.order,
        corner: session.corner,
        bga_rows: session.bga_rows,
        skip_letters: session.skip_letters,
        preview,
        pins_note: session.pins_note,
        left_out_numbers,
    })
}
