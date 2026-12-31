//! The two views of Length Matching (mockup row 107). The tab: a toolbar
//! with the All | Out of band control, Show as panel and the live status,
//! a New group row, then every group (`tab_grid`) with the picked group's
//! editor (name, Add net, Remove, Delete group) under it, the topology
//! legend, and the Delete group confirm while it is up. The panel: Open as
//! tab, the group filter, the same groups, each folding, with the routed
//! net's "routing" pill, and its footer. Both are pure functions of the
//! panel context.

use iced::widget::{Column, Space, column, container, mouse_area, pick_list, row, stack};
use iced::{Alignment, Element, Length, Padding, Widget as _};
use signex_i18n::{I18n, MessageId, UserText, ids, t};
use signex_types::coord::Unit;
use signex_widgets::compact_group::{
    CompactGroup, CompactGroupStyle, GroupHeader, Member, StatusPill, StatusTone,
};
use signex_widgets::doc_tab_shell::{DocTabShell, DocTabShellStyle, Footer, Toolbar};
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::segmented::segmented;
use signex_widgets::{Label, LengthFormat, PickListPlaceholder as _, button, text, text_input};
use uuid::Uuid;

use super::model::topology_message;
use super::{
    DeleteAsk, LengthField, LengthFilter, LengthGroupRow, LengthMatchingFacts, LengthMatchingMsg,
    LengthMemberRow, delete_confirm, msg, tab_grid, topology,
};
use crate::panels::paired::PairedHeader;
use crate::panels::{PanelContext, PanelMsg, empty_state_card, form_look};
use crate::styles::{Spacing, TypeScale, chrome_px, ti, tokens::resolve};
use signex_engine::pcb::length_match::MemberStatus;

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// Width of a typed length, in em of the body text.
const FIELD_EM: f32 = 6.0;
/// The tab's no-groups hint: widest 440 mockup px, with 48 above it.
pub(super) const EMPTY_MAX: f32 = chrome_px(440.0 * 11.0 / 12.0);
const EMPTY_TOP: f32 = chrome_px(48.0 * 11.0 / 12.0);

/// The tab's content, or its empty state without a board.
pub fn tab_view(ctx: &PanelContext) -> Element<'_, PanelMsg> {
    let Some(facts) = ctx.length_matching.as_ref() else {
        return empty_state_card(
            &ctx.tokens,
            t!(ctx.i18n, ids::LENGTH_MATCHING_NO_BOARD_TITLE),
            t!(ctx.i18n, ids::LENGTH_MATCHING_NO_BOARD),
            None,
        );
    };
    let mut body: Column<Element<'_, PanelMsg>> = column![]
        .spacing(SP.s)
        .padding([SP.s, SP.l])
        .width(Length::Fill);
    if !facts.read_only {
        body = body.push(new_group_row(ctx));
    }
    let ui = &ctx.length_matching_ui;
    let ours = ui.is_for(&facts.board);
    if facts.groups.is_empty() {
        body = body.push(note(ctx, ids::LENGTH_MATCHING_MEASURED));
        body = body.push(tab_empty(ctx));
    } else {
        let picked = ours && ui.current.is_some();
        // The hint's slot stays when it hides, so picking a group (typing
        // in its rule box does) keeps the grid's widgets and the focus.
        let hint = if !picked && !facts.read_only {
            container(note(ctx, ids::LENGTH_MATCHING_PICK_GROUP)).padding(Padding {
                bottom: SP.s,
                ..Padding::ZERO
            })
        } else {
            container(Space::new().boxed())
        };
        let shown = shown_groups(facts, tab_filter(ctx, facts));
        let grid = if shown.is_empty() {
            note(ctx, ids::LENGTH_MATCHING_NO_MATCH)
        } else {
            tab_grid::groups(ctx, facts, shown)
        };
        body = body.push(column![hint, grid].width(Length::Fill).boxed());
        body = body.push(topology::legend(ctx, facts));
    }
    let shell_style = DocTabShellStyle::from_tokens(&ctx.tokens, TS.body);
    // The body pads its own sides: the scroller adds only the bar's room.
    let shell = DocTabShell::new(
        crate::kit::pane_scroll::pane_scroll_room(&ctx.tokens, body.boxed()).boxed(),
        shell_style,
    )
    .toolbar(toolbar(ctx, facts))
    .footer(
        Footer::new(t!(ctx.i18n, ids::LENGTH_MATCHING_FOOTER))
            .note(t!(ctx.i18n, ids::LENGTH_MATCHING_FOOTER_NOTE)),
    )
    .view();
    // The same widgets in every state: iced rebuilds a widget whose kind
    // changes, which would drop the scroll offset and focus when a drag
    // starts or the confirm opens.
    let mut shell = mouse_area(shell);
    if ours && ui.dragging.is_some() {
        // A member let go outside every group ends the drag, and so does
        // the pointer leaving the tab (#3519): a release out there may be
        // taken by another widget, and the window's own release is only
        // sent for one nobody took.
        shell = shell
            .on_release(msg(LengthMatchingMsg::DragEnded))
            .on_exit(msg(LengthMatchingMsg::DragEnded));
    }
    let confirm: Element<'_, PanelMsg> = match delete_ask(ctx, facts) {
        Some((ask, group)) => delete_confirm::layer(ctx, ask, group),
        None => Space::new().boxed(),
    };
    stack![shell, confirm]
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}

