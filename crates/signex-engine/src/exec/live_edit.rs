//! A drawing field previewed while it is typed (#2768): every keystroke is in
//! the document, none is in the history until the edit is committed, and a
//! cancel puts the sheet back.
//!
//! Anything else that lands in the history, an undo, a redo, a transaction or
//! a save first commits the open edit as its own step, so no other entry can
//! capture a preview in its pre-image.

use crate::*;
use signex_types::schematic::SchDrawing;

/// The open preview: the sheet before it and what it touches.
#[derive(Debug)]
pub(crate) struct LiveEdit {
    before: SchematicSheet,
    drawing: uuid::Uuid,
    patch: PatchPair,
    /// When it opened: the step it lands as is the work of whoever opened
    /// it (#3067).
    opened: crate::provenance::StepMark,
}

/// A typed drawing laid aside for an undo, with when it was opened.
pub(crate) struct SetAsideEdit {
    drawing: SchDrawing,
    /// The drawing as it was when the typing began.
    base: Option<SchDrawing>,
    opened: crate::provenance::StepMark,
}

/// What two moves of the sheet repaint together: both documents' parts, and
/// one semantic patch when they agree, else the whole document.
pub(crate) fn joined_patches(a: Option<PatchPair>, b: Option<PatchPair>) -> Option<PatchPair> {
    match (a, b) {
        (Some(a), Some(b)) => Some(PatchPair {
            semantic: if a.semantic == b.semantic {
                a.semantic
            } else {
                SemanticPatch::DocumentReplaced
            },
            document: a.document | b.document,
        }),
        (a, b) => a.or(b),
    }
}

/// `current` with the fields `typed` changed from `base` set on it, so a
/// change the drawing took since `base` is not overwritten. `None` when the
/// result cannot be read back.
fn carry_typed_fields(
    base: &SchDrawing,
    typed: &SchDrawing,
    current: &SchDrawing,
) -> Option<SchDrawing> {
    let (base, typed) = (
        serde_json::to_value(base).ok()?,
        serde_json::to_value(typed).ok()?,
    );
    let mut merged = serde_json::to_value(current).ok()?;
    carry_changed(&base, &typed, &mut merged);
    serde_json::from_value(merged).ok()
}

fn carry_changed(
    base: &serde_json::Value,
    typed: &serde_json::Value,
    onto: &mut serde_json::Value,
) {
    use serde_json::Value;
    if base == typed {
        return;
    }
    let (Value::Object(base), Value::Object(typed), Value::Object(onto_fields)) =
        (base, typed, &mut *onto)
    else {
        *onto = typed.clone();
        return;
    };
    for (key, typed_value) in typed {
        match (base.get(key), onto_fields.contains_key(key)) {
            (Some(base_value), true) => {
                if let Some(onto_value) = onto_fields.get_mut(key) {
                    carry_changed(base_value, typed_value, onto_value);
                }
            }
            _ => {
                onto_fields.insert(key.clone(), typed_value.clone());
            }
        }
    }
}

impl Engine {
    /// Show `drawing` in the document without a history entry. The first
    /// call opens the edit; a call for another drawing commits the open one.
    /// Refused inside a batch or a transaction.
    pub fn preview_drawing(&mut self, drawing: SchDrawing) -> Result<CommandResult, EngineError> {
        if self.history_suppressed || self.transaction.is_some() {
            return Err(EngineError::TransactionOpen);
        }
        let id = drawing.uuid();
        if self.live_edit.as_ref().is_some_and(|l| l.drawing != id) {
            self.commit_live_edit();
        }
        let before = self.live_edit.is_none().then(|| self.document.clone());
        let opened = crate::provenance::step_mark();
        self.field_edit_run = None;
        self.history_suppressed = true;
        let result = self.execute(Command::UpdateSchDrawing { drawing });
        self.history_suppressed = false;
        if let Some(patch) = result.as_ref().ok().and_then(|done| done.patch_pair)
            && let Some(before) = before
        {
            self.live_edit = Some(LiveEdit {
                before,
                drawing: id,
                patch,
                opened,
            });
        }
        result
    }

