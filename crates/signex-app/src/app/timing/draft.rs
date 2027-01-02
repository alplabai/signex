//! The Source draft of Properties ▸ Timing Diagram (#3522 W5, Q-S8, plan
//! R7): typing edits a draft the canvas draws at once, and the draft lands
//! as one `UpdateSchDrawing`, one undo step per editing session. It lands
//! on Ctrl+Enter or Esc in the field, on another row of the panel, when the
//! diagram is no longer the selected one (a pick, a tab switch), before a
//! Delete or a Cut of the active sheet's selection, before an operand edit
//! of a diagram, a delete by ids or an agent's save on its sheet, before an
//! agent's edit list on any sheet (#3577), when an undocked window holding
//! it closes or is reattached, and before every save, undo, redo, close,
//! project switch and quit, through the draft
//! commit those paths already run (`commit_title_block_drafts_where`). The
//! drafts of every Properties are written, an undocked window's included;
//! a refused one goes back to the Properties it came from. A draft that
//! does not read is written too: the text is the user's. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Properties".

use std::path::Path;

use signex_i18n::{ids, t};
use signex_types::schematic::{SchDrawing, SelectedKind};

use crate::app::Signex;
use crate::app::agent::outside_request_events;
use crate::app::core::schematic::timing_diagrams::{TimingEdit, timing_diagram_in};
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

/// The Properties a draft came from: `None` for the context in the main
/// slot (the main window's, or a window's while it is swapped in), else
/// that undocked window's own.
type Origin = Option<iced::window::Id>;

impl Signex {
    /// Every Properties context with its origin: the main slot's, then each
    /// window's own.
    fn timing_panels_mut(&mut self) -> impl Iterator<Item = (Origin, &mut TimingPanelState)> {
        timing_panels_mut(self)
    }

    /// The Properties `origin` names; the main slot's once that window is
    /// gone.
    fn timing_panel_of(&mut self, origin: Origin) -> &mut TimingPanelState {
        timing_panel_of(self, origin)
    }

    /// The typed drafts of the sheets `matches` picks, taken out of every
    /// Properties with their origin: the owed ones, and the selected
    /// field's copy (which then matches what is written).
    fn take_timing_drafts(
        &mut self,
        matches: &dyn Fn(&Path) -> bool,
    ) -> Vec<(Origin, TimingSource)> {
        take_timing_drafts(self, matches)
    }

    /// Write every typed timing draft of the sheets `matches` picks, each
    /// as one edit of its diagram on its own sheet: before a save, an undo,
    /// a close, an export or a quit, so what the field shows is what is
    /// written. A refused draft is kept and said in Messages.
    pub(crate) fn commit_timing_drafts_where(&mut self, matches: &dyn Fn(&Path) -> bool) {
        commit_timing_drafts_where(self, matches)
    }

    /// Write the active sheet's timing drafts: before a Delete or a Cut, so
    /// a Delete's undo brings the typed text back. The clipboard carries no
    /// drawing, so a Cut leaves the diagram, holding the typed text.
    pub(crate) fn commit_active_timing_drafts(&mut self) {
        commit_active_timing_drafts(self)
    }

    /// Run after every message: a draft whose diagram is no longer the
    /// selected one (a pick, a tab switch) is owed to its sheet, and the
    /// owed drafts of every Properties, the windows' included, are written
    /// now. A field that matches the sheet follows it (an undo).
    pub(crate) fn settle_timing_drafts(&mut self) {
        settle_timing_drafts(self)
    }

    /// A message starts or ends: its refusals are said afresh (#3579).
    pub(crate) fn reset_timing_refusals_said(&mut self) {
        reset_timing_refusals_said(self)
    }

    /// The drafts a headless end says itself (`say_unwritten_timing_drafts`):
    /// the commits before it do not say them again (#3579).
    pub(crate) fn hush_timing_refusals(&mut self) {
        hush_timing_refusals(self)
    }