/// The Delete group confirm up for this board, and its group.
fn delete_ask<'a>(
    ctx: &PanelContext,
    facts: &'a LengthMatchingFacts,
) -> Option<(DeleteAsk, &'a LengthGroupRow)> {
    let ui = &ctx.length_matching_ui;
    let ask = ui
        .deleting
        .filter(|_| ui.is_for(&facts.board) && !facts.read_only)?;
    facts.group(ask.group).map(|group| (ask, group))
}

/// Whether the tab paints its Delete group confirm: the read the Esc
/// ladder takes, so Esc cancels exactly the confirm on screen.
pub fn delete_confirm_shown(ctx: &PanelContext) -> bool {
    ctx.length_matching
        .as_ref()
        .is_some_and(|facts| delete_ask(ctx, facts).is_some())
}

/// The compact dock panel: without a board its empty state alone, else
/// Open as tab over the filter, the groups and the footer. Only the groups
/// scroll, in the panel's one scroller (the kit draws it as an own body),
/// and their bands and rules run the full width.
pub fn panel_view(ctx: &PanelContext) -> Element<'_, PanelMsg> {
    let Some(facts) = ctx.length_matching.as_ref() else {
        return container(empty(ctx))
            .padding(SP.m)
            .width(Length::Fill)
            .boxed();
    };
    let header = PairedHeader {
        title: ids::PANELS_PAIRED_LENGTH_MATCHING,
        open_tab: ids::PANELS_PAIRED_OPEN_AS_TAB,
        on_open_tab: msg(LengthMatchingMsg::TabOpened),
    }
    .view(&ctx.tokens, &ctx.i18n);
    if facts.groups.is_empty() {
        let card = container(empty(ctx)).padding(SP.m).width(Length::Fill);
        return column![header, card].width(Length::Fill).boxed();
    }
    let list = crate::kit::pane_scroll::pane_scroll_room(&ctx.tokens, panel_groups(ctx, facts));
    let filter = container(panel_filter(ctx, facts)).padding([SP.s, SP.m]);
    let footer = container(note(ctx, ids::LENGTH_MATCHING_PANEL_FOOTER))
        .padding([SP.xs, SP.m])
        .width(Length::Fill);
    column![header, filter, list, footer]
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}

