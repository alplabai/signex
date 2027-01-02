//! Typing in a drawing's number box (#2767, #2768). A value the box can store
//! is previewed on the sheet without touching the history or the dirty mark.
//! Enter, leaving the box, another selection, closing Properties, a save or
//! any other edit commits it as one undo step, as a typed note does; Esc puts
//! the old value back. Text the box cannot store stays in it, marked invalid:
//! the sheet keeps showing the last good preview while typing goes on, and
//! leaving the box on such text restores the value from before the edit.

use super::super::super::*;
use super::row_edit::refuse_early;
use crate::app::agent::outside_request_events;
use crate::app::core::event::{ChangeCause, CoreEvent, DocumentChanged};
use crate::app::projector::RefreshScope;
use crate::app::sheet_in_view::engine_in_view;
use crate::app::state::{LiveDrawingEdit, WindowKind};
use crate::panels::{DrawingFieldId, PanelKind};
use signex_types::schematic::SelectedKind;

impl Signex {
    pub(super) fn type_drawing_field(&mut self, field: DrawingFieldId, text: &str) {
        type_drawing_field(self, field, text)
    }

    /// Enter, or the box lost the focus. A value the box reads is committed.
    /// Refused text stays to be fixed and an empty box shows the stored
    /// value again; either way the sheet goes back to its old value.
    pub(super) fn leave_drawing_field(&mut self, field: DrawingFieldId) {
        leave_drawing_field(self, field)
    }

    fn preview_drawing_field(&mut self, field: DrawingFieldId, value: f64) {
        preview_drawing_field(self, field, value)
    }

    /// Repaint the sheet; the dirty mark and the history are left alone.
    fn project_drawing_preview(
        &mut self,
        path: std::path::PathBuf,
        patch: signex_engine::DocumentPatch,
    ) {
        project_typed_drawing(self, path, patch)
    }

    /// [`Self::commit_live_drawing_edit`] when the open edit is on a sheet
    /// `matches` picks: the settle a save of that sheet runs first.
    pub(crate) fn commit_live_drawing_edit_where(
        &mut self,
        matches: impl Fn(&std::path::Path) -> bool,
    ) {
        commit_live_drawing_edit_where(self, matches)
    }

    /// End the open edit. A box that reads lands it as one undo step and
    /// marks the sheet. A box that does not read never commits its last good
    /// preview: the sheet goes back, refused text stays to be fixed. `true`
    /// when the sheet went back, which is all an Undo has to do.
    pub(crate) fn commit_live_drawing_edit(&mut self) -> bool {
        commit_live_drawing_edit(self)
    }

    /// The text of `field` in whichever Properties holds it.
    fn typed_drawing_text(&self, field: DrawingFieldId) -> Option<String> {
        typed_drawing_text(self, field)
    }

    /// Put the sheet back as it was before the preview; the box's text is
    /// the caller's to keep or drop.
    fn cancel_live_drawing_edit(&mut self) {
        cancel_live_drawing_edit(self)
    }

    /// Esc in a drawing box: the old value and no typed text. `true` when
    /// there was something to restore, so the key goes no further.
    pub(crate) fn restore_drawing_field(&mut self) -> bool {
        restore_drawing_field(self)
    }

    /// Leave the main Properties' drawing boxes as a click elsewhere does,
    /// before a full-window surface hides them (#4039): the open edit
    /// commits and text that reads is done with. `false`, with the typed
    /// text kept, when a box holds text it refuses or a held sheet refused
    /// the commit.
    pub(crate) fn settle_drawing_fields(&mut self) -> bool {
        settle_drawing_fields(self)
    }

    /// Run after every message: the edit commits once its drawing is no
    /// longer selected, Properties closed, or the engine already landed it
    /// under another edit. Text left for another drawing goes too.
    pub(crate) fn settle_live_drawing_edit(&mut self) {
        settle_live_drawing_edit(self)
    }

    fn drop_text_of_another_drawing(&mut self) {
        drop_text_of_another_drawing(self)
    }

    /// Forget the typed text of `field` (`None`: of every box), in the main
    /// Properties and every undocked window's.
    fn drop_drawing_field_text(&mut self, field: Option<DrawingFieldId>) {
        drop_drawing_field_text(self, field)
    }

    fn properties_panel_is_open(&self) -> bool {
        properties_panel_is_open(self)
    }
}

