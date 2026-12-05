//! The Source draft of Properties ▸ Timing Diagram (#3522 W5, Q-S8, plan
//! R7): typing edits a draft the canvas draws at once, and the draft lands
//! as one `UpdateSchDrawing`, one undo step per editing session. It lands
//! on Ctrl+Enter or Esc in the field, on another row of the panel, when the
//! diagram is no longer the selected one (a pick, a tab switch, a delete),
//! and before every save, undo, redo, close, project switch and
//! quit, through the draft commit those paths already run
//! (`commit_title_block_drafts_where`). A draft that does not read is
//! written too: the text is the user's. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Properties".

use std::path::Path;

use signex_i18n::{ids, t};
use signex_types::schematic::{SchDrawing, SelectedKind};

use super::edit::TimingEdit;
use super::scale::timing_diagram_in;
use crate::app::Signex;
use crate::panels::{TimingPanelState, TimingSource};

/// What became of a draft's commit.
enum Landed {
    /// Written, or nothing to write.
    Written,
    /// Refused (a lock, a read-only sheet): kept to be tried again.
    Refused(String),
    /// Its diagram or its sheet is gone: nothing can take it.
    Gone,
}

impl Signex {
    /// Every Properties context: the main window's and each window's own.
    fn timing_panels_mut(&mut self) -> impl Iterator<Item = &mut TimingPanelState> {
        let docs = &mut self.document_view;
        std::iter::once(&mut docs.panel_ctx.annotation.timing).chain(
            docs.window_panel_ctx
                .values_mut()
                .map(|c| &mut c.annotation.timing),
        )
    }

