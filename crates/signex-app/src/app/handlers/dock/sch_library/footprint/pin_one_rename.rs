//! The Pin 1 marker follows its pad while the pad's Designator is typed
//! (#4219). The field sends every keystroke, and the marker names a pad by
//! its number, so a keystroke can pass through another pad's number: with
//! pads `P1` and `S1` and the marker on `S1`, typing `P10` over `S1` passes
//! through `P1`. Each keystroke of one typing run (the one undo step its
//! keystrokes share) is therefore followed from the pads and the setting as
//! the run began, not from the keystroke before, so the marker stays with
//! the pad being typed in and ends on its last number.

use signex_library::primitive::footprint::Pad;

use crate::app::FootprintDocument;

/// The pads and the Pin 1 setting of the active footprint as the typing
/// run in pad `idx`'s Designator began.
pub(in crate::app::handlers::dock::sch_library) struct RunStart {
    pads: Vec<Pad>,
    pin_one_pad: Option<String>,
}

/// Where the typing run that a keystroke into pad `idx`'s Designator joins
/// began: the run's undo step when the keystroke continues it, else the
/// footprint as it is now.
pub(in crate::app::handlers::dock::sch_library) fn run_start(
    editor: &FootprintDocument,
    idx: usize,
) -> RunStart {
    let draft = &editor.draft;
    let key = (("pad_number", idx as u128), draft.active_idx);
    let step = (draft.last_edit_key == Some(key))
        .then(|| draft.history.undo_steps().last())
        .flatten();
    let started = step.and_then(|step| step.file.footprints.get(step.active_idx));
    let footprint = started.unwrap_or_else(|| draft.primitive());
    RunStart {
        pads: footprint.pads.clone(),
        pin_one_pad: footprint.generated.pin_one_pad.clone(),
    }
}

/// After a keystroke of the run that began at `start`: the setting the run
/// leads to, followed from its start; the silkscreen is baked again when it
/// changed. Whether it changed.
pub(in crate::app::handlers::dock::sch_library) fn follow_from(
    editor: &mut FootprintDocument,
    start: RunStart,
) -> bool {
    let footprint = editor.draft.primitive_mut();
    let mut generated = footprint.generated.clone();
    generated.pin_one_pad = start.pin_one_pad;
    generated.follow_renamed_pad(&start.pads, &footprint.pads);
    if generated.pin_one_pad == footprint.generated.pin_one_pad {
        return false;
    }
    footprint.generated.pin_one_pad = generated.pin_one_pad;
    signex_bake::bake_generated(footprint);
    editor.mark_dirty();
    editor.gui.canvas_cache.clear();
    true
}