/// The no-groups hint: a dashed card, as the mockup's `.hint`.
fn empty<'a>(ctx: &PanelContext) -> Element<'a, PanelMsg> {
    let lines = column![
        text(t!(ctx.i18n, ids::PANELS_LENGTH_MATCHING_EMPTY_TITLE))
            .size(TS.label)
            .color(ti(ctx.tokens.text)),
        text(t!(ctx.i18n, ids::PANELS_LENGTH_MATCHING_EMPTY_BODY))
            .size(TS.dense)
            .color(resolve(&ctx.tokens).ink3),
    ]
    .spacing(SP.xs);
    crate::kit::card::dashed(&ctx.tokens, lines.boxed())
}

/// The tab's no-groups hint: centred, at most [`EMPTY_MAX`] wide, with
/// [`EMPTY_TOP`] above it (mockup row 107, `.hint` max-width 440).
fn tab_empty<'a>(ctx: &PanelContext) -> Element<'a, PanelMsg> {
    // The iced fork's container has no max width; the tab is a document
    // tab, always wider than the hint, so a fixed width caps it the same.
    let card = container(empty(ctx)).width(Length::Fixed(EMPTY_MAX));
    container(card)
        .center_x(Length::Fill)
        .padding(Padding {
            top: EMPTY_TOP,
            ..Padding::ZERO
        })
        .boxed()
}

/// The All | Out of band control, Show as panel and the live status.
fn toolbar<'a>(ctx: &'a PanelContext, facts: &'a LengthMatchingFacts) -> Toolbar<'a, PanelMsg> {
    let summary = t!(
        ctx.i18n,
        ids::LENGTH_MATCHING_SUMMARY,
        "groups" => facts.groups.len(),
        "members" => facts.member_count()
    );
    // Out-of-band members and groups over their skew are the mockup's red
    // pill, members not measured a warning one; only with none of them,
    // all in band a caption.
    let (out, over_skew) = (facts.out_of_band(), facts.over_skew());
    let not_measured = facts.not_measured();
    let tone_pill = |tone, label| crate::kit::list_box::tone_pill(&ctx.tokens, tone, label);
    let err_pill = |label| tone_pill(crate::styles::PillTone::Err, label);
    let mut band = row![].spacing(SP.xs).align_y(Alignment::Center);
    if out > 0 {
        band = band.push(err_pill(t!(
            ctx.i18n,
            ids::LENGTH_MATCHING_OUT_COUNT,
            "count" => out
        )));
    }
    if over_skew > 0 {
        band = band.push(err_pill(t!(
            ctx.i18n,
            ids::LENGTH_MATCHING_OVER_SKEW_COUNT,
            "count" => over_skew
        )));
    }
    if not_measured > 0 {
        band = band.push(tone_pill(
            crate::styles::PillTone::Warn,
            t!(
                ctx.i18n,
                ids::LENGTH_MATCHING_NOT_MEASURED_COUNT,
                "count" => not_measured
            ),
        ));
    }
    if out == 0 && over_skew == 0 && not_measured == 0 {
        band = band.push(caption(
            ctx,
            t!(ctx.i18n, ids::LENGTH_MATCHING_ALL_IN_BAND).into(),
        ));
    }
    let options = LengthFilter::ALL.into_iter().filter_map(|value| {
        let id = value.message()?;
        Some((value, Label::from(t!(ctx.i18n, id))))
    });
    let style = resolve(&ctx.tokens).segmented(TS.dense);
    let filter = segmented(options, tab_filter(ctx, facts), style, |value| {
        msg(LengthMatchingMsg::FilterPicked(value))
    });
    Toolbar::new()
        .push(filter)
        .separator()
        .push(action(
            ctx,
            ids::LENGTH_MATCHING_SHOW_AS_PANEL,
            Some(msg(LengthMatchingMsg::PanelShown)),
        ))
        .push_end(
            row![caption(ctx, summary.into()), band]
                .spacing(SP.m)
                .align_y(Alignment::Center)
                .boxed(),
        )
}