fn type_drawing_field(app: &mut Signex, field: DrawingFieldId, text: &str) {
    let selected = app.document_view.panel_ctx.selected_uuid;
    let other_box = (app.document_view.live_drawing_edit.as_ref())
        .is_some_and(|live| live.field != field || Some(live.drawing) != selected);
    if other_box {
        app.commit_live_drawing_edit();
    }
    // The page the text is typed under: the panel refresh drops a buffer
    // stamped with any other (#2034), the first keystroke's included.
    let page = app
        .active_render_snapshot()
        .map(|sheet| (sheet.page.origin, sheet.paper_size.clone()));
    // A prior drawing's half-typed text must not bleed into this one.
    let ctx = &mut app.document_view.panel_ctx;
    if ctx.drawing_edit_buf_for != selected || ctx.drawing_edit_buf_page != page {
        ctx.drawing_edit_buf.clear();
        ctx.drawing_edit_buf_for = selected;
        ctx.drawing_edit_buf_page = page;
    }
    ctx.drawing_edit_buf.insert(field, text.to_owned());
    if let Some(typed) = crate::numeric_field::parse_field_f64(text)
        && field.reads(text)
    {
        // A typed Y is read from the sheet's page origin (#2034).
        let value = match engine_in_view(app) {
            Some(engine) if field.is_page_y() => engine.document().page_y(typed),
            _ => typed,
        };
        app.preview_drawing_field(field, value);
    }
}

fn leave_drawing_field(app: &mut Signex, field: DrawingFieldId) {
    let live_here =
        (app.document_view.live_drawing_edit.as_ref()).is_some_and(|live| live.field == field);
    if live_here {
        app.commit_live_drawing_edit();
        return;
    }
    let Some(text) = app.document_view.panel_ctx.drawing_edit_buf.get(&field) else {
        return;
    };
    if !field.refuses(text) {
        app.drop_drawing_field_text(Some(field));
    }
}

fn preview_drawing_field(app: &mut Signex, field: DrawingFieldId, value: f64) {
    let ctx = &app.document_view.panel_ctx;
    let target = ctx
        .selected_uuid
        .filter(|_| matches!(ctx.selected_kind, Some(SelectedKind::Drawing)));
    let Some(target) = target else {
        return;
    };
    let Some(path) = app.document_state.edit_path().map(|p| p.to_path_buf()) else {
        return;
    };
    if app.refuse_if_channel_view_at(&path).is_some() {
        return;
    }
    if refuse_early(app).is_some() {
        return;
    }
    let Some(next) = app.drawing_with_edit(target, field.edit(value)) else {
        return;
    };
    let panel_open = app.properties_panel_is_open();
    let Some(engine) = app.document_state.engines.get_mut(&path) else {
        return;
    };
    let previewed = engine.preview_drawing(next);
    Signex::report_engine_warnings(engine, &app.ui_state.i18n);
    match previewed {
        Ok(result) => {
            let Some(pair) = result.patch_pair else {
                return;
            };
            let open = app.document_view.live_drawing_edit.as_ref();
            let panel_open = open.map_or(panel_open, |live| live.panel_open);
            app.document_view.live_drawing_edit = Some(LiveDrawingEdit {
                path: path.clone(),
                drawing: target,
                field,
                panel_open,
            });
            app.project_drawing_preview(path, pair.document);
        }
        Err(error) => {
            crate::diagnostics::log_warning(format!("Properties: {error}"));
        }
    }
}

/// Typed by the person, also when an agent's request settles it.
fn project_typed_drawing(
    app: &mut Signex,
    path: std::path::PathBuf,
    patch: signex_engine::DocumentPatch,
) {
    outside_request_events(app, |app| project_drawing_preview(app, path, patch));
}

fn project_drawing_preview(
    app: &mut Signex,
    path: std::path::PathBuf,
    patch: signex_engine::DocumentPatch,
) {
    let cause = ChangeCause::Edit;
    let scope = if app.sheet_in_view() == Some(path.as_path()) {
        RefreshScope::ActiveCanvas {
            clear_overlay: true,
            update_selection_info: true,
        }
    } else {
        RefreshScope::Sheet
    };
    let event: CoreEvent = DocumentChanged { path, patch, cause }.into();
    app.project_events(vec![event], scope);
}

fn commit_live_drawing_edit_where(app: &mut Signex, matches: impl Fn(&std::path::Path) -> bool) {
    if (app.document_view.live_drawing_edit.as_ref()).is_some_and(|l| matches(&l.path)) {
        app.commit_live_drawing_edit();
    }
}

