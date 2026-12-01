//! #3186, mockup rows 171 and 60b: with a block diagram or the Design
//! Notebook in front, the Properties dock says where that tab's properties
//! are, in Light and Dark, instead of asking for a schematic.

use signex_i18n::{MessageId, ids, t};
use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::layout_probe::lay_out_texts;

const WINDOW: iced::Size = iced::Size::new(300.0, 600.0);

/// The dock with `front` in front, no sheet or board, in `theme`.
fn dock_with(front: FrontTab, theme: ThemeId) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.has_schematic = false;
    ctx.has_pcb = false;
    ctx.pcb_board = None;
    ctx.front_tab = front;
    ctx.tokens = theme_tokens(theme);
    ctx
}

fn shown(ctx: &PanelContext) -> Vec<String> {
    lay_out_texts(view_panel(PanelKind::Properties, ctx), WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn line(ctx: &PanelContext, id: MessageId) -> String {
    t!(ctx.i18n, id).into_string()
}

#[test]
fn a_block_diagram_in_front_names_its_own_properties_pane() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let ctx = dock_with(FrontTab::BlockDiagram, theme);
        let texts = shown(&ctx);
        let fits = line(&ctx, ids::PANELS_PROPERTIES_IN_BLOCK_DIAGRAM);
        let schematic = line(&ctx, ids::PANELS_PROPERTIES_NEEDS_SCHEMATIC);
        assert!(texts.contains(&fits), "{theme:?}: {texts:?}");
        assert!(!texts.contains(&schematic), "{theme:?}: {texts:?}");
    }
}

#[test]
fn the_notebook_in_front_says_it_has_no_object_properties() {
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let ctx = dock_with(FrontTab::Notebook, theme);
        let texts = shown(&ctx);
        let fits = line(&ctx, ids::PANELS_PROPERTIES_IN_NOTEBOOK);
        let schematic = line(&ctx, ids::PANELS_PROPERTIES_NEEDS_SCHEMATIC);
        assert!(texts.contains(&fits), "{theme:?}: {texts:?}");
        assert!(!texts.contains(&schematic), "{theme:?}: {texts:?}");
    }
}

#[test]
fn the_two_lines_read_as_decided() {
    let ctx = dock_with(FrontTab::Other, ThemeId::GraphiteLight);
    assert_eq!(
        line(&ctx, ids::PANELS_PROPERTIES_IN_BLOCK_DIAGRAM),
        "The block diagram shows the properties of its selection in its own Properties pane, inside the tab."
    );
    assert_eq!(
        line(&ctx, ids::PANELS_PROPERTIES_IN_NOTEBOOK),
        "The Design Notebook has no object properties. Its outline, pages and references are in the side panel inside the tab."
    );
}

/// Any other tab keeps the lines it had: a project open asks for a
/// schematic, none open asks to open a project.
#[test]
fn another_tab_keeps_its_line() {
    let ctx = dock_with(FrontTab::Other, ThemeId::GraphiteDark);
    let texts = shown(&ctx);
    let open = line(&ctx, ids::PANELS_PROPERTIES_OPEN_PROJECT);
    assert!(texts.contains(&open), "{texts:?}");
}