    /// The sheet without an open preview: what the history's steps reach.
    pub(crate) fn committed_document(&self) -> &SchematicSheet {
        self.live_edit
            .as_ref()
            .map_or(&self.document, |live| &live.before)
    }

    /// The drawing an open preview is editing.
    pub fn live_edit_drawing(&self) -> Option<uuid::Uuid> {
        self.live_edit.as_ref().map(|live| live.drawing)
    }

    /// End the preview as one history entry. `None` when none is open, or
    /// when the drawings ended as they began, which records nothing.
    pub fn commit_live_edit(&mut self) -> Option<PatchPair> {
        let live = self.live_edit.take()?;
        let ended_as_it_began = live.before.drawings == self.document.drawings;
        self.land_live_edit(live, ended_as_it_began)
    }

    /// [`Engine::commit_live_edit`] for an edit that has already changed the
    /// document: the preview ended at `pre_image`, that edit's snapshot.
    pub(crate) fn commit_live_edit_under(&mut self, pre_image: &SchematicSheet) {
        if let Some(live) = self.live_edit.take() {
            let ended_as_it_began = live.before.drawings == pre_image.drawings;
            self.land_live_edit(live, ended_as_it_began);
        }
    }

    fn land_live_edit(&mut self, live: LiveEdit, ended_as_it_began: bool) -> Option<PatchPair> {
        if ended_as_it_began {
            return None;
        }
        self.record_history_opened(live.before, live.patch, None, Some(live.opened));
        Some(live.patch)
    }

    /// End the preview by putting the sheet back. The patch to repaint, or
    /// `None` when none was open.
    pub fn cancel_live_edit(&mut self) -> Option<PatchPair> {
        let live = self.live_edit.take()?;
        self.document = live.before;
        self.bump_revision();
        Some(live.patch)
    }

    /// Lay the open preview aside for an undo of a step under it: the sheet
    /// goes back to the committed one and the drawing as typed is returned,
    /// for [`Engine::land_set_aside_edit`] once the undo is done.
    pub(crate) fn set_aside_live_edit(&mut self) -> Option<SetAsideEdit> {
        let live = self.live_edit.as_ref()?;
        let (id, opened) = (live.drawing, live.opened);
        let typed = self.document.drawings.iter().find(|d| d.uuid() == id);
        let typed = typed.cloned();
        let base = live
            .before
            .drawings
            .iter()
            .find(|d| d.uuid() == id)
            .cloned();
        self.cancel_live_edit();
        typed.map(|drawing| SetAsideEdit {
            drawing,
            base,
            opened,
        })
    }

    /// Land a drawing set aside by [`Engine::set_aside_live_edit`] as its own
    /// step, when it still exists. The patch covers `undone` and the edit.
    /// Never `Err`: the undo has already moved the sheet, so a value the
    /// sheet refuses (a drawing the undo locked) is dropped with a notice,
    /// as a value whose drawing went is (#4176). The refused edit changed
    /// nothing.
    pub(crate) fn land_set_aside_edit(
        &mut self,
        typed: Option<SetAsideEdit>,
        undone: Option<PatchPair>,
    ) -> Result<Option<PatchPair>, EngineError> {
        let Some(SetAsideEdit {
            drawing,
            base,
            opened,
        }) = typed
        else {
            return Ok(undone);
        };
        let Some(current) = self
            .document
            .drawings
            .iter()
            .find(|d| d.uuid() == drawing.uuid())
        else {
            // The undone step made the drawing; its typed value has nowhere to go.
            self.notices.push(EngineNotice::TypedDrawingEditDropped);
            return Ok(undone);
        };
        // Only what was typed goes back: the undone step may have changed
        // other fields of this drawing, and those stay undone.
        let drawing = match &base {
            Some(base) => carry_typed_fields(base, &drawing, current).unwrap_or(drawing),
            None => drawing,
        };
        if &drawing == current {
            return Ok(undone);
        }
        let landed = if self.history_suppressed || self.transaction.is_some() {
            self.execute(Command::UpdateSchDrawing { drawing })
        } else {
            // Record it under the time the person opened it, so the request
            // that discarded does not take it as its own (#3067).
            let before = self.document.clone();
            self.history_suppressed = true;
            let result = self.execute(Command::UpdateSchDrawing { drawing });
            self.history_suppressed = false;
            if let Ok(landed) = &result
                && let Some(patch) = landed.patch_pair
            {
                self.record_history_opened(before, patch, None, Some(opened));
            }
            result
        };
        let landed = match landed {
            Ok(landed) => landed.patch_pair,
            Err(_) => {
                self.notices.push(EngineNotice::TypedDrawingEditRefused);
                None
            }
        };
        Ok(joined_patches(undone, landed))
    }