fn commit_live_drawing_edit(app: &mut Signex) -> bool {
    let Some(live) = app.document_view.live_drawing_edit.clone() else {
        return false;
    };
    let typed = app.typed_drawing_text(live.field);
    let reads = typed.as_deref().is_none_or(|text| live.field.reads(text));
    let refused = typed
        .as_deref()
        .is_some_and(|text| live.field.refuses(text));
    let open = (app.document_state.engines.get(&live.path))
        .is_some_and(|engine| engine.live_edit_drawing().is_some());
    // A lease taken since the preview was asked refuses the commit (#3076).
    let leased = open
        && reads
        && (app.refuse_if_leased(&live.path, crate::extension::EditKind::Edit)).is_some();
    let restored = open && (!reads || leased);
    if restored {
        app.cancel_live_drawing_edit();
    } else {
        app.document_view.live_drawing_edit = None;
        if let Some(engine) = app.document_state.engines.get_mut(&live.path) {
            engine.commit_live_edit();
            app.document_state.mark_history_edit_dirty(&live.path);
        }
    }
    if !refused {
        app.drop_drawing_field_text(Some(live.field));
    }
    restored
}

fn typed_drawing_text(app: &Signex, field: DrawingFieldId) -> Option<String> {
    let docs = &app.document_view;
    std::iter::once(&docs.panel_ctx)
        .chain(docs.window_panel_ctx.values())
        .find_map(|ctx| ctx.drawing_edit_buf.get(&field).cloned())
}

fn cancel_live_drawing_edit(app: &mut Signex) {
    let Some(live) = app.document_view.live_drawing_edit.take() else {
        return;
    };
    let patch = (app.document_state.engines.get_mut(&live.path))
        .and_then(|engine| engine.cancel_live_edit());
    if let Some(pair) = patch {
        app.project_drawing_preview(live.path, pair.document);
    }
}

fn restore_drawing_field(app: &mut Signex) -> bool {
    let typed = !app.document_view.panel_ctx.drawing_edit_buf.is_empty()
        || (app.document_view.window_panel_ctx.values())
            .any(|ctx| !ctx.drawing_edit_buf.is_empty());
    if !typed && app.document_view.live_drawing_edit.is_none() {
        return false;
    }
    app.cancel_live_drawing_edit();
    app.drop_drawing_field_text(None);
    true
}

fn settle_drawing_fields(app: &mut Signex) -> bool {
    let typed = app.document_view.panel_ctx.drawing_edit_buf.clone();
    if typed.iter().any(|(field, text)| field.refuses(text)) {
        return false;
    }
    let live_field = (app.document_view.live_drawing_edit.as_ref())
        .map(|live| live.field)
        .filter(|field| typed.contains_key(field));
    if let Some(field) = live_field {
        let reads = typed.get(&field).is_some_and(|text| field.reads(text));
        // A value that reads and still went back was refused by a lease.
        if app.commit_live_drawing_edit() && reads {
            app.document_view.panel_ctx.drawing_edit_buf = typed;
            return false;
        }
    }
    // What is left reads, or is empty: leaving the box drops it.
    app.document_view.panel_ctx.drawing_edit_buf.clear();
    true
}

fn settle_live_drawing_edit(app: &mut Signex) {
    // First: the commit reads the box's text to tell a value from a typo.
    if let Some(live) = app.document_view.live_drawing_edit.clone() {
        let engine = app.document_state.engines.get(&live.path);
        let in_engine = engine.is_some_and(|e| e.live_edit_drawing() == Some(live.drawing));
        let docs = &app.document_view;
        let selected = docs.panel_ctx.selected_uuid == Some(live.drawing)
            || (docs.window_panel_ctx.values()).any(|c| c.selected_uuid == Some(live.drawing));
        let panel_closed = live.panel_open && !app.properties_panel_is_open();
        if !in_engine || !selected || panel_closed {
            app.commit_live_drawing_edit();
        }
    }
    app.drop_text_of_another_drawing();
}

fn drop_text_of_another_drawing(app: &mut Signex) {
    let ctx = &mut app.document_view.panel_ctx;
    if !ctx.drawing_edit_buf.is_empty() && ctx.drawing_edit_buf_for != ctx.selected_uuid {
        ctx.drawing_edit_buf.clear();
    }
}

fn drop_drawing_field_text(app: &mut Signex, field: Option<DrawingFieldId>) {
    let docs = &mut app.document_view;
    let panels = std::iter::once(&mut docs.panel_ctx).chain(docs.window_panel_ctx.values_mut());
    for ctx in panels {
        match field {
            Some(field) => {
                ctx.drawing_edit_buf.remove(&field);
            }
            None => ctx.drawing_edit_buf.clear(),
        }
    }
}

fn properties_panel_is_open(app: &Signex) -> bool {
    app.document_view
        .dock
        .locate(PanelKind::Properties)
        .is_some()
        || (app.ui_state.windows.values())
            .any(|w| matches!(w, WindowKind::DetachedPanel(PanelKind::Properties)))
}
