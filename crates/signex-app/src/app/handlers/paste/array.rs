//! Paste Array (#1264): the dialog's handler and the one-undo-step commit.

use crate::app::command::{Planned, RunShown, run_click};
use crate::app::engine_ids::app_ids;
use iced::Task;
use signex_engine::Command;
use signex_i18n::RenderTranslatable as _;
use signex_types::schematic::Point;

use crate::app::{Message, PasteIntent, PasteRequest, Signex};
use crate::paste_array::{PasteArrayInput, PasteArrayMsg, PasteArrayState};

/// Width of the copy in the default X spacing is padded by this many grid
/// pitches so neighbouring copies do not touch.
const DEFAULT_GAP_PITCHES: f64 = 1.0;
/// X spacing when the copy has no measurable width.
const FALLBACK_SPACING_MM: f64 = 5.08;

impl Signex {
    /// Open the dialog for the in-app copy. The copy is the system
    /// clipboard's already when the request came through
    /// `handle_paste_text_read`.
    pub(crate) fn open_paste_array(&mut self) {
        let Some(copied) = self.interaction_state.clipboard.as_ref() else {
            crate::diagnostics::log_info(
                "Paste Array: nothing to paste yet; copy a selection first.",
            );
            return;
        };
        if !self.has_active_schematic() {
            return;
        }
        let grid = crate::canvas::grid::pitch_mm_exact(self.ui_state.grid_size_mm);
        let dx_mm = copied
            .bounds
            .map(|b| ((b.max_x - b.min_x) / grid).ceil() * grid + DEFAULT_GAP_PITCHES * grid)
            .filter(|dx| dx.is_finite() && *dx > 0.0)
            .unwrap_or(FALLBACK_SPACING_MM);
        self.ui_state.paste_array_opens += 1;
        let mut dialog = PasteArrayState::new(
            self.ui_state.unit,
            dx_mm,
            0.0,
            self.ui_state.increment_step,
            self.document_state.settings.paste_designators,
            copied.payload.item_count(),
            self.sheet_in_view().map(std::path::Path::to_path_buf),
        );
        dialog.id = self.ui_state.paste_array_opens;
        // The preview draws the copy's extent on the sheet grid and its
        // first label counted up.
        dialog.copy_size_mm = copied
            .bounds
            .map(|b| (b.max_x - b.min_x, b.max_y - b.min_y));
        dialog.grid_mm = grid;
        dialog.sample_label = copied
            .payload
            .fragment()
            .labels
            .iter()
            .map(|l| l.text.trim())
            .find(|text| !text.is_empty())
            .map(str::to_owned);
        self.ui_state.paste_array = Some(Box::new(dialog));
    }

    pub(crate) fn handle_paste_array_message(&mut self, msg: PasteArrayMsg) -> Task<Message> {
        self.close_paste_array_if_sheet_changed();
        let mut seeding = Task::none();
        let mut focus = Task::none();
        let preferred_step = self.ui_state.increment_step;
        if let Some(state) = self.ui_state.paste_array.as_mut() {
            match msg {
                PasteArrayMsg::CountChanged(text) => state.count = text,
                PasteArrayMsg::XSpacingChanged(text) => state.x_spacing = text,
                PasteArrayMsg::YSpacingChanged(text) => state.y_spacing = text,
                PasteArrayMsg::StepChanged(text) => state.step = text,
                PasteArrayMsg::CountUpToggled(on) => state.set_count_up(on, preferred_step),
                PasteArrayMsg::PreviewHovered(hover) => state.hover.update(hover),
                PasteArrayMsg::PreviewExpandToggled => {
                    state.preview_expanded = !state.preview_expanded;
                }
                PasteArrayMsg::PreviewCopyGrabbed { at, scale } => state.grab_first_copy(at, scale),
                PasteArrayMsg::PreviewCopyDragged(at) => state.drag_first_copy(at),
                PasteArrayMsg::PreviewCopyDropped => state.preview_drag = None,
                PasteArrayMsg::PreviewValueClicked(field) => {
                    state.start_preview_edit(field);
                    focus = iced::widget::operation::focus(iced::widget::Id::new(
                        crate::paste_array::PREVIEW_EDIT_INPUT_ID,
                    ));
                }
                PasteArrayMsg::PreviewEditSubmitted => state.finish_preview_edit(),
                // Esc ends a value typed on the drawing before it closes the
                // dialog; Cancel and the X always close.
                PasteArrayMsg::EscapePressed if state.cancel_preview_edit() => {}
                PasteArrayMsg::DesignatorsChosen(mode) => {
                    state.designators = mode;
                    if mode.reads_project() {
                        seeding = self.seed_paste_array();
                    }
                }
                PasteArrayMsg::ApplyPressed => {
                    let reads_project = state.designators.reads_project();
                    match super::settled::refuse_array(self) {
                        Some(why) => {
                            crate::diagnostics::log_worded_warning(why.render_en_us());
                            if reads_project {
                                seeding = self.seed_paste_array();
                            }
                        }
                        None => self.apply_paste_array(),
                    }
                }
                PasteArrayMsg::EscapePressed | PasteArrayMsg::Closed => {
                    self.ui_state.paste_array = None;
                }
            }
        }
        Task::batch([seeding, focus, self.finish_update()])
    }