/// One entry of a list: its value and what it reads.
#[derive(Debug, Clone, PartialEq)]
struct Choice<T> {
    value: T,
    label: String,
}

/// All groups, Out of band only, then each group by name.
fn panel_filter<'a>(ctx: &PanelContext, facts: &LengthMatchingFacts) -> Element<'a, PanelMsg> {
    let mut options: Vec<Choice<LengthFilter>> = LengthFilter::ALL
        .into_iter()
        .filter_map(|value| {
            let id = value.panel_message()?;
            Some(Choice {
                value,
                label: t!(ctx.i18n, id).into_string(),
            })
        })
        .collect();
    options.extend(facts.groups.iter().map(|g| Choice {
        value: LengthFilter::Group(g.uuid),
        label: g.name.clone(),
    }));
    let current = current_filter(ctx, facts);
    let picked = options.iter().find(|c| c.value == current).cloned();
    pick_list(picked, options, |c: &Choice<LengthFilter>| c.label.clone())
        .graphite()
        .text_size(TS.dense)
        .padding([SP.xs, SP.s])
        .width(Length::Fill)
        .on_select(|c: Choice<LengthFilter>| msg(LengthMatchingMsg::FilterPicked(c.value)))
        .boxed()
}

/// The filter of this board's view state; All for another board's, or a
/// group the board no longer has.
fn current_filter(ctx: &PanelContext, facts: &LengthMatchingFacts) -> LengthFilter {
    let ui = &ctx.length_matching_ui;
    match ui.filter {
        _ if !ui.is_for(&facts.board) => LengthFilter::All,
        LengthFilter::Group(uuid) if facts.group(uuid).is_none() => LengthFilter::All,
        filter => filter,
    }
}

/// The tab's filter: the panel's one-group pick has no segment in the
/// tab's All | Out of band control, so the tab reads it as All.
fn tab_filter(ctx: &PanelContext, facts: &LengthMatchingFacts) -> LengthFilter {
    match current_filter(ctx, facts) {
        LengthFilter::Group(_) => LengthFilter::All,
        filter => filter,
    }
}

/// The groups `filter` lets through.
fn shown_groups(facts: &LengthMatchingFacts, filter: LengthFilter) -> Vec<&LengthGroupRow> {
    facts.groups.iter().filter(|g| filter.shows(g)).collect()
}

/// The panel's groups, each folding.
fn panel_groups<'a>(
    ctx: &'a PanelContext,
    facts: &'a LengthMatchingFacts,
) -> Element<'a, PanelMsg> {
    let shown = shown_groups(facts, current_filter(ctx, facts));
    if shown.is_empty() {
        return note(ctx, ids::LENGTH_MATCHING_NO_MATCH);
    }
    let ui = &ctx.length_matching_ui;
    let ours = ui.is_for(&facts.board);
    let style = CompactGroupStyle::from_tokens(&ctx.tokens, TS.body);
    let format = LengthFormat::new(&ctx.i18n, Unit::Mm);
    let mut list: Column<Element<'a, PanelMsg>> = column![].width(Length::Fill);
    for group in shown {
        let is_open = !(ours && ui.closed.contains(&group.uuid));
        let is_current = ours && ui.current == Some(group.uuid);
        let selected = ui.selected.as_deref().filter(|_| is_current);
        let uuid = group.uuid;
        let on_select =
            move |net: String| msg(LengthMatchingMsg::MemberClicked { group: uuid, net });
        let members = group
            .members
            .iter()
            .map(|m| member(&ctx.i18n, facts, group, m, selected))
            .collect();
        let view = CompactGroup::new(
            uuid,
            header(&ctx.i18n, group),
            members,
            is_open,
            |g: Uuid| msg(LengthMatchingMsg::GroupToggled(g)),
            on_select,
        )
        .view(&format, style);
        list = list.push(view);
    }
    list.boxed()
}

