//! The marks a sheet or board canvas draws, read in `view`: the installed
//! extensions' marks (#3068), the host's own mark on text drawn in a
//! stand-in font (#3401), and a device sheet symbol's link and stale pill
//! (#3511). Pure: nothing here changes a mark.

use std::path::Path;

use signex_i18n::{ids, t};

use crate::app::Signex;
use crate::canvas_marks::{MarkInk, MarkInput, MarkKind, MarkLayer};
use crate::extension::points::{MarkAnchor, MarkTone};

impl Signex {
    /// The marks on the document at `path`, in the window's language and the
    /// theme's inks; `None` when nothing marks it.
    pub(crate) fn canvas_mark_layer(&self, path: Option<&Path>) -> Option<MarkLayer> {
        canvas_mark_layer(self, path)
    }

    /// The marks on the sheet `window_id` shows.
    pub(crate) fn sheet_mark_layer(&self, window_id: iced::window::Id) -> Option<MarkLayer> {
        sheet_mark_layer(self, window_id)
    }

    /// The marks on the board `window_id` shows.
    pub(crate) fn board_mark_layer(&self, window_id: iced::window::Id) -> Option<MarkLayer> {
        board_mark_layer(self, window_id)
    }

    /// Text of the sheet at `path` drawn in a stand-in font (mockup row 205):
    /// a dashed warning outline around each, and on the first of each family
    /// a badge naming the family and the stand-in. Under the extensions'
    /// marks. Nothing before the installed-font scan has landed, as nothing
    /// can be called missing then. The texts are the ones `update` worked
    /// out (`stand_in_texts`).
    pub(crate) fn substituted_font_marks(&self, path: &Path) -> Vec<MarkInput> {
        substituted_font_marks(self, path)
    }

    /// Each device sheet symbol on the sheet at `path`: its link above it,
    /// and a warning pill under it when its library sheet changed (#3511,
    /// mockup row 230 state 3).
    pub(crate) fn device_sheet_marks(&self, path: &Path) -> Vec<MarkInput> {
        device_sheet_marks(self, path)
    }
}

fn canvas_mark_layer(app: &Signex, path: Option<&Path>) -> Option<MarkLayer> {
    let path = path?;
    let mut host = app.substituted_font_marks(path);
    host.extend(app.device_sheet_marks(path));
    host.extend(app.sheet_keepout_marks(path));
    let pending = app.document_state.pending_ghost(path);
    let extension = if app.extensions.is_empty() {
        None
    } else {
        let docs = &app.document_state;
        let document_key = |path: &Path| docs.document_path_key(path);
        MarkLayer::of(
            app.extensions.canvas_marks_on(path, &document_key),
            &app.ui_state.i18n,
            &app.document_view.panel_ctx.tokens,
            app.ui_state.text_scale,
        )
    };
    match extension {
        Some(mut layer) => {
            let extension_marks = std::mem::replace(&mut layer.inputs, host);
            layer.inputs.extend(extension_marks);
            layer.pending = pending;
            Some(layer)
        }
        None => (!host.is_empty() || pending.is_some()).then(|| MarkLayer {
            inputs: host,
            ink: MarkInk::from_tokens(&app.document_view.panel_ctx.tokens)
                .at_scale(app.ui_state.text_scale),
            pending,
        }),
    }
}

fn sheet_mark_layer(app: &Signex, window_id: iced::window::Id) -> Option<MarkLayer> {
    let docs = &app.document_state;
    let path = docs.sheet_path_for_window(window_id, &app.ui_state);
    app.canvas_mark_layer(path.map(|p| p.as_path()))
}

fn board_mark_layer(app: &Signex, window_id: iced::window::Id) -> Option<MarkLayer> {
    let path = app
        .undocked_pcb_path(window_id)
        .or_else(|| app.active_tab_path());
    app.canvas_mark_layer(path.as_deref())
}

fn substituted_font_marks(app: &Signex, path: &Path) -> Vec<MarkInput> {
    let texts = app.stand_in_texts(path);
    let mut marks = Vec::with_capacity(texts.len() + 1);
    let mut badged: Vec<&str> = Vec::new();
    for text in texts.iter() {
        let anchor = MarkAnchor::Object(text.item);
        marks.push(MarkInput {
            anchor: anchor.clone(),
            kind: MarkKind::DashedOutline,
            tone: MarkTone::Warning,
        });
        if badged
            .iter()
            .any(|seen| seen.eq_ignore_ascii_case(&text.family))
        {
            continue;
        }
        badged.push(&text.family);
        let words = t!(
            &app.ui_state.i18n,
            ids::PROJECT_FONTS_SUBSTITUTED_MARK,
            "family" => text.family.clone(),
            "standin" => signex_types::font::BUNDLED_DEFAULT_FAMILY.to_string()
        );
        marks.push(MarkInput {
            anchor,
            kind: MarkKind::Badge(words.into_string()),
            tone: MarkTone::Warning,
        });
    }
    marks
}

fn device_sheet_marks(app: &Signex, path: &Path) -> Vec<MarkInput> {
    let Some(engine) = app.document_state.engines.get(path) else {
        return Vec::new();
    };
    let i18n = &app.ui_state.i18n;
    let mut marks = Vec::new();
    for symbol in &engine.document().child_sheets {
        let Some(facts) = app.device_sheet_mark(path, symbol) else {
            continue;
        };
        let anchor = MarkAnchor::Object(symbol.uuid);
        let link = t!(
            i18n,
            ids::SHEET_SYNC_DEVICE_LINK,
            "library" => facts.link.library.as_str(),
            "name" => facts.sheet_name.as_str()
        );
        marks.push(MarkInput {
            anchor: anchor.clone(),
            kind: MarkKind::Link(link.into_string()),
            tone: MarkTone::Accent,
        });
        if let Some(changes) = facts.changes {
            marks.push(MarkInput {
                anchor,
                kind: MarkKind::Pill(crate::app::device_sheet::stale_pill(i18n, changes)),
                tone: MarkTone::Warning,
            });
        }
    }
    marks
}