    /// Read the project's numbers for a dialog that just chose Next free;
    /// OK waits for them.
    fn seed_paste_array(&mut self) -> Task<Message> {
        let request = PasteRequest {
            intent: PasteIntent::ArraySeed,
            epoch: self.interaction_state.placement_epoch,
            path: self.sheet_in_view().map(std::path::Path::to_path_buf),
            dialog: self.ui_state.paste_array.as_ref().map_or(0, |d| d.id),
            from_agent: false,
        };
        super::settled::read_numbers(self, request)
    }

    /// Close the dialog when the active sheet is not the one it was opened
    /// on, so an array never lands on a different sheet.
    pub(crate) fn close_paste_array_if_sheet_changed(&mut self) {
        let moved = self
            .ui_state
            .paste_array
            .as_ref()
            .is_some_and(|s| s.origin.as_deref() != self.sheet_in_view());
        if moved {
            self.ui_state.paste_array = None;
            crate::diagnostics::log_info("Paste Array closed: the active sheet changed");
        }
    }

    /// OK: place every copy as ONE engine batch, so one undo takes the whole
    /// array back. New copy `k` (1 to `new_copies`) sits `k` spacings from the original
    /// and its label numbers have moved `k` steps; designators follow the
    /// "Designators on paste" preference, numbered in turn across the copies.
    fn apply_paste_array(&mut self) {
        // The copy may have changed since the dialog opened (another Copy,
        // another window): the item cap is checked against the copy that is
        // about to be placed, and a refusal is logged by `input()`'s reason.
        let items = self
            .interaction_state
            .clipboard
            .as_ref()
            .map(|c| c.payload.item_count());
        if let (Some(items), Some(state)) = (items, self.ui_state.paste_array.as_mut()) {
            state.items_per_copy = items;
        }
        let Some(state) = self.ui_state.paste_array.as_ref() else {
            return;
        };
        if state.seed_pending && state.designators.reads_project() {
            crate::diagnostics::log_warning(
                "Paste Array: the project's designators are still being read; press OK again in a moment.",
            );
            return;
        }
        let input = match state.input() {
            Ok(input) => input,
            Err(reason) => {
                crate::diagnostics::log_warning(format!("Paste Array: {reason}"));
                return;
            }
        };
        let Some((payload, target, origin)) = self.prepared_paste() else {
            return;
        };
        let commands = match self.array_commands(&payload, &target, origin, input) {
            Ok(commands) => commands,
            Err(error) => {
                crate::diagnostics::log_warning(format!(
                    "Paste Array failed: the copies could not be placed ({error})."
                ));
                return;
            }
        };
        let planned = Planned {
            commands,
            kept: (),
            step: None,
        };
        if run_click(self, RunShown::COMMAND, planned).is_ok_and(|landed| landed.changed) {
            // A part from another project brings its picture (#4367).
            self.note_pasted_pictures(payload.fragment(), &target);
            self.ui_state.paste_array = None;
            crate::diagnostics::log_info(format!(
                "Paste Array: placed {} copies as one undo step.",
                input.new_copies
            ));
        } else {
            crate::diagnostics::log_warning(
                "Paste Array: nothing was placed; see the Messages panel for details.",
            );
        }
    }

    fn array_commands(
        &self,
        payload: &signex_engine::PlacementPayload,
        target: &std::path::Path,
        origin: Point,
        input: PasteArrayInput,
    ) -> Result<Vec<Command>, signex_engine::EngineError> {
        let mut numbering = self.paste_numbering_with(target, input.designators);
        // The bodies are registered once; the per-copy clones carry none.
        let mut commands = payload.register_commands();
        let bare = payload.without_bodies();
        for k in 1..=input.new_copies {
            let steps = i64::from(k) * i64::from(input.step);
            let copy = numbering.apply(&bare.with_labels_stepped(steps));
            let at = Point::new(
                origin.x + f64::from(k) * input.dx_mm,
                origin.y + f64::from(k) * input.dy_mm,
            );
            commands.extend(copy.place_commands(at, &mut app_ids())?);
        }
        Ok(commands)
    }
}

