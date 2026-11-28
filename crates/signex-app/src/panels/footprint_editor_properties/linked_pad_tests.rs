//! Caner 2026-11-28, #3244 (mockup row 192, item D6): a sketch entity that
//! drives a pad shows a Linked pad row with Jump to pad ▸, whose click asks
//! for that pad.

use std::path::PathBuf;

use iced::Widget as _;
use iced::widget::Column;
use signex_i18n::I18n;
use signex_library::{Footprint, FootprintFile};
use signex_sketch::id::SketchEntityId;
use signex_types::theme::{ThemeId, theme_tokens};

use super::super::body::Ctx;
use super::view_linked_pad;
use crate::app::{FootprintDocument, Signex, TabInfo, TabKind};
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::library::editor::footprint::state::LinkedPad;
use crate::panels::{
    FootprintEditorPanelContext, FootprintModeKind, PanelMsg, PanelPalette, SketchFixMsg,
};

const PATH: &str = "linked-pad.snxfpt";
const DOCK: iced::Size = iced::Size::new(300.0, 1200.0);

fn app() -> Signex {
    let path = PathBuf::from(PATH);
    let file = FootprintFile::from_footprint(Footprint::empty("linked"));
    let (mut app, _task) = Signex::new();
    app.document_state
        .footprint_editors
        .insert(path.clone(), FootprintDocument::new(path.clone(), file));
    app.document_state.tabs.push(TabInfo {
        title: "linked".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path),
    });
    app.document_state.active_tab = 0;
    app.refresh_panel_ctx();
    app
}

fn sketch_ctx(app: &Signex, linked: Option<LinkedPad>) -> FootprintEditorPanelContext {
    let mut fp = app
        .document_view
        .panel_ctx
        .footprint_editor
        .as_deref()
        .cloned()
        .expect("the footprint editor panel context is built");
    fp.mode_kind = FootprintModeKind::Sketch;
    fp.linked_pad = linked;
    fp
}

fn view<'a>(
    app: &'a Signex,
    fp: &'a FootprintEditorPanelContext,
    tokens: &'a signex_types::theme::ThemeTokens,
    i18n: &I18n,
) -> iced::Element<'a, PanelMsg> {
    let cx = Ctx {
        fp,
        palette: PanelPalette::from_tokens(tokens),
        tokens,
        collapsed: &app.document_view.panel_ctx.collapsed_sections,
        unit: signex_types::coord::Unit::Mm,
        i18n,
    };
    view_linked_pad(Column::new(), cx).boxed()
}

fn plain(texts: Vec<crate::layout_probe::LaidOutText>) -> Vec<String> {
    texts
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

#[test]
fn a_driving_entity_shows_its_pad_with_jump_to_pad() {
    let app = app();
    let entity = SketchEntityId::new();
    let fp = sketch_ctx(
        &app,
        Some(LinkedPad {
            entity,
            pad_idx: 0,
            number: "6".into(),
            instance: None,
        }),
    );
    let i18n = I18n::en_us();
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(theme);
        let texts = plain(lay_out_texts(view(&app, &fp, &tokens, &i18n), DOCK));
        for shown in ["Pad 6 · Single pad", "Jump to pad ▸"] {
            assert!(
                texts.iter().any(|t| t == shown),
                "{theme:?}: {shown:?} missing: {texts:?}"
            );
        }
        assert!(
            texts.iter().any(|t| t.eq_ignore_ascii_case("Linked pad")),
            "{theme:?}: no section title: {texts:?}"
        );
        let sent = messages_on_click(view(&app, &fp, &tokens, &i18n), DOCK, "Jump to pad ▸");
        assert!(
            sent.iter().any(|m| matches!(
                m,
                PanelMsg::SketchFix(SketchFixMsg::JumpToPadClicked { entity: e }) if *e == entity
            )),
            "{theme:?}: {sent:?}"
        );
    }
}

#[test]
fn an_entity_that_drives_no_pad_shows_no_linked_pad() {
    let app = app();
    let fp = sketch_ctx(&app, None);
    let i18n = I18n::en_us();
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    assert!(lay_out_texts(view(&app, &fp, &tokens, &i18n), DOCK).is_empty());
}
