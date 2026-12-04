//! Page Options ▸ Template (#3510): the menu's rows and groups, the field's
//! text for a sheet naming no template, a listed one or a missing one, and
//! the rows staying inside the panel in both Graphite themes.

use std::sync::Arc;

use iced::{Size, Widget as _};
use signex_i18n::I18n;
use signex_types::schematic::PageFormatMode;
use signex_types::theme::{ThemeId, theme_tokens};

use super::page_template::{shown_label, template_items};
use super::view_properties_general;
use crate::kit::DropdownItem;
use crate::layout_probe::{lay_out_overlay_texts, lay_out_texts};
use crate::panels::{
    PageTemplateFacts, PageTemplateGroup, PageTemplateGroupKind, PageTemplateRow, PanelContext,
};

fn row(id: &str, name: &str) -> PageTemplateRow {
    PageTemplateRow {
        id: id.to_string(),
        name: name.to_string(),
    }
}

fn facts(current: Option<&str>) -> PageTemplateFacts {
    PageTemplateFacts {
        current: current.map(str::to_string),
        groups: Arc::new(vec![
            PageTemplateGroup {
                kind: PageTemplateGroupKind::BuiltIn,
                rows: vec![row("iso_a4_landscape", "ISO A4 landscape")],
            },
            PageTemplateGroup {
                kind: PageTemplateGroupKind::Library(None),
                rows: vec![row("lab_a3", "Lab A3")],
            },
            PageTemplateGroup {
                kind: PageTemplateGroupKind::Project,
                rows: vec![row("acme_a4", "Acme A4")],
            },
        ]),
    }
}

/// Bidi isolation marks Fluent puts around a placeable.
fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// Each item as `# heading` or `value: label`.
fn lines(items: Vec<DropdownItem<'_, Option<String>>>) -> Vec<String> {
    items
        .into_iter()
        .map(|item| match item {
            DropdownItem::Heading(label) => format!("# {}", plain(label.as_str())),
            DropdownItem::Entry { value, label, .. } => {
                format!("{}: {}", value.unwrap_or_default(), plain(label.as_str()))
            }
        })
        .collect()
}

#[test]
fn the_menu_groups_built_in_library_and_project_templates() {
    let en = I18n::en_us();
    assert_eq!(
        lines(template_items(&en, &facts(None))),
        [
            "# Built-in",
            ": Built-in default",
            "iso_a4_landscape: ISO A4 landscape",
            "# Library templates",
            "lab_a3: Lab A3",
            "# Project templates",
            "acme_a4: Acme A4",
        ]
    );
}

#[test]
fn a_library_group_is_named_by_its_library_when_it_has_a_name() {
    let en = I18n::en_us();
    let named = PageTemplateFacts {
        current: None,
        groups: Arc::new(vec![PageTemplateGroup {
            kind: PageTemplateGroupKind::Library(Some("Acme Parts".to_string())),
            rows: vec![row("acme_a4", "Acme A4")],
        }]),
    };
    assert_eq!(
        lines(template_items(&en, &named)),
        ["# Acme Parts", "acme_a4: Acme A4"]
    );
}

/// The field shows the sheet's template, "Built-in default" with none, and
/// a missing id as itself: the menu lists it first, so it stays picked.
#[test]
fn the_field_shows_the_template_the_default_or_the_missing_id() {
    let en = I18n::en_us();
    let shown = |current| plain(shown_label(&en, &facts(current)).as_str());
    assert_eq!(shown(None), "Built-in default");
    assert_eq!(shown(Some("lab_a3")), "Lab A3");
    assert_eq!(shown(Some("gone")), "gone (missing)");
    let missing = lines(template_items(&en, &facts(Some("gone"))));
    assert_eq!(missing[0], "gone: gone (missing)");
    assert_eq!(facts(Some("gone")).missing_id(), Some("gone"));
    assert_eq!(facts(Some("acme_a4")).missing_id(), None);
}

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const DOCK_WIDTH: f32 = 300.0;

fn template_context(theme: ThemeId, open: bool) -> PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(theme);
    ctx.theme_id = theme;
    ctx.page_format_mode = PageFormatMode::Template;
    ctx.page_templates = facts(Some("acme_a4"));
    ctx.document_options.template_menu_open = open;
    ctx
}

/// The Template row and every row of its open menu lie inside the dock, in
/// Light and Dark.
#[test]
fn the_template_rows_stay_inside_the_panel_in_both_themes() {
    let window = Size::new(DOCK_WIDTH, 4000.0);
    for theme in THEMES {
        let closed = template_context(theme, false);
        let texts = lay_out_texts(
            view_properties_general(&closed, iced::Color::BLACK).boxed(),
            window,
        );
        let field = (texts.iter())
            .find(|text| text.text == "Acme A4")
            .unwrap_or_else(|| panic!("no Template field in {theme:?}"));
        assert!(
            field.bounds.x >= 0.0 && field.bounds.x + field.bounds.width <= DOCK_WIDTH,
            "the field {:?} leaves the dock in {theme:?}",
            field.bounds
        );

        let open = template_context(theme, true);
        let rows = lay_out_overlay_texts(
            view_properties_general(&open, iced::Color::BLACK).boxed(),
            window,
        );
        for name in ["Built-in default", "ISO A4 landscape", "Lab A3", "Acme A4"] {
            let row = (rows.iter())
                .find(|text| plain(&text.text) == name)
                .unwrap_or_else(|| panic!("no menu row {name:?} in {theme:?}: {rows:#?}"));
            assert!(
                row.bounds.x >= 0.0 && row.bounds.x + row.bounds.width <= DOCK_WIDTH,
                "the row {name:?} at {:?} leaves the dock in {theme:?}",
                row.bounds
            );
        }
    }
}