#[cfg(test)]
mod tests {
    use crate::app::{EditMsg, Message, Signex};
    use crate::paste_array::{PasteArrayField, PasteArrayMsg, PasteArrayState};
    use crate::paste_prefs::PasteDesignators;
    use signex_types::coord::Unit;

    /// An app with the dialog open on the active sheet, 10 mm apart.
    fn open_dialog() -> Signex {
        let _ = crate::diagnostics::init_logging();
        let (mut app, _task) = Signex::new();
        let origin = app.document_state.active_path.clone();
        let dialog =
            PasteArrayState::new(Unit::Mm, 10.0, 0.0, 1, PasteDesignators::Keep, 3, origin);
        app.ui_state.paste_array = Some(Box::new(dialog));
        app
    }

    fn send(app: &mut Signex, msg: PasteArrayMsg) {
        let _ = app.update(Message::Edit(EditMsg::PasteArray(msg)));
    }

    fn dialog(app: &Signex) -> &PasteArrayState {
        app.ui_state
            .paste_array
            .as_deref()
            .expect("the dialog is open")
    }

    /// Mockup row 69: a drag of copy 1 on the preview sets the spacing.
    #[test]
    fn dragging_first_copy_sets_the_spacing() {
        let mut app = open_dialog();
        // Pressed at 10 px per mm, moved 2.7 mm right and 2.54 mm down.
        send(
            &mut app,
            PasteArrayMsg::PreviewCopyGrabbed {
                at: (100.0, 50.0),
                scale: 10.0,
            },
        );
        send(&mut app, PasteArrayMsg::PreviewCopyDragged((127.0, 75.4)));
        send(&mut app, PasteArrayMsg::PreviewCopyDropped);
        let state = dialog(&app);
        assert_eq!(state.preview_drag, None);
        let input = state.input().unwrap();
        assert!((input.dx_mm - 12.7).abs() < 1e-9, "{}", input.dx_mm);
        assert!((input.dy_mm - 2.54).abs() < 1e-9, "{}", input.dy_mm);
    }

    /// Mockup row 69: a value clicked on the drawing is typed there; Esc
    /// puts it back and leaves the dialog open, a second Esc closes it.
    #[test]
    fn esc_ends_a_value_typed_on_the_drawing_before_it_closes() {
        let mut app = open_dialog();
        send(
            &mut app,
            PasteArrayMsg::PreviewValueClicked(PasteArrayField::Copies),
        );
        send(&mut app, PasteArrayMsg::CountChanged("6".into()));
        assert_eq!(dialog(&app).count, "6");
        send(&mut app, PasteArrayMsg::EscapePressed);
        assert_eq!(dialog(&app).count, "1");
        assert!(dialog(&app).preview_edit.is_none());
        send(&mut app, PasteArrayMsg::EscapePressed);
        assert!(app.ui_state.paste_array.is_none());

        let mut app = open_dialog();
        send(
            &mut app,
            PasteArrayMsg::PreviewValueClicked(PasteArrayField::Step),
        );
        send(&mut app, PasteArrayMsg::StepChanged("4".into()));
        send(&mut app, PasteArrayMsg::PreviewEditSubmitted);
        let state = dialog(&app);
        assert_eq!(
            (state.step.as_str(), state.preview_edit.is_none()),
            ("4", true)
        );
    }

    /// Mockup row 69: Esc on the drawing ends only the inline edit; Cancel
    /// and the header X close the dialog on the first press, edit or not.
    #[test]
    fn cancel_closes_at_once_with_a_value_typed_on_the_drawing() {
        let mut app = open_dialog();
        send(
            &mut app,
            PasteArrayMsg::PreviewValueClicked(PasteArrayField::Copies),
        );
        send(&mut app, PasteArrayMsg::CountChanged("6".into()));
        send(&mut app, PasteArrayMsg::Closed);
        assert!(app.ui_state.paste_array.is_none());

        let mut app = open_dialog();
        send(&mut app, PasteArrayMsg::EscapePressed);
        assert!(app.ui_state.paste_array.is_none(), "no edit open");
    }
}
