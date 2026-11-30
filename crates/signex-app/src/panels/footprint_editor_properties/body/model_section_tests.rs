//! The 3D model section of the footprint Properties (#3132, Caner
//! 2026-11-27): shown with nothing selected in the Pads and the 3D mode,
//! with and without a model, in both Graphite themes, and its buttons.

use std::path::PathBuf;

use iced::Widget as _;
use signex_library::{Footprint, FootprintFile};
use signex_types::theme::{ThemeId, theme_tokens};

use super::view_body;
use crate::app::{FootprintDocument, Signex, TabInfo, TabKind};
use crate::layout_probe::{lay_out_texts, messages_on_click};
use crate::library::editor::footprint::EditorMode;
use crate::panels::{FootprintEditorPanelContext, FpModelMsg, PanelMsg, PanelPalette};

const PATH: &str = "model-section-tests.snxfpt";
const DOCK: iced::Size = iced::Size::new(300.0, 4000.0);

fn app_with(model: Option<&[u8]>, mode: EditorMode) -> Signex {
    let path = PathBuf::from(PATH);
    let mut file = FootprintFile::from_footprint(Footprint::empty("R0603"));
    if let Some(bytes) = model {
        let uuid = file.footprints[0].uuid;
        file.attach_step_model(uuid, "R0603.step", bytes);
    }
    let mut editor = FootprintDocument::new(path.clone(), file);
    editor.gui.state.mode = mode;
    let (mut app, _task) = Signex::new();
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "R0603".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path),
    });
    app.document_state.active_tab = 0;
    app.refresh_panel_ctx();
    app
}

fn panel_ctx(app: &Signex) -> FootprintEditorPanelContext {
    app.document_view
        .panel_ctx
        .footprint_editor
        .as_deref()
        .cloned()
        .expect("the footprint editor panel context is built")
}

fn body<'a>(
    app: &'a Signex,
    fp: &'a FootprintEditorPanelContext,
    tokens: &'a signex_types::theme::ThemeTokens,
) -> iced::Element<'a, PanelMsg> {
    let i18n = signex_i18n::I18n::en_us();
    view_body(
        fp,
        PanelPalette::from_tokens(tokens),
        tokens,
        &app.document_view.panel_ctx.collapsed_sections,
        signex_types::coord::Unit::Mm,
        &i18n,
    )
    .boxed()
}

fn texts(element: iced::Element<'_, PanelMsg>) -> Vec<String> {
    lay_out_texts(element, DOCK)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn model_presses(element: iced::Element<'_, PanelMsg>, label: &str) -> Vec<FpModelMsg> {
    messages_on_click(element, DOCK, label)
        .into_iter()
        .filter_map(|msg| match msg {
            PanelMsg::FpModel(press) => Some(press),
            _ => None,
        })
        .collect()
}

const MODES: [EditorMode; 2] = [EditorMode::Normal, EditorMode::View3d];
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

#[test]
fn without_a_model_the_section_offers_attach_in_both_modes_and_themes() {
    for mode in MODES {
        let app = app_with(None, mode);
        let fp = panel_ctx(&app);
        assert_eq!(fp.step_model, None);
        for theme in THEMES {
            let tokens = theme_tokens(theme);
            let shown = texts(body(&app, &fp, &tokens));
            let at = |label: &str| shown.iter().any(|t| t == label);
            assert!(at("3D MODEL"), "{mode:?} {theme:?}: {shown:?}");
            assert!(at("Attach STEP…"), "{mode:?} {theme:?}: {shown:?}");
            assert!(
                at("Attach a .step or .stp file. It is stored in the footprint file."),
                "{shown:?}"
            );
            assert!(!at("Remove"), "{shown:?}");
            let pressed = model_presses(body(&app, &fp, &tokens), "Attach STEP…");
            assert_eq!(pressed, [FpModelMsg::AttachClicked], "{mode:?} {theme:?}");
        }
    }
}

#[test]
fn with_a_model_the_section_names_it_and_offers_remove() {
    let hash = signex_library::step_model_hash(b"ISO-10303-21;");
    for mode in MODES {
        let app = app_with(Some(b"ISO-10303-21;"), mode);
        let fp = panel_ctx(&app);
        for theme in THEMES {
            let tokens = theme_tokens(theme);
            let shown = texts(body(&app, &fp, &tokens));
            let at = |label: &str| shown.iter().any(|t| t == label);
            assert!(at("3D MODEL"), "{mode:?} {theme:?}: {shown:?}");
            assert!(at("R0603.step"), "{shown:?}");
            assert!(at(&hash[..16]), "{shown:?}");
            assert!(at("Attach STEP…") && at("Remove"), "{shown:?}");
            let pressed = model_presses(body(&app, &fp, &tokens), "Remove");
            assert_eq!(pressed, [FpModelMsg::RemoveClicked], "{mode:?} {theme:?}");
        }
    }
}

/// The section's buttons run the editor's STEP model flow: Attach STEP…
/// opens the file dialog, Remove takes the model off as one undo step.
#[test]
fn the_section_buttons_reach_the_editor() {
    let mut app = app_with(Some(b"ISO-10303-21;"), EditorMode::Normal);
    let msg = crate::app::Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::FpModel(
        FpModelMsg::AttachClicked,
    )));
    assert!(app.update(msg).units() > 0, "the file dialog opens");
    let msg = crate::app::Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::FpModel(
        FpModelMsg::RemoveClicked,
    )));
    drop(app.update(msg));
    let editor = app
        .document_state
        .footprint_editors
        .get(&PathBuf::from(PATH));
    let editor = editor.expect("the tab's editor");
    assert!(editor.primitive().step_attachment.is_none());
    assert!(editor.draft.history.can_undo());
    assert_eq!(panel_ctx(&app).step_model, None, "the section follows");
}