    /// The timing drafts of a Properties that goes away (a window closed or
    /// reattached): owed to their sheets in the main slot, which the next
    /// settle writes. The field is taken only when typed in.
    pub(crate) fn owe_timing_drafts_of(&mut self, timing: &mut TimingPanelState) {
        owe_timing_drafts_of(self, timing)
    }

    /// Write `draft`, taken from the Properties `origin`; a refused one goes
    /// back there, into its field when that still shows its diagram.
    /// `retry` says the refusal again for a draft refused before.
    fn land_timing_draft(&mut self, origin: Origin, draft: TimingSource, retry: bool) {
        land_typed_draft(self, origin, draft, retry)
    }

    /// One edit of the draft's diagram on the draft's own sheet.
    fn write_timing_draft(&mut self, draft: &TimingSource) -> Landed {
        write_timing_draft(self, draft)
    }

    /// What Messages calls the draft's diagram.
    pub(super) fn timing_draft_label(&self, draft: &TimingSource) -> String {
        timing_draft_label(self, draft)
    }

    /// The selected timing diagram of the active sheet: its sheet and id.
    pub(crate) fn selected_timing_diagram(&self) -> Option<(std::path::PathBuf, uuid::Uuid)> {
        selected_timing_diagram(self)
    }

    /// Every typed timing draft, in every Properties.
    pub(super) fn timing_drafts(&self) -> impl Iterator<Item = &TimingSource> {
        timing_drafts(self)
    }

    /// The sheets a typed timing draft waits on, in every Properties.
    pub(crate) fn timing_draft_sheets(&self) -> Vec<std::path::PathBuf> {
        timing_draft_sheets(self)
    }

    /// [`Self::timing_draft_sheets`] without the refused drafts: what a
    /// Save All can write (#3579).
    pub(crate) fn writable_timing_draft_sheets(&self) -> Vec<std::path::PathBuf> {
        writable_timing_draft_sheets(self)
    }

    /// Drop the timing drafts of the sheets `matches` picks, unwritten: a
    /// discard throws them away with the sheet's other edits. Each dropped
    /// draft is said in Messages (#3578).
    pub(crate) fn drop_timing_drafts_where(&mut self, matches: &dyn Fn(&Path) -> bool) {
        drop_timing_drafts_where(self, matches)
    }

    /// Drop the timing drafts `picks` chooses, each said in Messages; a
    /// field it picks goes even when it holds no draft.
    pub(super) fn drop_timing_drafts_matching(&mut self, picks: &dyn Fn(&TimingSource) -> bool) {
        drop_timing_drafts_matching(self, picks)
    }

    /// A sheet was renamed or moved: its timing drafts follow it.
    pub(crate) fn rekey_timing_drafts(&mut self, old: &Path, new: &Path) {
        rekey_timing_drafts(self, old, new)
    }

    /// Every Properties' timing state, taken out for a run on a copy of a
    /// sheet: the edits of a preview land the drafts they find, and would
    /// lose them with the copy. [`Self::put_timing_panels_back`] returns it.
    pub(crate) fn set_timing_panels_aside(&mut self) -> Vec<(Origin, TimingPanelState)> {
        set_timing_panels_aside(self)
    }

    /// The timing state [`Self::set_timing_panels_aside`] took, as it was.
    pub(crate) fn put_timing_panels_back(&mut self, aside: Vec<(Origin, TimingPanelState)>) {
        put_timing_panels_back(self, aside)
    }
}

fn set_timing_panels_aside(app: &mut Signex) -> Vec<(Origin, TimingPanelState)> {
    timing_panels_mut(app)
        .map(|(origin, panel)| (origin, std::mem::take(panel)))
        .collect()
}

fn put_timing_panels_back(app: &mut Signex, aside: Vec<(Origin, TimingPanelState)>) {
    for (origin, state) in aside {
        let mut panels = timing_panels_mut(app);
        if let Some((_, panel)) = panels.find(|(held, _)| *held == origin) {
            *panel = state;
        }
    }
}

