//! The Layout page's Sheet rules (#3666, mockup row m233): the Applies-to
//! list with its Add list, then the picked rule's minimum spacing, its
//! keepouts in mm from the frame's inner border, and the frame preview.

use iced::widget::{Column, Row, column, container, row};
use iced::{Alignment, Element, Length, Widget};
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::project::SheetRuleScope;
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::{SP, TS, caption, lm};
use crate::app::schematic_layout::{
    KeepoutField, LayoutMenu, LayoutPage, LayoutRulesMsg, SheetCell, cell_takes, cell_text,
};
use crate::app::{Message, Signex};
use crate::kit::{DropdownItem, DropdownMenu, GlyphButtonKind, dropdown_menu, glyph_button};

/// Width of the Applies-to column: 220 px at the 12 px body.
const SCOPES_W: f32 = TS.body * 220.0 / 12.0;
/// Width of a number cell of the keepout table.
const CELL_W: f32 = TS.body * 80.0 / 12.0;
/// The sizes Add sheet size or template… offers besides the open sheets'.
const STANDARD_SIZES: [&str; 5] = ["A4", "A3", "A2", "A1", "A0"];

/// How a scope reads in the Applies-to list.
pub(super) fn scope_label(i18n: &I18n, scope: &SheetRuleScope) -> Localized {
    match scope {
        SheetRuleScope::Template(id) => {
            t!(i18n, ids::DIALOG_ERC_LAYOUT_APPLIES_TEMPLATE, "id" => id.as_str())
        }
        SheetRuleScope::Size(size) => {
            t!(i18n, ids::DIALOG_ERC_LAYOUT_APPLIES_SIZE, "size" => size.as_str())
        }
        SheetRuleScope::Other => t!(i18n, ids::DIALOG_ERC_LAYOUT_APPLIES_OTHER),
    }
}

impl Signex {
    /// The scopes Add sheet size or template… offers: the templates and
    /// sizes of the project's open sheets, then the standard sizes, less
    /// the ones listed.
    fn addable_scopes(&self, page: &LayoutPage) -> Vec<SheetRuleScope> {
        addable_scopes(self, page)
    }

    pub(super) fn view_sheet_rules<'a>(
        &'a self,
        page: &'a LayoutPage,
        tokens: &ThemeTokens,
    ) -> Element<'a, Message> {
        view_sheet_rules(self, page, tokens)
    }

    /// One typed cell of the picked rule, drawn refused while it holds a
    /// value the rules cannot take.
    fn sheet_cell<'a>(
        &'a self,
        page: &LayoutPage,
        tokens: &ThemeTokens,
        cell: SheetCell,
    ) -> Element<'a, Message> {
        sheet_cell(self, page, tokens, cell)
    }

    /// The picked rule's keepouts: Name, X, Y, Width, Height and ✕.
    fn keepout_table<'a>(
        &'a self,
        page: &LayoutPage,
        tokens: &ThemeTokens,
    ) -> Element<'a, Message> {
        keepout_table(self, page, tokens)
    }
}

fn addable_scopes(app: &Signex, page: &LayoutPage) -> Vec<SheetRuleScope> {
    let listed = page.scopes();
    let docs = &app.document_state;
    let mut scopes: Vec<SheetRuleScope> = Vec::new();
    for (path, engine) in &docs.engines {
        if docs.document_project(path).map(|p| p.id) != Some(page.project) {
            continue;
        }
        let sheet = engine.document();
        if let Some(id) = sheet
            .page_template
            .as_deref()
            .filter(|id| !id.trim().is_empty())
        {
            scopes.push(SheetRuleScope::Template(id.trim().to_string()));
        }
        scopes.push(SheetRuleScope::Size(SheetRuleScope::size_token(
            &sheet.paper_size,
        )));
    }
    scopes.extend(STANDARD_SIZES.map(|size| SheetRuleScope::Size(size.to_string())));
    let mut offered: Vec<SheetRuleScope> = Vec::new();
    for scope in scopes {
        if !listed.contains(&scope) && !offered.contains(&scope) {
            offered.push(scope);
        }
    }
    offered
}