/// A panel group's header: name, member count, band (none for a skew-only
/// group), spread, topology and rule, and the out-of-band or over-skew
/// pill.
fn header<'a>(i18n: &I18n, group: &LengthGroupRow) -> GroupHeader<'a> {
    let format = LengthFormat::new(i18n, Unit::Mm);
    let band = group.has_target().then(|| {
        t!(
            i18n,
            ids::LENGTH_MATCHING_BAND,
            "target" => format.number_rounded(group.target_mm, 2),
            "tolerance" => format.number_rounded(group.tolerance_mm, 2)
        )
    });
    let out = group.out_of_band();
    let status = if out > 0 {
        StatusPill {
            label: t!(i18n, ids::LENGTH_MATCHING_OUT_COUNT, "count" => out).into(),
            tone: StatusTone::Err,
        }
    } else if group.is_over_skew() {
        StatusPill {
            label: t!(i18n, ids::LENGTH_MATCHING_OVER_SKEW).into(),
            tone: StatusTone::Err,
        }
    } else if group.not_measured() > 0 {
        // The pill has no warning tone; a member not checked is not in band.
        StatusPill {
            label: t!(
                i18n,
                ids::LENGTH_MATCHING_NOT_MEASURED_COUNT,
                "count" => group.not_measured()
            )
            .into(),
            tone: StatusTone::Err,
        }
    } else {
        StatusPill {
            label: t!(i18n, ids::LENGTH_MATCHING_ALL_IN_BAND).into(),
            tone: StatusTone::Ok,
        }
    };
    let mut captions: Vec<Label<'a>> =
        vec![t!(i18n, ids::LENGTH_MATCHING_MEMBERS, "count" => group.members.len()).into()];
    captions.extend(band.map(Label::from));
    captions.push(spread_caption(i18n, group).into());
    if let Some(rule) = &group.skew_rule {
        captions.push(t!(i18n, ids::LENGTH_MATCHING_SKEW_FROM_RULE, "rule" => rule.clone()).into());
    }
    captions.push(t!(i18n, topology_message(group.topology)).into());
    captions.push(t!(i18n, ids::LENGTH_MATCHING_RULE, "rule" => group.rule.clone()).into());
    GroupHeader {
        name: UserText::new(group.name.clone()).into(),
        captions,
        status: Some(status),
    }
}

/// A panel group's spread (#4381 review): against the skew it is held to,
/// its own or a rule's (#4454), as the tab's pill reads it, else its
/// current spread.
fn spread_caption(i18n: &I18n, group: &LengthGroupRow) -> signex_i18n::Localized {
    let format = LengthFormat::new(i18n, Unit::Mm);
    match (&group.spread, group.applied_skew_mm, group.spread_mm) {
        (Some(spread), _, _) => t!(
            i18n, ids::LENGTH_MATCHING_SKEW,
            "spread" => format.number_rounded(spread.spread_mm, 3),
            "skew" => format.number_rounded(spread.skew_mm, 3)
        ),
        (None, Some(skew), _) => t!(
            i18n, ids::LENGTH_MATCHING_SKEW_UNMEASURED,
            "skew" => format.number_rounded(skew, 3)
        ),
        (None, None, Some(mm)) => t!(
            i18n, ids::LENGTH_MATCHING_SPREAD,
            "spread" => format.number_rounded(mm, 3)
        ),
        (None, None, None) => t!(i18n, ids::LENGTH_MATCHING_SPREAD_NONE),
    }
}