fn timing_panels_mut(app: &mut Signex) -> impl Iterator<Item = (Origin, &mut TimingPanelState)> {
    let docs = &mut app.document_view;
    std::iter::once((None, &mut docs.panel_ctx.annotation.timing)).chain(
        docs.window_panel_ctx
            .iter_mut()
            .map(|(id, c)| (Some(*id), &mut c.annotation.timing)),
    )
}

fn timing_panel_of(app: &mut Signex, origin: Origin) -> &mut TimingPanelState {
    let docs = &mut app.document_view;
    match origin.and_then(|id| docs.window_panel_ctx.get_mut(&id)) {
        Some(ctx) => &mut ctx.annotation.timing,
        None => &mut docs.panel_ctx.annotation.timing,
    }
}

fn take_timing_drafts(
    app: &mut Signex,
    matches: &dyn Fn(&Path) -> bool,
) -> Vec<(Origin, TimingSource)> {
    let mut taken = Vec::new();
    for (origin, panel) in app.timing_panels_mut() {
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut panel.owed)
            .into_iter()
            .partition(|draft| matches(&draft.sheet));
        panel.owed = rest;
        taken.extend(mine.into_iter().map(|draft| (origin, draft)));
        if let Some(source) = panel.source.as_mut()
            && source.is_draft()
            && matches(&source.sheet)
        {
            taken.push((origin, source.clone()));
            source.committed();
        }
    }
    taken
}

fn commit_timing_drafts_where(app: &mut Signex, matches: &dyn Fn(&Path) -> bool) {
    for (origin, draft) in app.take_timing_drafts(matches) {
        app.land_timing_draft(origin, draft, true);
    }
}

fn commit_active_timing_drafts(app: &mut Signex) {
    if let Some(path) = app.document_state.active_path.clone() {
        app.commit_timing_drafts_where(&|sheet: &Path| sheet == path);
    }
}

fn settle_timing_drafts(app: &mut Signex) {
    let selected = app.selected_timing_diagram();
    let timing = &mut app.document_view.panel_ctx.annotation.timing;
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
    let mut owed: Vec<(Origin, TimingSource)> = Vec::new();
    for (origin, panel) in app.timing_panels_mut() {
        let ready = panel.owed.extract_if(.., |d| !d.refused);
        owed.extend(ready.map(|draft| (origin, draft)));
    }
    for (origin, draft) in owed {
        app.land_timing_draft(origin, draft, false);
    }
    app.follow_stored_timing_source();
}

fn reset_timing_refusals_said(app: &mut Signex) {
    app.ui_state.timing.refusals_said.clear();
}

fn hush_timing_refusals(app: &mut Signex) {
    let keys: Vec<_> = (app.timing_drafts())
        .map(|draft| (draft.sheet.clone(), draft.diagram))
        .collect();
    app.ui_state.timing.refusals_said.extend(keys);
}

fn owe_timing_drafts_of(app: &mut Signex, timing: &mut TimingPanelState) {
    let mut drafts = std::mem::take(&mut timing.owed);
    drafts.extend(timing.source.take().filter(TimingSource::is_draft));
    for draft in &mut drafts {
        draft.refused = false;
    }
    let main = &mut app.document_view.panel_ctx.annotation.timing;
    main.owed.extend(drafts);
}

/// Typed by the person, also when an agent's request lands it.
fn land_typed_draft(app: &mut Signex, origin: Origin, draft: TimingSource, retry: bool) {
    outside_request_events(app, |app| land_timing_draft(app, origin, draft, retry));
}

fn land_timing_draft(app: &mut Signex, origin: Origin, mut draft: TimingSource, retry: bool) {
    let label = app.timing_draft_label(&draft);
    match app.write_timing_draft(&draft) {
        Landed::Written => {}
        Landed::Refused(reason) => {
            draft.refusal = Some(reason.clone());
            // Said once per message however many commits it runs (#3579).
            let first =
                (app.ui_state.timing.refusals_said).insert((draft.sheet.clone(), draft.diagram));
            if (retry || !draft.refused) && first {
                crate::diagnostics::log_warning(
                    t!(app.ui_state.i18n, ids::TIMING_DRAFT_REFUSED,
                            "name" => label, "reason" => reason)
                    .into_string(),
                );
            }
            draft.refused = true;
            let timing = app.timing_panel_of(origin);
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
                t!(app.ui_state.i18n, ids::TIMING_DRAFT_DROPPED,
                        "name" => label, "sheet" => sheet)
                .into_string(),
            );
        }
    }
}

