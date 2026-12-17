//! The Modules dock panel (#3666, mockup row m234): Find, the list of the
//! project's modules (core ★, member count) with their member rows while
//! unfolded, the parts in no module, and the picked module's actions at the
//! foot: Rename…, Set Core from Selection, Add Selected Parts, Remove
//! Selected Parts, Select Members, Delete Module. A pure view over
//! `ModulesPanelView`; every action is one undo step (`app/schematic_layout`).

use iced::widget::{Column, Row, column, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_widgets::{button, text};

use super::{PanelContext, PanelMsg, empty_state_card};
use crate::app::schematic_layout::{
    LayoutRulesMsg, ModuleRow, ModulesMsg, PanelLayoutMsg, RowMenuTarget,
};
use crate::kit::{GlyphButtonKind, glyph_button};
use crate::styles::{Spacing, TypeScale, tokens::resolve};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

fn mm(msg: ModulesMsg) -> PanelMsg {
    PanelMsg::Layout(PanelLayoutMsg::Modules(msg))
}

/// The panel.
pub fn view(ctx: &PanelContext) -> Element<'_, PanelMsg> {
    let v = &ctx.modules;
    let tokens = &ctx.tokens;
    if !v.has_project {
        return empty_state_card(
            tokens,
            t!(ctx.i18n, ids::PANELS_MODULES_EMPTY_TITLE),
            t!(ctx.i18n, ids::PANELS_MODULES_EMPTY_BODY),
            None,
        );
    }
    let find = crate::kit::search_field(
        tokens,
        t!(ctx.i18n, ids::PANELS_MODULES_FIND),
        v.find.as_str(),
        |s| mm(ModulesMsg::FindEdited(s)),
        None,
    );
    let mut col: Column<Element<'_, PanelMsg>> = Column::new().width(Length::Fill);
    col = col.push(container(find).padding(SP.m).width(Length::Fill).boxed());
    col = col.push(crate::kit::divider::horizontal(tokens));
    col = col.push(crate::panels::panel_scrollable(list(ctx)).boxed());
    if let Some(picked) = v.rows.iter().find(|row| row.picked) {
        col = col.push(crate::kit::divider::horizontal(tokens));
        col = col.push(foot(ctx, picked));
    }
    // F2 renames the picked module while the pointer is over the panel.
    iced::widget::mouse_area(col.height(Length::Fill).boxed())
        .on_enter(mm(ModulesMsg::PointerMoved(true)))
        .on_exit(mm(ModulesMsg::PointerMoved(false)))
        .boxed()
}

/// The modules, each with its members while unfolded, then the count of
/// parts in no module.
fn list(ctx: &PanelContext) -> Element<'_, PanelMsg> {
    let v = &ctx.modules;
    let r = resolve(&ctx.tokens);
    let muted = |words: signex_i18n::Localized| {
        container(text(words).size(TS.body).color(r.ink3))
            .padding([SP.s, SP.m])
            .boxed()
    };
    let mut col: Column<Element<'_, PanelMsg>> = Column::new().width(Length::Fill);
    if v.unreadable {
        col = col.push(muted(t!(ctx.i18n, ids::PANELS_MODULES_UNREADABLE)));
    }
    if v.rows.is_empty() {
        col = col.push(muted(t!(ctx.i18n, ids::PANELS_MODULES_NONE)));
    }
    for module in &v.rows {
        col = col.push(module_row(ctx, module));
        if module.expanded {
            col = col.push(members(ctx, module));
        }
    }
    col = col.push(muted(t!(
        ctx.i18n,
        ids::PANELS_MODULES_UNASSIGNED,
        "count" => v.unassigned
    )));
    col.boxed()
}