/// A panel member row: its net, the pair or the status that has no bar,
/// the "routing" pill while its net is routed, and the bar against the
/// band. A member with no length draws at zero.
fn member<'a>(
    i18n: &I18n,
    facts: &LengthMatchingFacts,
    group: &LengthGroupRow,
    row: &LengthMemberRow,
    selected: Option<&str>,
) -> Member<'a, String> {
    let status = match row.status {
        MemberStatus::Unrouted => Some(ids::LENGTH_MATCHING_STATUS_UNROUTED),
        MemberStatus::Missing => Some(ids::LENGTH_MATCHING_STATUS_MISSING),
        MemberStatus::Over => Some(ids::LENGTH_MATCHING_STATUS_OVER),
        MemberStatus::Short => Some(ids::LENGTH_MATCHING_STATUS_SHORT),
        MemberStatus::NotMeasured => Some(ids::LENGTH_MATCHING_STATUS_NOT_MEASURED),
        MemberStatus::InBand => None,
    };
    let caption: Option<Label<'a>> = match (status, &row.pair) {
        (Some(id), _) => Some(t!(i18n, id).into()),
        (None, Some(pair)) => {
            Some(t!(i18n, ids::LENGTH_MATCHING_PAIR, "pair" => pair.clone()).into())
        }
        (None, None) => None,
    };
    let tag = facts
        .is_routing(&row.net)
        .then(|| t!(i18n, ids::LENGTH_MATCHING_ROUTING).into());
    let (target, tolerance) = group.bar_axis_mm();
    Member {
        key: row.net.clone(),
        name: UserText::new(row.net.clone()).into(),
        caption,
        tag,
        length: row.length_mm.unwrap_or(0.0),
        target,
        tolerance,
        is_selected: selected == Some(row.net.as_str()),
    }
}

/// The New group row: name, target, tolerance, skew and Add Group. Add
/// Group takes a name with a target and a tolerance, or with a skew.
fn new_group_row<'a>(ctx: &'a PanelContext) -> Element<'a, PanelMsg> {
    let ui = &ctx.length_matching_ui;
    let typed = |field: LengthField| ui.drafts.get(&field).is_some_and(|t| !t.trim().is_empty());
    let filled = typed(LengthField::NewName)
        && ((typed(LengthField::NewTarget) && typed(LengthField::NewTolerance))
            || typed(LengthField::NewSkew));
    row![
        caption(ctx, t!(ctx.i18n, ids::LENGTH_MATCHING_NEW_GROUP).into()),
        field(
            ctx,
            ids::LENGTH_MATCHING_NAME,
            LengthField::NewName,
            String::new()
        ),
        field(
            ctx,
            ids::LENGTH_MATCHING_TARGET,
            LengthField::NewTarget,
            String::new()
        ),
        field(
            ctx,
            ids::LENGTH_MATCHING_TOLERANCE,
            LengthField::NewTolerance,
            String::new()
        ),
        field(
            ctx,
            ids::LENGTH_MATCHING_SKEW_FIELD,
            LengthField::NewSkew,
            String::new()
        ),
        crate::kit::button::small_labelled(
            t!(ctx.i18n, ids::LENGTH_MATCHING_ADD_GROUP).into(),
            crate::kit::button::primary(&ctx.tokens),
            filled.then(|| msg(LengthMatchingMsg::GroupAdded)),
        ),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center)
    .boxed()
}