fn view_sheet_rules<'a>(
    app: &'a Signex,
    page: &'a LayoutPage,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let i18n: &I18n = &app.ui_state.i18n;
    let heading =
        |id| super::super::super::rule_editor::section_heading::<Message>(i18n, id, tokens);
    let mut scopes: Column<Element<'a, Message>> = Column::new().spacing(SP.xs);
    for scope in page.scopes() {
        let picked = scope == page.scope;
        scopes = scopes.push(
            button(text(scope_label(i18n, &scope)).size(TS.body))
                .width(Length::Fill)
                .padding([SP.s, SP.m])
                .on_press(lm(LayoutRulesMsg::ScopePicked(scope)))
                .style(crate::kit::button::list_row(tokens, picked))
                .boxed(),
        );
    }
    let addable: Vec<DropdownItem<'a, SheetRuleScope>> = app
        .addable_scopes(page)
        .into_iter()
        .map(|scope| {
            let label = scope_label(i18n, &scope);
            DropdownItem::entry(scope, label)
        })
        .collect();
    let add = dropdown_menu(
        tokens,
        app.ui_state.text_scale,
        DropdownMenu {
            items: addable,
            shown: t!(i18n, ids::DIALOG_ERC_LAYOUT_ADD_SCOPE).into(),
            is_open: page.menu == Some(LayoutMenu::AddScope),
            on_toggle: lm(LayoutRulesMsg::MenuToggled(LayoutMenu::AddScope)),
            on_close: lm(LayoutRulesMsg::MenuClosed),
        },
        |scope| lm(LayoutRulesMsg::ScopeAdded(scope)),
    );
    let applies = column![
        heading(ids::DIALOG_ERC_LAYOUT_COL_APPLIES),
        scopes,
        add,
        caption(i18n, ids::DIALOG_ERC_LAYOUT_SCOPE_NOTE, tokens),
    ]
    .spacing(SP.m)
    .width(Length::Fixed(SCOPES_W));
    let rule = column![
        heading(ids::DIALOG_ERC_LAYOUT_MIN_SPACING),
        container(app.sheet_cell(page, tokens, SheetCell::Spacing))
            .width(Length::Fixed(CELL_W * 1.5)),
        heading(ids::DIALOG_ERC_LAYOUT_KEEPOUTS),
        app.keepout_table(page, tokens),
        row![
            glyph_button(
                tokens,
                GlyphButtonKind::Regular,
                Some(crate::icons::icon_plus(app.ui_state.effective_theme_id())),
                t!(i18n, ids::DIALOG_ERC_LAYOUT_KEEPOUT_ADD),
                Some(lm(LayoutRulesMsg::KeepoutAdded)),
            ),
            glyph_button(
                tokens,
                GlyphButtonKind::Regular,
                None,
                t!(i18n, ids::DIALOG_ERC_LAYOUT_KEEPOUT_DRAW),
                Some(lm(LayoutRulesMsg::DrawOnSheetRequested)),
            ),
        ]
        .spacing(SP.s),
        caption(i18n, ids::DIALOG_ERC_LAYOUT_KEEPOUT_NOTE, tokens),
        heading(ids::DIALOG_ERC_LAYOUT_PREVIEW),
        app.view_layout_preview(page, tokens),
    ]
    .spacing(SP.m)
    .width(Length::Fill);
    row![applies, rule].spacing(SP.l).boxed()
}

fn sheet_cell<'a>(
    app: &'a Signex,
    page: &LayoutPage,
    tokens: &ThemeTokens,
    cell: SheetCell,
) -> Element<'a, Message> {
    let i18n: &I18n = &app.ui_state.i18n;
    let value = cell_text(page, cell);
    let refused = !cell_takes(cell, &value);
    let unit: signex_widgets::Label<'a> = match cell {
        SheetCell::Keepout(_, KeepoutField::Name) => UserText::new(String::new()).into(),
        _ => t!(i18n, ids::DIALOG_ERC_LAYOUT_MM).into(),
    };
    crate::kit::unit_field(
        tokens,
        value,
        unit,
        refused,
        move |text| lm(LayoutRulesMsg::CellEdited(cell, text)),
        lm(LayoutRulesMsg::Applied),
    )
}

fn keepout_table<'a>(
    app: &'a Signex,
    page: &LayoutPage,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let i18n: &I18n = &app.ui_state.i18n;
    let head = |id, width: Length| -> Element<'a, Message> {
        container(
            text(t!(i18n, id))
                .size(TS.caption)
                .color(crate::styles::ti(tokens.text_secondary)),
        )
        .width(width)
        .boxed()
    };
    let number = Length::Fixed(CELL_W);
    let header: Row<Element<'a, Message>> = row![
        head(ids::DIALOG_ERC_LAYOUT_COL_NAME, Length::Fill),
        head(ids::DIALOG_ERC_LAYOUT_COL_X, number),
        head(ids::DIALOG_ERC_LAYOUT_COL_Y, number),
        head(ids::DIALOG_ERC_LAYOUT_COL_W, number),
        head(ids::DIALOG_ERC_LAYOUT_COL_H, number),
        container(iced::widget::Space::new()).width(Length::Fixed(TS.body * 2.0)),
    ]
    .spacing(SP.s);
    let count = (page.draft.sheet.iter())
        .find(|rule| rule.applies == page.scope)
        .map_or(0, |rule| rule.keepouts.len());
    let mut rows: Column<Element<'a, Message>> = Column::new().spacing(SP.xs).push(header.boxed());
    for index in 0..count {
        let mut line: Row<Element<'a, Message>> =
            Row::new().spacing(SP.s).align_y(Alignment::Center);
        for field in KeepoutField::ALL {
            let width = match field {
                KeepoutField::Name => Length::Fill,
                _ => number,
            };
            let cell = app.sheet_cell(page, tokens, SheetCell::Keepout(index, field));
            line = line.push(container(cell).width(width).boxed());
        }
        line = line.push(crate::kit::icon_button(
            tokens,
            crate::icons::icon_close(app.ui_state.effective_theme_id()),
            Some(lm(LayoutRulesMsg::KeepoutRemoved(index))),
        ));
        rows = rows.push(line.boxed());
    }
    rows.boxed()
}