    /// The typed drafts of the sheets `matches` picks, taken out of every
    /// Properties: the owed ones, and the selected field's copy (which then
    /// matches what is written).
    fn take_timing_drafts(&mut self, matches: &dyn Fn(&Path) -> bool) -> Vec<TimingSource> {
        let mut taken = Vec::new();
        for panel in self.timing_panels_mut() {
            let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut panel.owed)
                .into_iter()
                .partition(|draft| matches(&draft.sheet));
            panel.owed = rest;
            taken.extend(mine);
            if let Some(source) = panel.source.as_mut()
                && source.is_draft()
                && matches(&source.sheet)
            {
                taken.push(source.clone());
                source.committed();
            }
        }
        taken
    }

    /// Write every typed timing draft of the sheets `matches` picks, each
    /// as one edit of its diagram on its own sheet: before a save, an undo,
    /// a close, an export or a quit, so what the field shows is what is
    /// written. A refused draft is kept and said in Messages.
    pub(crate) fn commit_timing_drafts_where(&mut self, matches: &dyn Fn(&Path) -> bool) {
        for draft in self.take_timing_drafts(matches) {
            self.land_timing_draft(draft, true);
        }
    }

    /// Run after every message: a draft whose diagram is no longer the
    /// selected one (a pick, a tab switch, a delete) is owed to its sheet
    /// and written now. A field that matches the sheet follows it (an undo).
    pub(crate) fn settle_timing_drafts(&mut self) {
        let selected = self.selected_timing_diagram();
        let timing = &mut self.document_view.panel_ctx.annotation.timing;
        let keeps = |source: &TimingSource| {
            selected
                .as_ref()
                .is_some_and(|(s, id)| source.is_of(s, *id))
        };
        if let Some(source) = timing.source.take_if(|source| !keeps(source))
            && source.is_draft()
        {
            timing.owed.push(source);
        }
        let owed: Vec<TimingSource> = timing.owed.extract_if(.., |d| !d.refused).collect();
        for draft in owed {
            self.land_timing_draft(draft, false);
        }
        self.follow_stored_timing_source();
    }

    /// Write `draft`; a refused one goes back to the owed drafts. `retry`
    /// says the refusal again for a draft refused before.
    fn land_timing_draft(&mut self, mut draft: TimingSource, retry: bool) {
        let label = self.timing_draft_label(&draft);
        match self.write_timing_draft(&draft) {
            Landed::Written => {}
            Landed::Refused(reason) => {
                if retry || !draft.refused {
                    crate::diagnostics::log_warning(
                        t!(self.ui_state.i18n, ids::TIMING_DRAFT_REFUSED,
                            "name" => label, "reason" => reason)
                        .into_string(),
                    );
                }
                draft.refused = true;
                let timing = &mut self.document_view.panel_ctx.annotation.timing;
                match timing.source.as_mut() {
                    Some(source) if source.is_of(&draft.sheet, draft.diagram) => {
                        *source = draft;
                    }
                    _ => timing.owed.push(draft),
                }
            }
            Landed::Gone => {
                let sheet = draft.sheet.file_name().map_or_else(
                    || draft.sheet.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                crate::diagnostics::log_warning(
                    t!(self.ui_state.i18n, ids::TIMING_DRAFT_DROPPED,
                        "name" => label, "sheet" => sheet)
                    .into_string(),
                );
            }
        }
    }

    /// One edit of the draft's diagram on the draft's own sheet.
    fn write_timing_draft(&mut self, draft: &TimingSource) -> Landed {
        let edit = TimingEdit {
            source: draft.edited.then(|| draft.text()),
            name: draft.name.clone(),
            ..TimingEdit::default()
        };
        if edit.is_empty() {
            return Landed::Written;
        }
        let present = (self.document_state.engines.get(&draft.sheet))
            .is_some_and(|engine| timing_diagram_in(engine.document(), draft.diagram).is_some());
        if !present {
            return Landed::Gone;
        }
        let id = draft.diagram;
        match self.on_edit_target(&draft.sheet, |app| app.edit_timing_diagram(id, &edit)) {
            Ok(_) => Landed::Written,
            Err(reason) => Landed::Refused(reason),
        }
    }

    /// What Messages calls the draft's diagram.
    fn timing_draft_label(&self, draft: &TimingSource) -> String {
        let engine = self.document_state.engines.get(&draft.sheet);
        let sheet = engine.map(signex_engine::Engine::document);
        let found = sheet.and_then(|sheet| {
            sheet
                .timing_diagrams()
                .enumerate()
                .find(|(_, d)| d.uuid == draft.diagram)
        });
        match found {
            Some((index, diagram)) => diagram.display_name(index, draft.facts.head.as_deref()),
            None => draft.diagram.to_string(),
        }
    }

    /// The selected timing diagram of the active sheet: its sheet and id.
    pub(crate) fn selected_timing_diagram(&self) -> Option<(std::path::PathBuf, uuid::Uuid)> {
        let ctx = &self.document_view.panel_ctx;
        if ctx.selected_kind != Some(SelectedKind::Drawing) {
            return None;
        }
        let Some(SchDrawing::TimingDiagram(diagram)) = &ctx.selected_drawing else {
            return None;
        };
        if ctx.selected_uuid != Some(diagram.uuid) {
            return None;
        }
        let sheet = self.document_state.active_path.clone()?;
        Some((sheet, diagram.uuid))
    }

    /// The sheets a typed timing draft waits on, in every Properties.
    pub(crate) fn timing_draft_sheets(&self) -> Vec<std::path::PathBuf> {
        let docs = &self.document_view;
        std::iter::once(&docs.panel_ctx)
            .chain(docs.window_panel_ctx.values())
            .flat_map(|ctx| ctx.annotation.timing.drafts())
            .map(|draft| draft.sheet.clone())
            .collect()
    }

    /// Drop the timing drafts of the sheets `matches` picks, unwritten: a
    /// discard throws them away with the sheet's other edits.
    pub(crate) fn drop_timing_drafts_where(&mut self, matches: &dyn Fn(&Path) -> bool) {
        for panel in self.timing_panels_mut() {
            panel.owed.retain(|draft| !matches(&draft.sheet));
            if panel.source.as_ref().is_some_and(|s| matches(&s.sheet)) {
                panel.source = None;
            }
        }
    }

    /// A sheet was renamed or moved: its timing drafts follow it.
    pub(crate) fn rekey_timing_drafts(&mut self, old: &Path, new: &Path) {
        for panel in self.timing_panels_mut() {
            let fields = panel.source.iter_mut().chain(panel.owed.iter_mut());
            for draft in fields.filter(|draft| draft.sheet == old) {
                draft.sheet = new.to_path_buf();
            }
        }
    }
}