/// One module: chevron, title (the field while renamed), core and count.
fn module_row<'a>(ctx: &'a PanelContext, module: &'a ModuleRow) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let r = resolve(tokens);
    let renaming = ctx
        .modules
        .rename
        .as_ref()
        .filter(|(id, _)| *id == module.id);
    let chevron = button(signex_widgets::chevron::chevron(
        module.expanded,
        TS.body,
        r.ink3,
    ))
    .padding(iced::Padding::ZERO)
    .on_press(mm(ModulesMsg::ModuleToggled(module.id.clone())))
    .style(crate::kit::button::bare);
    let title: Element<'a, PanelMsg> = match renaming {
        Some((_, typed)) => crate::kit::unit_field(
            tokens,
            typed.clone(),
            UserText::new(String::new()),
            typed.trim().is_empty(),
            |s| mm(ModulesMsg::RenameEdited(s)),
            mm(ModulesMsg::RenameCommitted),
        ),
        None => text(UserText::new(module.title.clone()))
            .size(TS.body)
            .boxed(),
    };
    let core = match &module.core {
        Some(part) => t!(ctx.i18n, ids::PANELS_MODULES_CORE, "part" => part.as_str()),
        None => t!(ctx.i18n, ids::PANELS_MODULES_NO_CORE),
    };
    let count = t!(ctx.i18n, ids::PANELS_MODULES_PARTS, "count" => module.members.len());
    let detail = text(t!(
        ctx.i18n,
        ids::PANELS_MODULES_DETAIL,
        "core" => core.into_string(),
        "count" => count.into_string()
    ))
    .size(TS.caption)
    .color(r.ink3);
    let face: Row<Element<'a, PanelMsg>> = row![
        chevron,
        column![title, detail].spacing(SP.xs).width(Length::Fill),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    let picked = mm(ModulesMsg::ModulePicked(module.id.clone()));
    // The area sits inside the button and takes the press first, so it
    // sends the press itself (as the kit table's rows do).
    let face: Element<'a, PanelMsg> = if renaming.is_some() {
        face.boxed()
    } else {
        iced::widget::mouse_area(face.boxed())
            .on_press(picked.clone())
            .on_double_click(mm(ModulesMsg::RenameStarted(module.id.clone())))
            .boxed()
    };
    let line = button(face)
        .width(Length::Fill)
        .padding([SP.s, SP.m])
        .on_press(picked)
        .style(crate::kit::button::list_row(tokens, module.picked));
    // The module's right-click menu: the foot's actions (`row_menu`).
    let target = RowMenuTarget::Module(module.id.clone());
    iced::widget::mouse_area(line.boxed())
        .on_right_press(row_menu(target))
        .boxed()
}

/// The message that opens the slice's right-click menu on `target`.
pub(crate) fn row_menu(target: RowMenuTarget) -> PanelMsg {
    PanelMsg::Layout(PanelLayoutMsg::RuleOpened(LayoutRulesMsg::RowMenuOpened(
        target,
    )))
}

/// A module's members: ★ on the core; Make Core on the others.
fn members<'a>(ctx: &'a PanelContext, module: &'a ModuleRow) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let mut col: Column<Element<'a, PanelMsg>> = Column::new().spacing(SP.xs);
    for part in &module.members {
        let is_core = module.core.as_deref() == Some(part.as_str());
        let name: signex_widgets::Label<'a> = if is_core {
            t!(ctx.i18n, ids::PANELS_MODULES_CORE_MEMBER, "part" => part.as_str()).into()
        } else {
            UserText::new(part.clone()).into()
        };
        let mut line: Row<Element<'a, PanelMsg>> =
            Row::new().spacing(SP.s).align_y(Alignment::Center).push(
                container(text(name).size(TS.body))
                    .width(Length::Fill)
                    .boxed(),
            );
        if !is_core {
            line = line.push(glyph_button(
                tokens,
                GlyphButtonKind::Link,
                None,
                t!(ctx.i18n, ids::PANELS_MODULES_MAKE_CORE),
                Some(mm(ModulesMsg::MemberMadeCore {
                    module: module.id.clone(),
                    part: part.clone(),
                })),
            ));
        }
        col = col.push(line.boxed());
    }
    container(col)
        .padding(crate::kit::inset::xy(SP.xl, SP.xs))
        .width(Length::Fill)
        .boxed()
}

/// The picked module's actions.
fn foot<'a>(ctx: &'a PanelContext, module: &'a ModuleRow) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let action = |id, msg: ModulesMsg| {
        glyph_button(
            tokens,
            GlyphButtonKind::Small,
            None,
            t!(ctx.i18n, id),
            Some(mm(msg)),
        )
    };
    let id = || module.id.clone();
    let actions: Row<Element<'a, PanelMsg>> = row![
        action(ids::PANELS_MODULES_RENAME, ModulesMsg::RenameStarted(id())),
        action(
            ids::PANELS_MODULES_SET_CORE,
            ModulesMsg::CoreFromSelectionRequested(id())
        ),
        action(
            ids::PANELS_MODULES_ADD_SELECTED,
            ModulesMsg::SelectedAddedTo(id())
        ),
        action(
            ids::PANELS_MODULES_REMOVE_SELECTED,
            ModulesMsg::SelectedRemovedFrom(id())
        ),
        action(
            ids::PANELS_MODULES_SELECT_MEMBERS,
            ModulesMsg::MembersSelected(id())
        ),
        action(
            ids::PANELS_MODULES_DELETE,
            ModulesMsg::DeleteRequested(id())
        ),
    ]
    .spacing(SP.xs);
    container(actions.wrap().vertical_spacing(SP.xs))
        .padding(SP.m)
        .width(Length::Fill)
        .boxed()
}