    /// [`Engine::serialize_with_extents`] of the sheet without an open
    /// preview, for a recovery copy taken while a value is being typed.
    pub fn serialize_committed_with_extents(
        &self,
        measure: impl FnMut(&signex_types::schematic::TextProbe<'_>) -> Option<f64>,
    ) -> Result<String, EngineError> {
        let committed = self.live_edit.as_ref().map(|live| &live.before);
        let mut sheet = committed.unwrap_or(&self.document).clone();
        sheet.text_extents = sheet.text_extents.refreshed(&sheet, measure);
        Self::encode(sheet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::test_sheet;
    use signex_types::schematic::{FillType, NoConnect, Point};

    fn rect(id: uuid::Uuid, right: f64) -> SchDrawing {
        SchDrawing::Rect {
            uuid: id,
            start: Point::new(0.0, 0.0),
            end: Point::new(right, 10.0),
            width: 0.2,
            fill: FillType::None,
            stroke_color: None,
            locked: false,
        }
    }

    fn engine() -> (Engine, uuid::Uuid) {
        let id = uuid::Uuid::now_v7();
        let mut sheet = test_sheet();
        sheet.drawings.push(rect(id, 20.0));
        let mut engine = Engine::new(sheet).unwrap();
        engine.mark_saved();
        (engine, id)
    }

    fn right(engine: &Engine) -> f64 {
        match &engine.document().drawings[0] {
            SchDrawing::Rect { end, .. } => end.x,
            other => panic!("not a rectangle: {other:?}"),
        }
    }

    #[test]
    fn a_preview_is_in_the_document_and_not_in_the_history() {
        let (mut engine, id) = engine();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        engine.preview_drawing(rect(id, 40.0)).unwrap();
        assert_eq!(right(&engine), 40.0);
        assert!(!engine.can_undo());
        assert!(engine.is_at_save_point());
    }

    #[test]
    fn a_commit_is_one_step_back_to_the_value_before_the_first_keystroke() {
        let (mut engine, id) = engine();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        engine.preview_drawing(rect(id, 40.0)).unwrap();
        assert!(engine.commit_live_edit().is_some());
        assert_eq!(engine.history.undo_len(), 1);
        engine.undo().unwrap();
        assert_eq!(right(&engine), 20.0);
        assert!(engine.is_at_save_point());
    }

    #[test]
    fn a_cancel_restores_the_sheet_and_records_nothing() {
        let (mut engine, id) = engine();
        let revision = engine.revision();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        assert!(engine.cancel_live_edit().is_some());
        assert_eq!(right(&engine), 20.0);
        assert!(!engine.can_undo());
        assert_ne!(engine.revision(), revision, "a cache must repaint");
    }

    #[test]
    fn typing_the_old_value_back_records_nothing() {
        let (mut engine, id) = engine();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        engine.preview_drawing(rect(id, 20.0)).unwrap();
        assert!(engine.commit_live_edit().is_none());
        assert!(!engine.can_undo());
    }

    /// The next edit's pre-image holds the preview, so the preview must be
    /// the step under it: two undos walk back through both.
    #[test]
    fn another_edit_commits_the_preview_as_its_own_step_first() {
        let (mut engine, id) = engine();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        engine
            .execute(Command::PlaceNoConnect {
                no_connect: NoConnect {
                    uuid: uuid::Uuid::now_v7(),
                    position: Point::new(0.0, 0.0),
                },
            })
            .unwrap();
        assert_eq!(engine.live_edit_drawing(), None);
        assert_eq!(engine.history.undo_len(), 2);
        engine.undo().unwrap();
        assert_eq!(right(&engine), 30.0);
        assert!(engine.document().no_connects.is_empty());
        engine.undo().unwrap();
        assert_eq!(right(&engine), 20.0);
    }

    /// The edit puts the saved value back, but its pre-image holds the
    /// preview: the preview stays a step, so undo reaches the saved value.
    #[test]
    fn an_edit_restoring_the_old_value_keeps_the_preview_as_a_step() {
        let (mut engine, id) = engine();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        engine
            .execute(Command::UpdateSchDrawing {
                drawing: rect(id, 20.0),
            })
            .unwrap();
        assert_eq!(engine.history.undo_len(), 2);
        engine.undo().unwrap();
        assert_eq!(right(&engine), 30.0);
        assert!(!engine.is_at_save_point());
        engine.undo().unwrap();
        assert_eq!(right(&engine), 20.0);
        assert!(engine.is_at_save_point());
    }

    #[test]
    fn undo_takes_back_the_open_preview_and_redo_returns_it() {
        let (mut engine, id) = engine();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        engine.undo().unwrap();
        assert_eq!(right(&engine), 20.0);
        engine.redo().unwrap();
        assert_eq!(right(&engine), 30.0);
    }

    #[test]
    fn a_save_point_taken_with_a_preview_open_includes_it() {
        let (mut engine, id) = engine();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        engine.mark_saved();
        assert_eq!(engine.live_edit_drawing(), None);
        assert!(engine.is_at_save_point());
        engine.undo().unwrap();
        assert!(!engine.is_at_save_point());
    }

    /// A recovery copy taken mid-typing holds the sheet without the preview.
    #[test]
    fn the_committed_serialization_leaves_out_an_open_preview() {
        let (mut engine, id) = engine();
        let before = engine.serialize_with_extents(|_| None).unwrap();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        assert_ne!(engine.serialize_with_extents(|_| None).unwrap(), before);
        assert_eq!(
            engine.serialize_committed_with_extents(|_| None).unwrap(),
            before
        );
        assert_eq!(right(&engine), 30.0, "the typing is undisturbed");
        assert!(engine.live_edit_drawing().is_some());
    }

    #[test]
    fn a_preview_is_refused_inside_a_transaction() {
        let (mut engine, id) = engine();
        engine.begin_transaction().unwrap();
        assert!(matches!(
            engine.preview_drawing(rect(id, 30.0)),
            Err(EngineError::TransactionOpen)
        ));
        engine.rollback_transaction();
        assert_eq!(right(&engine), 20.0);
    }

    fn by(command: &str) -> std::sync::Arc<crate::StepProvenance> {
        std::sync::Arc::new(crate::StepProvenance {
            command: command.to_string(),
            operands: Vec::new(),
            origin: crate::StepOrigin::Socket,
            client: None,
            rule: "ceiling-holds",
        })
    }

    /// #3067: a request that lands a preview opened before it stamps only
    /// its own step; the preview stays the person's, made by no command.
    #[test]
    fn a_request_landing_an_open_preview_stamps_only_its_own_step() {
        let (mut engine, id) = engine();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        let mark = crate::step_mark();
        engine
            .execute(Command::PlaceNoConnect {
                no_connect: NoConnect {
                    uuid: uuid::Uuid::now_v7(),
                    position: Point::new(0.0, 0.0),
                },
            })
            .unwrap();
        let by = by("apply_edits");
        assert_eq!(engine.stamp_steps_after(mark, &by), 1, "the edit alone");
        let steps = engine.applied_steps_since(0);
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].provenance, None, "the preview is the person's");
        assert_eq!(steps[1].provenance.as_deref(), Some(&*by));
    }

    fn place_no_connect() -> Command {
        Command::PlaceNoConnect {
            no_connect: NoConnect {
                uuid: uuid::Uuid::now_v7(),
                position: Point::new(0.0, 0.0),
            },
        }
    }

    /// Discarding a grouped step must not take the value being typed with it:
    /// the group goes, the typed value stays as its own committed step.
    #[test]
    fn discarding_a_group_keeps_the_open_preview_as_its_own_step() {
        let (mut engine, id) = engine();
        let group = crate::UndoGroupId::new(7);
        engine
            .execute_batch_grouped([place_no_connect()], Some(group))
            .unwrap();
        engine.preview_drawing(rect(id, 30.0)).unwrap();

        assert!(engine.discard_undo_group_top(group).unwrap().is_some());
        assert!(
            engine.document().no_connects.is_empty(),
            "the group is gone"
        );
        assert_eq!(right(&engine), 30.0, "the typed value stays");
        assert_eq!(engine.live_edit_drawing(), None);
        assert_eq!(engine.history.undo_len(), 1);
        assert!(!engine.can_redo());
        engine.undo().unwrap();
        assert_eq!(right(&engine), 20.0);
    }

    /// The ungrouped discard has the same duty.
    #[test]
    fn discarding_the_top_step_keeps_the_open_preview_as_its_own_step() {
        let (mut engine, id) = engine();
        engine.execute(place_no_connect()).unwrap();
        engine.preview_drawing(rect(id, 30.0)).unwrap();

        assert!(engine.discard_undo_top().unwrap().is_some());
        assert!(engine.document().no_connects.is_empty());
        assert_eq!(right(&engine), 30.0);
        assert_eq!(engine.history.undo_len(), 1);
        assert!(!engine.can_redo());
    }

    /// #3067: the typed value that survives a discard stays the person's
    /// step; the request that discarded does not take it.
    #[test]
    fn a_discard_does_not_stamp_the_open_preview_it_keeps() {
        let (mut engine, id) = engine();
        engine.execute(place_no_connect()).unwrap();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        let mark = crate::step_mark();
        assert!(engine.discard_undo_top().unwrap().is_some());
        assert_eq!(right(&engine), 30.0, "the typed value survived the discard");
        assert_eq!(
            engine.stamp_steps_after(mark, &by("revert")),
            0,
            "the typed step opened before the discarding request"
        );
        let steps = engine.applied_steps_since(0);
        assert_eq!(steps.last().unwrap().provenance, None);
    }

    /// A preview the request itself opened is the request's step.
    #[test]
    fn a_preview_opened_inside_a_request_is_its_step() {
        let (mut engine, id) = engine();
        let mark = crate::step_mark();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        engine.commit_live_edit();
        assert_eq!(engine.stamp_steps_after(mark, &by("set_drawing")), 1);
    }

    fn width_of(engine: &Engine) -> f64 {
        match &engine.document().drawings[0] {
            SchDrawing::Rect { width, .. } => *width,
            other => panic!("not a rectangle: {other:?}"),
        }
    }

    /// The discarded group changed the line width of the drawing the person
    /// then typed a size into: the width goes back, the typed size stays.
    #[test]
    fn a_discard_keeps_only_the_typed_field_of_a_drawing_the_group_changed() {
        let (mut engine, id) = engine();
        let group = crate::UndoGroupId::new(9);
        let mut wider = rect(id, 20.0);
        if let SchDrawing::Rect { width, .. } = &mut wider {
            *width = 1.5;
        }
        engine
            .execute_batch_grouped([Command::UpdateSchDrawing { drawing: wider }], Some(group))
            .unwrap();
        let mut typed = rect(id, 30.0);
        if let SchDrawing::Rect { width, .. } = &mut typed {
            *width = 1.5;
        }
        engine.preview_drawing(typed).unwrap();

        assert!(engine.discard_undo_group_top(group).unwrap().is_some());
        assert_eq!(width_of(&engine), 0.2, "the group's width change is gone");
        assert_eq!(right(&engine), 30.0, "the typed size stays");
    }

    /// The discarded group made the drawing being typed into: it is gone with
    /// the group, and the dropped value is reported.
    #[test]
    fn a_discard_of_the_group_that_made_the_drawing_reports_the_dropped_typing() {
        let id = uuid::Uuid::now_v7();
        let mut engine = Engine::new(test_sheet()).unwrap();
        let group = crate::UndoGroupId::new(11);
        engine
            .execute_batch_grouped(
                [Command::PlaceSchDrawing {
                    drawing: rect(id, 20.0),
                }],
                Some(group),
            )
            .unwrap();
        engine.preview_drawing(rect(id, 30.0)).unwrap();

        assert!(engine.discard_undo_group_top(group).unwrap().is_some());
        assert!(engine.document().drawings.is_empty());
        assert_eq!(
            engine.take_notices(),
            vec![EngineNotice::TypedDrawingEditDropped]
        );
    }

    /// A saved sheet whose rectangle is locked, a step (in `group`) that
    /// unlocks it, and a size typed into it after that step: the discard of
    /// the step locks it again, so the typed size cannot land (#4176).
    fn typed_after_an_unlock(group: Option<crate::UndoGroupId>) -> Engine {
        use signex_types::schematic::{SelectedItem, SelectedKind};
        let id = uuid::Uuid::now_v7();
        let mut drawing = rect(id, 20.0);
        if let SchDrawing::Rect { locked, .. } = &mut drawing {
            *locked = true;
        }
        let mut sheet = test_sheet();
        sheet.drawings.push(drawing);
        let mut engine = Engine::new(sheet).unwrap();
        engine.mark_saved();
        let unlock = Command::SetItemLocked {
            item: SelectedItem::new(id, SelectedKind::Drawing),
            locked: false,
        };
        engine.execute_batch_grouped([unlock], group).unwrap();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        engine
    }

    fn is_locked(engine: &Engine) -> bool {
        match &engine.document().drawings[0] {
            SchDrawing::Rect { locked, .. } => *locked,
            other => panic!("not a rectangle: {other:?}"),
        }
    }

    /// What a discard of [`typed_after_an_unlock`]'s step leaves: the step
    /// is gone with nothing to redo, the drawing is locked at its old size,
    /// no typed step landed, and the dropped value is reported.
    fn dropped_after_the_discard(engine: &mut Engine, revision: u64) {
        assert!(is_locked(engine), "the unlock is gone");
        assert_eq!(right(engine), 20.0, "the typed size was dropped");
        assert_eq!(engine.live_edit_drawing(), None);
        assert!(!engine.can_undo(), "neither the step nor a typed step");
        assert!(!engine.can_redo());
        assert_ne!(engine.revision(), revision, "the sheet moved");
        assert_eq!(
            engine.take_notices(),
            vec![EngineNotice::TypedDrawingEditRefused]
        );
    }

    /// #4176: the group's discard undoes and drops the step before the typed
    /// value tries to land; a lock that refuses the value drops it with a
    /// notice, and the discard reports what it did. Fails on 0cdcb55ef: the
    /// discard returns `Err(ItemLocked)` with the step already gone.
    #[test]
    fn a_discard_whose_typed_value_meets_a_lock_drops_it_with_a_notice() {
        let group = crate::UndoGroupId::new(13);
        let mut engine = typed_after_an_unlock(Some(group));
        let revision = engine.revision();
        let discarded = engine.discard_undo_group_top(group);
        assert!(matches!(discarded, Ok(Some(_))), "{discarded:?}");
        dropped_after_the_discard(&mut engine, revision);
    }

    /// #4176: the same through the discard of a step without a group.
    /// Fails on 0cdcb55ef as the grouped one does.
    #[test]
    fn a_plain_discard_whose_typed_value_meets_a_lock_drops_it_with_a_notice() {
        let mut engine = typed_after_an_unlock(None);
        let revision = engine.revision();
        let discarded = engine.discard_undo_top();
        assert!(matches!(discarded, Ok(Some(_))), "{discarded:?}");
        dropped_after_the_discard(&mut engine, revision);
    }

    /// #4176's test seam: the next discard undoes and drops its step, then
    /// reads as an error, once; the discard after it is plain. Fails on
    /// 0cdcb55ef, which has no `fail_next_discard`.
    #[test]
    fn a_planted_discard_fault_fails_the_next_discard_once() {
        let (mut engine, _) = engine();
        let group = crate::UndoGroupId::new(15);
        let paper = Command::SetPaperSize {
            paper_size: "A3".into(),
        };
        engine
            .execute_batch_grouped([place_no_connect()], Some(group))
            .unwrap();
        engine.execute_batch_grouped([paper], Some(group)).unwrap();
        engine.fail_next_discard();
        let revision = engine.revision();

        assert!(engine.discard_undo_group_top(group).is_err());
        assert_ne!(engine.revision(), revision, "the sheet moved");
        assert_eq!(engine.document().paper_size, "A4", "the top step went");
        assert_eq!(engine.document().no_connects.len(), 1);
        assert!(!engine.can_redo(), "and was dropped");
        assert_eq!(engine.next_undo_group(), Some(group));

        assert!(engine.discard_undo_group_top(group).unwrap().is_some());
        assert!(engine.document().no_connects.is_empty());
        assert!(!engine.holds_group(group));
    }

    /// A sheet holding two steps of `group` and a size typed into its
    /// rectangle after them.
    fn two_group_steps_and_a_typed_size(group: crate::UndoGroupId) -> Engine {
        let (mut engine, id) = engine();
        let paper = Command::SetPaperSize {
            paper_size: "A3".into(),
        };
        engine
            .execute_batch_grouped([place_no_connect()], Some(group))
            .unwrap();
        engine.execute_batch_grouped([paper], Some(group)).unwrap();
        engine.preview_drawing(rect(id, 30.0)).unwrap();
        engine
    }

    /// #4176: the group's every step goes in one discard and the
    /// typed size lands once, on top, after the last of them. Fails on
    /// 02d802e1a, which has no `discard_undo_group`; there, the per-step
    /// discard lands the typed size after the first step, on top of the
    /// second, which stays.
    #[test]
    fn a_group_discard_lands_the_typed_value_after_every_step_of_the_group() {
        let group = crate::UndoGroupId::new(17);
        let mut engine = two_group_steps_and_a_typed_size(group);

        assert!(engine.discard_undo_group(group).unwrap().is_some());
        assert!(!engine.holds_group(group), "both steps are gone");
        assert_eq!(engine.document().paper_size, "A4");
        assert!(engine.document().no_connects.is_empty());
        assert_eq!(right(&engine), 30.0, "the typed size landed");
        assert_eq!(engine.live_edit_drawing(), None);
        assert_eq!(engine.history.undo_len(), 1, "as the one step left");
        assert!(!engine.can_redo());
        engine.undo().unwrap();
        assert_eq!(right(&engine), 20.0);
    }

    /// The per-step discard keeps what it did: one step goes, and the typed
    /// size lands on top of the group's step left under it.
    #[test]
    fn a_per_step_discard_lands_the_typed_value_over_the_rest_of_the_group() {
        let group = crate::UndoGroupId::new(19);
        let mut engine = two_group_steps_and_a_typed_size(group);

        assert!(engine.discard_undo_group_top(group).unwrap().is_some());
        assert_eq!(engine.next_undo_group(), None, "the typed step is on top");
        assert!(engine.holds_group(group), "the first step under it");
        assert_eq!(right(&engine), 30.0);
    }

    /// #4176's seam in the group discard: the planted fault fires after the
    /// first step went, the typed size lands, and the rest of the group
    /// stays. Fails on 02d802e1a, which has no `discard_undo_group`.
    #[test]
    fn a_planted_fault_stops_the_group_discard_after_its_first_step() {
        let group = crate::UndoGroupId::new(21);
        let mut engine = two_group_steps_and_a_typed_size(group);
        engine.fail_next_discard();
        let revision = engine.revision();

        assert!(engine.discard_undo_group(group).is_err());
        assert_ne!(engine.revision(), revision, "the sheet moved");
        assert_eq!(engine.document().paper_size, "A4", "the top step went");
        assert_eq!(engine.document().no_connects.len(), 1, "the first stays");
        assert!(engine.holds_group(group));
        assert_eq!(right(&engine), 30.0, "the typed size landed");
        assert!(!engine.can_redo());
    }
}