/// The picked group's editor under its rows: its name, Add net, Remove
/// and Delete group. Target, tolerance and topology are typed in its
/// header's rule box.
pub(super) fn editor<'a>(
    ctx: &'a PanelContext,
    facts: &'a LengthMatchingFacts,
    group: &'a LengthGroupRow,
) -> Element<'a, PanelMsg> {
    let ui = &ctx.length_matching_ui;
    let uuid = group.uuid;
    let name = field(
        ctx,
        ids::LENGTH_MATCHING_NAME,
        LengthField::Name,
        group.name.clone(),
    );
    let outside: Vec<String> = facts
        .nets
        .iter()
        .filter(|net| !group.members.iter().any(|m| m.net == **net))
        .cloned()
        .collect();
    let add = pick_list(None::<String>, outside, |net: &String| net.clone())
        .graphite()
        .text_size(TS.dense)
        .padding([SP.xs, SP.s])
        .placeholder_label(t!(ctx.i18n, ids::LENGTH_MATCHING_ADD_NET))
        .on_select(move |net: String| msg(LengthMatchingMsg::NetAdded { group: uuid, net }));
    let remove = ui.selected.clone().map(|net| {
        let label = t!(ctx.i18n, ids::LENGTH_MATCHING_REMOVE_NET, "net" => net.clone());
        ghost(
            ctx,
            label.into(),
            Some(msg(LengthMatchingMsg::MemberRemoved { group: uuid, net })),
        )
    });
    let mut actions = row![name, add.boxed()]
        .spacing(SP.m)
        .align_y(Alignment::Center);
    if let Some(remove) = remove {
        actions = actions.push(remove);
    }
    actions = actions
        .push(Space::new().width(Length::Fill).boxed())
        .push(action(
            ctx,
            ids::LENGTH_MATCHING_DELETE_GROUP,
            Some(msg(LengthMatchingMsg::GroupDeleteAsked(uuid))),
        ));
    let title = t!(ctx.i18n, ids::LENGTH_MATCHING_EDIT, "group" => group.name.clone());
    container(
        column![caption(ctx, title.into()), actions]
            .spacing(SP.s)
            .width(Length::Fill),
    )
    .padding([SP.s, SP.m])
    .width(Length::Fill)
    .boxed()
}

/// A typed field with its label; Enter applies it.
fn field<'a>(
    ctx: &PanelContext,
    label: MessageId,
    which: LengthField,
    stored: String,
) -> Element<'a, PanelMsg> {
    let shown = ctx.length_matching_ui.shown(which, || stored);
    let input = text_input(UserText::new(String::new()), shown)
        .size(TS.dense)
        .padding(SP.xs)
        .style(form_look::text_input_style)
        .width(Length::Fixed(TS.body * FIELD_EM))
        .on_input(move |text| msg(LengthMatchingMsg::FieldTyped { field: which, text }))
        .on_submit(msg(LengthMatchingMsg::FieldSubmitted(which)));
    labelled(ctx, label, input.boxed())
}

fn labelled<'a>(
    ctx: &PanelContext,
    label: MessageId,
    value: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    let (ts, sp) = (ctx.text_scale.type_scale, ctx.text_scale.spacing);
    row![
        text(t!(ctx.i18n, label))
            .size(ts.dense)
            .color(resolve(&ctx.tokens).ink3),
        value,
    ]
    .spacing(sp.xs)
    .align_y(Alignment::Center)
    .boxed()
}

/// A ghost button labelled from the catalog; inert without a message.
fn action<'a>(
    ctx: &PanelContext,
    label: MessageId,
    on_press: Option<PanelMsg>,
) -> Element<'a, PanelMsg> {
    ghost(ctx, t!(ctx.i18n, label).into(), on_press)
}

fn ghost<'a>(
    ctx: &PanelContext,
    label: Label<'a>,
    on_press: Option<PanelMsg>,
) -> Element<'a, PanelMsg> {
    let (ts, sp) = (ctx.text_scale.type_scale, ctx.text_scale.spacing);
    button(text(label).size(ts.dense))
        .padding([sp.xs, sp.s])
        .style(form_look::ghost_button)
        .on_press_maybe(on_press)
        .boxed()
}

pub(super) fn caption<'a>(ctx: &PanelContext, label: Label<'a>) -> Element<'a, PanelMsg> {
    text(label)
        .size(ctx.text_scale.type_scale.dense)
        .color(ti(ctx.tokens.text))
        .boxed()
}

/// A muted line of the page.
fn note<'a>(ctx: &PanelContext, id: MessageId) -> Element<'a, PanelMsg> {
    text(t!(ctx.i18n, id))
        .size(ctx.text_scale.type_scale.dense)
        .color(resolve(&ctx.tokens).ink3)
        .boxed()
}
