//! Page Options ▸ Format ▸ Template (#3510): the frame templates grouped
//! Built-in, Library templates and Project templates, and the template the
//! sheet names. The list is model data the app fills (`app/sheet_templates`);
//! whether the menu is open is Document Options view state. Where templates
//! are found and how a pick applies: `docs/SHEET_TEMPLATES.md`.

use std::sync::Arc;

use super::super::*;
use super::doc_rows::{label_row, row_label};
use crate::kit::{DropdownItem, DropdownMenu, dropdown_menu};
use signex_i18n::{I18n, UserText, ids, t};
use signex_widgets::Label;

/// A group of the template menu, in the order the menu draws them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageTemplateGroupKind {
    /// The templates that ship with Signex, after "Built-in default".
    BuiltIn,
    /// The open libraries' templates: one group named "Library templates"
    /// (`None`), or one per library, by its name, when more than one
    /// library has templates.
    Library(Option<String>),
    /// The project's templates.
    Project,
}

/// One template of the menu: its id and the name it is shown with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageTemplateRow {
    pub id: String,
    pub name: String,
}

/// The rows of one group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageTemplateGroup {
    pub kind: PageTemplateGroupKind,
    pub rows: Vec<PageTemplateRow>,
}

/// What the Template row shows: the template list and the sheet's id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageTemplateFacts {
    /// The active sheet's template id; `None` is the built-in default.
    pub current: Option<String>,
    /// The groups, each id listed once; shared with the app's model.
    pub groups: Arc<Vec<PageTemplateGroup>>,
}

impl PageTemplateFacts {
    /// The row of the sheet's template, when a group lists it.
    pub fn current_row(&self) -> Option<&PageTemplateRow> {
        let id = self.current.as_deref()?;
        self.groups
            .iter()
            .flat_map(|group| group.rows.iter())
            .find(|row| row.id == id)
    }

    /// The sheet names a template no group lists: its id, kept as it is.
    pub fn missing_id(&self) -> Option<&str> {
        let id = self.current.as_deref()?;
        self.current_row().is_none().then_some(id)
    }
}

/// An event of the Template row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageTemplateMsg {
    /// The field was pressed: the menu opens or closes.
    MenuToggled,
    /// A press outside the open menu.
    MenuClosed,
    /// A row was picked: a template id, or `None` for "Built-in default".
    Picked(Option<String>),
}

fn msg(event: PageTemplateMsg) -> PanelMsg {
    PanelMsg::PageTemplate(event)
}

fn group_label<'a>(i18n: &I18n, kind: &PageTemplateGroupKind) -> Label<'a> {
    match kind {
        PageTemplateGroupKind::BuiltIn => t!(i18n, ids::PANELS_PAGE_TEMPLATE_GROUP_BUILTIN).into(),
        PageTemplateGroupKind::Library(None) => {
            t!(i18n, ids::PANELS_PAGE_TEMPLATE_GROUP_LIBRARY).into()
        }
        PageTemplateGroupKind::Library(Some(name)) => UserText::new(name.clone()).into(),
        PageTemplateGroupKind::Project => t!(i18n, ids::PANELS_PAGE_TEMPLATE_GROUP_PROJECT).into(),
    }
}

fn missing_label<'a>(i18n: &I18n, id: &str) -> Label<'a> {
    t!(i18n, ids::PANELS_PAGE_TEMPLATE_MISSING, "id" => id).into()
}

/// The field's text: the sheet's template, its missing id, or "Built-in
/// default" when it names none.
pub(crate) fn shown_label<'a>(i18n: &I18n, facts: &PageTemplateFacts) -> Label<'a> {
    if let Some(row) = facts.current_row() {
        return UserText::new(row.name.clone()).into();
    }
    match facts.missing_id() {
        Some(id) => missing_label(i18n, id),
        None => t!(i18n, ids::PANELS_PAGE_TEMPLATE_DEFAULT).into(),
    }
}

/// The open menu: a missing id first, as the row it is, then each group
/// under its heading, "Built-in default" leading the built-ins.
pub(crate) fn template_items<'a>(
    i18n: &I18n,
    facts: &PageTemplateFacts,
) -> Vec<DropdownItem<'a, Option<String>>> {
    let mut items = Vec::new();
    if let Some(id) = facts.missing_id() {
        items.push(DropdownItem::entry(
            Some(id.to_string()),
            missing_label(i18n, id),
        ));
    }
    for group in facts.groups.iter() {
        items.push(DropdownItem::Heading(group_label(i18n, &group.kind)));
        if group.kind == PageTemplateGroupKind::BuiltIn {
            items.push(DropdownItem::entry(
                None,
                t!(i18n, ids::PANELS_PAGE_TEMPLATE_DEFAULT),
            ));
        }
        for row in &group.rows {
            items.push(DropdownItem::entry(
                Some(row.id.clone()),
                UserText::new(row.name.clone()),
            ));
        }
    }
    items
}

/// The Template row of Page Options in Template format.
pub(super) fn template_row<'a>(ctx: &'a PanelContext) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let facts = &ctx.page_templates;
    let menu = dropdown_menu(
        &ctx.tokens,
        ctx.text_scale,
        DropdownMenu {
            items: template_items(i18n, facts),
            shown: shown_label(i18n, facts),
            is_open: ctx.document_options.template_menu_open,
            on_toggle: msg(PageTemplateMsg::MenuToggled),
            on_close: msg(PageTemplateMsg::MenuClosed),
        },
        |id| msg(PageTemplateMsg::Picked(id)),
    );
    label_row(
        row_label(t!(i18n, ids::PANELS_PAGE_TEMPLATE), &ctx.tokens),
        menu,
    )
}
