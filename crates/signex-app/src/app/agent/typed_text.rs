//! What the person is typing in Properties while a command client's request
//! runs: the value typed for several selected objects and the new name of a
//! net parameter, in the main window and in undocked ones.
//!
//! The two places a client's request runs in (`command::request` and
//! `deferred`) set the text aside before the run and put it back after it.
//! The refreshes inside the run are the person's own and need not know who
//! edits; those drop or enter typed text, and here there is none to touch.

use std::path::{Path, PathBuf};

use iced::Task;
use iced::window::Id;
use signex_i18n::{ids, t};
use signex_types::schematic::SelectedItem;

use crate::app::Signex;
use crate::app::state::{DocumentState, WindowKind};
use crate::panels::{MultiField, PanelContext, PortNetParams};

/// The sheet a window shows, at its revision, and what is selected there.
#[derive(PartialEq)]
struct Shown {
    sheet: Option<PathBuf>,
    revision: Option<u64>,
    selected: Vec<SelectedItem>,
}

impl Shown {
    fn new(docs: &DocumentState, sheet: Option<&Path>, selected: &[SelectedItem]) -> Self {
        let engine = sheet.and_then(|path| docs.engines.get(path));
        Self {
            sheet: sheet.map(Path::to_path_buf),
            revision: engine.map(signex_engine::Engine::revision),
            selected: selected.to_vec(),
        }
    }

    fn in_view(app: &Signex) -> Self {
        let selected = &app.interaction_state.active_canvas().selected;
        Self::new(&app.document_state, app.sheet_in_view(), selected)
    }
}

/// A value typed for a multi-selection, and how many objects it was for.
struct GroupValue {
    counted: usize,
    field: MultiField,
    text: String,
}

/// What one window's Properties held when the run began.
struct TypedText {
    before: Shown,
    /// The Net Parameters section a name is being typed in.
    section: Option<Box<PortNetParams>>,
    value: Option<GroupValue>,
}

impl TypedText {
    fn set_aside(ctx: &mut PanelContext, before: Shown) -> Self {
        let section = ctx.port_net_params.as_mut();
        let section = section
            .filter(|section| section.name_draft.is_some())
            .map(|section| {
                let typed = section.clone();
                section.name_draft = None;
                typed
            });
        let counted = ctx.multi_groups.counted();
        let value = ctx.multi_draft.take().map(|(field, text)| GroupValue {
            counted,
            field,
            text,
        });
        Self {
            before,
            section,
            value,
        }
    }

    const fn is_empty(&self) -> bool {
        self.section.is_none() && self.value.is_none()
    }
}

/// Run `run`, a command client's request. What the person is typing in
/// Properties stays and is never written by it, and the rows of the selected
/// object show what the run left. Text whose object the run took away is
/// dropped, and Messages quotes it.
pub(crate) fn keeping_typed_text<R>(app: &mut Signex, run: impl FnOnce(&mut Signex) -> R) -> R {
    let windows = set_aside_in_windows(app);
    let before = Shown::in_view(app);
    let main = TypedText::set_aside(&mut app.document_view.panel_ctx, before);

    let out = run(app);

    put_back(app, main);
    if !windows.is_empty() {
        // Each window's rows first, or its next refresh would take the edit
        // for the person's.
        app.refresh_window_panel_ctxs(None);
    }
    for (window, typed) in windows {
        if !app.document_view.window_panel_ctx.contains_key(&window) {
            continue;
        }
        drop(app.run_in_window(window, true, |app| {
            put_back(app, typed);
            Task::none()
        }));
    }
    out
}

fn set_aside_in_windows(app: &mut Signex) -> Vec<(Id, TypedText)> {
    let docs = &app.document_state;
    let kinds = &app.ui_state.windows;
    let canvases = &app.interaction_state.canvases;
    let contexts = app.document_view.window_panel_ctx.iter_mut();
    contexts
        .filter_map(|(window, ctx)| {
            let Some(WindowKind::UndockedTab { path, .. }) = kinds.get(window) else {
                return None;
            };
            let selected = &canvases.get(window)?.selected;
            let before = Shown::new(docs, Some(path), selected);
            let typed = TypedText::set_aside(ctx, before);
            (!typed.is_empty()).then_some((*window, typed))
        })
        .collect()
}

/// Put `typed` back in the Properties of the window that acts, after the
/// rows followed what the run changed.
fn put_back(app: &mut Signex, typed: TypedText) {
    let TypedText {
        before,
        section,
        value,
    } = typed;
    let now = Shown::in_view(app);
    // Another sheet came into view, which ends the typing.
    if now.sheet != before.sheet {
        return;
    }
    let ctx = &mut app.document_view.panel_ctx;
    if section.is_some() {
        ctx.port_net_params = section;
    }
    if now == before {
        ctx.multi_draft = value.map(|value| (value.field, value.text));
        return;
    }
    app.drop_lost_name_draft();
    app.update_selection_info();
    let Some(value) = value else {
        return;
    };
    // So does a selection of something else.
    if (now.selected.iter()).any(|item| !before.selected.contains(item)) {
        return;
    }
    let ctx = &mut app.document_view.panel_ctx;
    if ctx.multi_groups.counted() >= value.counted {
        ctx.multi_draft = Some((value.field, value.text));
        return;
    }
    let line = t!(
        app.ui_state.i18n,
        ids::PANELS_MULTI_TEXT_NOT_APPLIED,
        "text" => value.text.as_str()
    );
    crate::diagnostics::log_worded_warning_for_person(line.into_string());
}
