//! The ERC dialog's Layout page (#3666, mockup rows m232, m233): the side
//! list of Net drawing policies and Sheet rules, the section it picks, and
//! the page's footer (Reset to shipped profile, Cancel, Apply, Run ERC). A
//! pure view over the slice's `LayoutPage`; every press is a
//! `LayoutRulesMsg`.

mod policies;
mod preview;
mod sheet_rules;

use iced::widget::{Column, column, container, row};
use iced::{Element, Length, Widget};
use signex_i18n::{I18n, MessageId, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use crate::app::schematic_layout::{ErcPage, LayoutPage, LayoutRulesMsg, LayoutSection};
use crate::app::sheet_in_view::project_of_sheet_in_view;
use crate::app::{ErcMsg, Message, Signex};
use crate::kit::{FooterAction, FooterKind, Segment};
use crate::styles::{Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// Width of the side list: 180 px at the 12 px body.
const SIDE_W: f32 = TS.body * 180.0 / 12.0;

pub(super) fn lm(msg: LayoutRulesMsg) -> Message {
    Message::Erc(ErcMsg::Layout(msg))
}

/// A muted caption under a field.
pub(super) fn caption<'a>(
    i18n: &I18n,
    id: MessageId,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    text(t!(i18n, id))
        .size(TS.caption)
        .color(crate::styles::ti(tokens.text_secondary))
        .boxed()
}

impl Signex {
    /// The dialog's top switch: the rule list and matrix, or the Layout page.
    pub(in crate::app::view) fn view_erc_page_switch<'a>(
        &'a self,
        tokens: &ThemeTokens,
    ) -> Element<'a, Message> {
        view_erc_page_switch(self, tokens)
    }

    /// The Layout page: the side list, then its section.
    pub(in crate::app::view) fn view_erc_layout_page<'a>(
        &'a self,
        page: &'a LayoutPage,
        tokens: &ThemeTokens,
    ) -> Element<'a, Message> {
        view_erc_layout_page(self, page, tokens)
    }

    /// The Layout page's footer: Reset to shipped profile at the left;
    /// Cancel, Apply and Run ERC at the right.
    pub(in crate::app::view) fn view_erc_layout_footer<'a>(
        &'a self,
        page: &'a LayoutPage,
        tokens: &ThemeTokens,
    ) -> Element<'a, Message> {
        view_erc_layout_footer(self, page, tokens)
    }
}

fn view_erc_page_switch<'a>(app: &'a Signex, tokens: &ThemeTokens) -> Element<'a, Message> {
    let i18n: &I18n = &app.ui_state.i18n;
    let switch = crate::kit::segmented(
        tokens,
        vec![
            Segment::new(
                ErcPage::Rules,
                t!(i18n, signex_i18n::ids::DIALOG_ERC_PAGE_RULES),
            ),
            Segment::new(
                ErcPage::Layout,
                t!(i18n, signex_i18n::ids::DIALOG_ERC_PAGE_LAYOUT),
            )
            .enabled(project_of_sheet_in_view(app).is_some()),
        ],
        app.ui_state.schematic_layout.erc_page,
        |page| lm(LayoutRulesMsg::ErcPagePicked(page)),
    );
    container(container(switch).width(Length::Fixed(SIDE_W * 2.0)))
        .padding([SP.s, SP.l])
        .width(Length::Fill)
        .boxed()
}

fn view_erc_layout_page<'a>(
    app: &'a Signex,
    page: &'a LayoutPage,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let i18n: &I18n = &app.ui_state.i18n;
    let entry = |section: LayoutSection, label: MessageId| {
        let picked = page.section == section;
        button(text(t!(i18n, label)).size(TS.body))
            .width(Length::Fill)
            .padding([SP.s, SP.m])
            .on_press(lm(LayoutRulesMsg::SectionPicked(section)))
            .style(crate::kit::button::list_row(tokens, picked))
            .boxed()
    };
    let side: Column<Element<'a, Message>> = column![
        super::super::rule_editor::section_heading(
            i18n,
            signex_i18n::ids::DIALOG_ERC_PAGE_LAYOUT,
            tokens
        ),
        entry(
            LayoutSection::NetPolicies,
            signex_i18n::ids::DIALOG_ERC_LAYOUT_NET_POLICIES
        ),
        entry(
            LayoutSection::SheetRules,
            signex_i18n::ids::DIALOG_ERC_LAYOUT_SHEET_RULES
        ),
    ]
    .spacing(SP.xs)
    .padding(SP.m)
    .width(Length::Fixed(SIDE_W));
    let section = match page.section {
        LayoutSection::NetPolicies => app.view_net_policies(page, tokens),
        LayoutSection::SheetRules => app.view_sheet_rules(page, tokens),
    };
    let body = crate::kit::pane_scroll::pane_scroll_embedded(
        tokens,
        container(section).padding(SP.l).width(Length::Fill).boxed(),
    );
    row![
        container(side)
            .height(Length::Fill)
            .style(crate::styles::toolbar_strip(tokens)),
        crate::kit::divider::vertical(tokens),
        body,
    ]
    .height(Length::Fill)
    .boxed()
}

fn view_erc_layout_footer<'a>(
    app: &'a Signex,
    page: &'a LayoutPage,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let i18n: &I18n = &app.ui_state.i18n;
    crate::kit::dialog_footer_with(
        tokens,
        vec![
            FooterAction {
                kind: FooterKind::Secondary,
                label: t!(i18n, signex_i18n::ids::DIALOG_ERC_LAYOUT_RESET).into(),
                on_press: Some(lm(LayoutRulesMsg::ResetToShipped)),
                icon: None,
            },
            FooterAction {
                kind: FooterKind::Cancel,
                label: t!(i18n, signex_i18n::ids::DIALOG_BUTTON_CANCEL).into(),
                on_press: Some(lm(LayoutRulesMsg::Cancelled)),
                icon: None,
            },
            FooterAction {
                kind: FooterKind::Apply,
                label: t!(i18n, signex_i18n::ids::DIALOG_BUTTON_APPLY).into(),
                on_press: page.is_changed().then(|| lm(LayoutRulesMsg::Applied)),
                icon: None,
            },
            FooterAction {
                kind: FooterKind::Primary,
                label: t!(i18n, signex_i18n::ids::DIALOG_ERC_RUN).into(),
                on_press: Some(lm(LayoutRulesMsg::RunRequested)),
                icon: Some(crate::icons::icon_log_play(
                    app.ui_state.effective_theme_id(),
                )),
            },
        ],
        None,
        None,
    )
}
