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
        let path = path?;
        let mut host = self.substituted_font_marks(path);
        host.extend(self.device_sheet_marks(path));
        host.extend(self.sheet_keepout_marks(path));
        let extension = if self.extensions.is_empty() {
            None
        } else {
            let docs = &self.document_state;
            let document_key = |path: &Path| docs.document_path_key(path);
            MarkLayer::of(
                self.extensions.canvas_marks_on(path, &document_key),
                &self.ui_state.i18n,
                &self.document_view.panel_ctx.tokens,
            )
        };
        match extension {
            Some(mut layer) => {
                let extension_marks = std::mem::replace(&mut layer.inputs, host);
                layer.inputs.extend(extension_marks);
                Some(layer)
            }
            None => (!host.is_empty()).then(|| MarkLayer {
                inputs: host,
                ink: MarkInk::from_tokens(&self.document_view.panel_ctx.tokens),
            }),
        }
    }

    /// The marks on the sheet `window_id` shows.
    pub(crate) fn sheet_mark_layer(&self, window_id: iced::window::Id) -> Option<MarkLayer> {
        let docs = &self.document_state;
        let path = docs.sheet_path_for_window(window_id, &self.ui_state);
        self.canvas_mark_layer(path.map(|p| p.as_path()))
    }

    /// The marks on the board `window_id` shows.
    pub(crate) fn board_mark_layer(&self, window_id: iced::window::Id) -> Option<MarkLayer> {
        let path = self
            .undocked_pcb_path(window_id)
            .or_else(|| self.active_tab_path());
        self.canvas_mark_layer(path.as_deref())
    }

    /// Text of the sheet at `path` drawn in a stand-in font (mockup row 205):
    /// a dashed warning outline around each, and on the first of each family
    /// a badge naming the family and the stand-in. Under the extensions'
    /// marks. Nothing before the installed-font scan has landed, as nothing
    /// can be called missing then.
    pub(crate) fn substituted_font_marks(&self, path: &Path) -> Vec<MarkInput> {
        let Some(catalog) = crate::fonts::catalog::installed() else {
            return Vec::new();
        };
        let Some(engine) = self.document_state.engines.get(path) else {
            return Vec::new();
        };
        let project = crate::fonts::project_fonts::current();
        let texts =
            crate::fonts::document_report::substituted_texts(engine.document(), catalog, &project);
        let mut marks = Vec::with_capacity(texts.len() + 1);
        let mut badged: Vec<&str> = Vec::new();
        for text in &texts {
            let anchor = MarkAnchor::Object(text.item.uuid);
            marks.push(MarkInput {
                anchor,
                kind: MarkKind::DashedOutline,
                tone: MarkTone::Warning,
            });
            if badged
                .iter()
                .any(|seen| seen.eq_ignore_ascii_case(text.family))
            {
                continue;
            }
            badged.push(text.family);
            let words = t!(
                &self.ui_state.i18n,
                ids::PROJECT_FONTS_SUBSTITUTED_MARK,
                "family" => text.family.to_string(),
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

    /// Each device sheet symbol on the sheet at `path`: its link above it,
    /// and a warning pill under it when its library sheet changed (#3511,
    /// mockup row 230 state 3).
    pub(crate) fn device_sheet_marks(&self, path: &Path) -> Vec<MarkInput> {
        let Some(engine) = self.document_state.engines.get(path) else {
            return Vec::new();
        };
        let i18n = &self.ui_state.i18n;
        let mut marks = Vec::new();
        for symbol in &engine.document().child_sheets {
            let Some(facts) = self.device_sheet_facts(path, symbol.uuid) else {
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
                anchor,
                kind: MarkKind::Link(link.into_string()),
                tone: MarkTone::Accent,
            });
            if let Some(changes) = &facts.changes {
                marks.push(MarkInput {
                    anchor,
                    kind: MarkKind::Pill(crate::app::device_sheet::stale_pill(i18n, changes)),
                    tone: MarkTone::Warning,
                });
            }
        }
        marks
    }
}