fn write_timing_draft(app: &mut Signex, draft: &TimingSource) -> Landed {
    let edit = TimingEdit {
        source: draft.edited.then(|| draft.text()),
        name: draft.name.clone(),
        ..TimingEdit::default()
    };
    if edit.is_empty() {
        return Landed::Written;
    }
    let present = (app.document_state.engines.get(&draft.sheet))
        .is_some_and(|engine| timing_diagram_in(engine.document(), draft.diagram).is_some());
    if !present {
        return Landed::Gone;
    }
    let id = draft.diagram;
    match app.on_edit_target(&draft.sheet, |app| {
        app.edit_timing_diagram(&draft.sheet, id, &edit)
    }) {
        Ok(()) => Landed::Written,
        Err(reason) => Landed::Refused(reason),
    }
}

fn timing_draft_label(app: &Signex, draft: &TimingSource) -> String {
    let engine = app.document_state.engines.get(&draft.sheet);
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

fn selected_timing_diagram(app: &Signex) -> Option<(std::path::PathBuf, uuid::Uuid)> {
    let ctx = &app.document_view.panel_ctx;
    if ctx.selected_kind != Some(SelectedKind::Drawing) {
        return None;
    }
    let Some(SchDrawing::TimingDiagram(diagram)) = &ctx.selected_drawing else {
        return None;
    };
    if ctx.selected_uuid != Some(diagram.uuid) {
        return None;
    }
    let sheet = app.document_state.active_path.clone()?;
    Some((sheet, diagram.uuid))
}

fn timing_drafts(app: &Signex) -> impl Iterator<Item = &TimingSource> {
    let docs = &app.document_view;
    std::iter::once(&docs.panel_ctx)
        .chain(docs.window_panel_ctx.values())
        .flat_map(|ctx| ctx.annotation.timing.drafts())
}

fn timing_draft_sheets(app: &Signex) -> Vec<std::path::PathBuf> {
    (app.timing_drafts())
        .map(|draft| draft.sheet.clone())
        .collect()
}

fn writable_timing_draft_sheets(app: &Signex) -> Vec<std::path::PathBuf> {
    (app.timing_drafts())
        .filter(|draft| !draft.refused)
        .map(|draft| draft.sheet.clone())
        .collect()
}

fn drop_timing_drafts_where(app: &mut Signex, matches: &dyn Fn(&Path) -> bool) {
    app.drop_timing_drafts_matching(&|draft: &TimingSource| matches(&draft.sheet));
}

fn drop_timing_drafts_matching(app: &mut Signex, picks: &dyn Fn(&TimingSource) -> bool) {
    let mut dropped = Vec::new();
    for (_, panel) in app.timing_panels_mut() {
        dropped.extend(panel.owed.extract_if(.., |draft| picks(draft)));
        if let Some(source) = panel.source.take_if(|s| picks(s))
            && source.is_draft()
        {
            dropped.push(source);
        }
    }
    for draft in &dropped {
        let label = app.timing_draft_label(draft);
        // Whole: the full path would push the point past the record cut.
        crate::diagnostics::log_worded_warning(
            t!(app.ui_state.i18n, ids::TIMING_DRAFT_DISCARDED,
                    "name" => label, "sheet" => draft.sheet.display().to_string())
            .into_string(),
        );
    }
}

fn rekey_timing_drafts(app: &mut Signex, old: &Path, new: &Path) {
    for (_, panel) in app.timing_panels_mut() {
        let fields = panel.source.iter_mut().chain(panel.owed.iter_mut());
        for draft in fields.filter(|draft| draft.sheet == old) {
            draft.sheet = new.to_path_buf();
        }
    }
}
