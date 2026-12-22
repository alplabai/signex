//! Properties ▸ Lanes and nets of a timing diagram (#3522 W6, mockup #m231
//! states "Selected" and "Lanes and nets"): one row per named lane, its
//! net as `signex_net::link_lanes` decided it ("auto (SCK)", a bound net
//! with its pill, "2 matches · choose", "no net"), a net list to bind it by
//! hand, and under an ambiguous or a stale row a line saying why, the stale
//! one with Keep for <new name>. The rows are data the timing slice builds
//! (`app/timing/lanes_view.rs`); every press is a `TimingLaneMsg`.

use iced::overlay::Position;
use iced::widget::{Column, Row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{I18n, Localized, RenderTranslatable as _, Translatable, UserText, ids, t};
use signex_net::{LaneHow, LaneLink};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};
use uuid::Uuid;

use crate::app::timing::TimingLaneMsg;
use crate::kit::dropdown::{DropdownItem, DropdownMenu, dropdown_menu};
use crate::kit::section::{Section, section_in};
use crate::kit::{button, callout, field_row, list_box, tooltip};
use crate::styles::{DialogIcon, PillTone, Spacing, TextScale, TypeScale, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// One lane's row.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneRowView {
    pub link: LaneLink,
    /// The net the lane would take with no binding, for the list's first
    /// entry ("auto (SCK)", else "no net").
    pub auto_net: Option<String>,
    /// For an ambiguous lane, each net that matches and the sheet it is on.
    pub candidates: Vec<(String, Option<String>)>,
}

/// Lanes and nets of one diagram, as the section shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct TimingLanesView {
    pub diagram: Uuid,
    pub rows: Vec<LaneRowView>,
    /// The sheet's own net names, bus members aside.
    pub sheet_nets: Vec<String>,
    /// The sheet's buses: the label and its members.
    pub buses: Vec<(String, Vec<String>)>,
    /// The other user-named nets of the project.
    pub project_nets: Vec<String>,
    /// The lane whose net list is open.
    pub open: Option<u32>,
    /// The diagram can be edited: not locked, the sheet not read-only.
    pub editable: bool,
    /// How many sheets of the project are closed, so their nets unread.
    pub closed_sheets: usize,
}

impl TimingLanesView {
    /// The line under `row` when it is bound to a net no open sheet names
    /// while sheets of the project are closed (#3575 S4).
    pub fn not_checked(&self, row: &LaneRowView) -> Option<Translatable> {
        (row.link.unchecked).then(|| crate::app::timing::not_checked(self.closed_sheets))
    }
}

/// The section: header with the lane count, the rows, the caption. A press
/// on the header sends `on_toggle`; every row sends through `on`. The net
/// lists open at `scale`.
pub fn lanes_and_nets<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    scale: TextScale,
    i18n: &I18n,
    view: &'a TimingLanesView,
    collapsed: bool,
    on_toggle: M,
    on: impl Fn(TimingLaneMsg) -> M + Clone + 'a,
) -> Element<'a, M> {
    let count = t!(i18n, ids::TIMING_LANES_COUNT, "count" => view.rows.len());
    let mut body = Column::<Element<'a, M>>::new()
        .spacing(SP.xs)
        .width(Length::Fill);
    for row in &view.rows {
        body = body.push(lane_row(tokens, scale, i18n, view, row, on.clone()));
    }
    body = body.push(caption(tokens, t!(i18n, ids::TIMING_LANES_CAPTION)));
    if view.rows.iter().any(|r| r.link.stale_as.is_some()) {
        body = body.push(caption(tokens, t!(i18n, ids::TIMING_LANES_CAPTION_KEPT)));
    }
    let spec = Section {
        id: "",
        title: t!(i18n, ids::TIMING_LANES_SECTION).into(),
        collapsed,
        count: None,
        trailing: vec![caption(tokens, count)],
        body: body.boxed(),
    };
    section_in(tokens, i18n, on_toggle, spec, iced::Padding::ZERO)
}

fn caption<'a, M: 'a>(tokens: &ThemeTokens, line: Localized) -> Element<'a, M> {
    let ink = crate::styles::tokens::resolve(tokens).ink3;
    text(line).size(TS.caption).color(ink).boxed()
}

/// One lane: its name, its field and pill, and the note under it.
fn lane_row<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    scale: TextScale,
    i18n: &I18n,
    view: &'a TimingLanesView,
    row: &'a LaneRowView,
    on: impl Fn(TimingLaneMsg) -> M + Clone + 'a,
) -> Element<'a, M> {
    let link = &row.link;
    let name = text(UserText::new(link.name.clone()))
        .font(list_box::mono())
        .size(TS.body)
        .color(ti(tokens.text))
        .boxed();
    let mut control = Row::<Element<'a, M>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(field(tokens, scale, i18n, view, row, on.clone()));
    if let Some((tone, label)) = pill(i18n, link) {
        control = control.push(list_box::tone_pill(tokens, tone, label));
    }
    let line = field_row::property_row(name, control.boxed(), Alignment::Center, SP.m);
    let unchecked = (view.not_checked(row))
        .map(|said| callout::callout(tokens, DialogIcon::Info, said.localized(i18n)));
    let notes: Vec<Element<'a, M>> = (unchecked.into_iter())
        .chain(note(tokens, i18n, view, row, on))
        .collect();
    if notes.is_empty() {
        return line;
    }
    Column::with_children(std::iter::once(line).chain(notes))
        .spacing(SP.xs)
        .boxed()
}

/// What the field shows for `link`.
fn shown(i18n: &I18n, link: &LaneLink) -> Label<'static> {
    match (&link.how, &link.net) {
        (LaneHow::Bound, Some(net)) => UserText::new(net.clone()).into(),
        (LaneHow::Exact | LaneHow::CaseFolded, Some(net)) => {
            t!(i18n, ids::TIMING_LANES_AUTO, "net" => net.clone()).into()
        }
        (LaneHow::Ambiguous, _) => {
            t!(i18n, ids::TIMING_LANES_MATCHES, "count" => link.candidates.len()).into()
        }
        _ => t!(i18n, ids::TIMING_LANES_NONE).into(),
    }
}

/// The pill beside the field: bound, choose or stale.
fn pill(i18n: &I18n, link: &LaneLink) -> Option<(PillTone, Localized)> {
    match link.how {
        LaneHow::Bound if link.stale_as.is_some() => {
            Some((PillTone::Warn, t!(i18n, ids::TIMING_LANES_PILL_STALE)))
        }
        LaneHow::Bound => Some((PillTone::Neutral, t!(i18n, ids::TIMING_LANES_PILL_BOUND))),
        LaneHow::Ambiguous => Some((PillTone::Info, t!(i18n, ids::TIMING_LANES_PILL_CHOOSE))),
        _ => None,
    }
}

/// The field's hover line.
fn tip(i18n: &I18n, row: &LaneRowView) -> Localized {
    let link = &row.link;
    match (link.how, &link.stale_as) {
        (LaneHow::Bound, Some(bound)) => {
            t!(i18n, ids::TIMING_LANES_TIP_STALE, "bound" => bound.clone())
        }
        (LaneHow::Bound, None) if row.auto_net.is_none() => {
            t!(i18n, ids::TIMING_LANES_TIP_BOUND_UNNAMED, "lane" => link.name.clone())
        }
        (LaneHow::Bound, None) => t!(i18n, ids::TIMING_LANES_TIP_BOUND),
        (LaneHow::Exact, _) => t!(i18n, ids::TIMING_LANES_TIP_AUTO),
        (LaneHow::CaseFolded, _) => t!(i18n, ids::TIMING_LANES_TIP_CASE),
        (LaneHow::Ambiguous, _) => {
            t!(i18n, ids::TIMING_LANES_TIP_AMBIGUOUS, "count" => link.candidates.len())
        }
        (LaneHow::None, _) => t!(i18n, ids::TIMING_LANES_TIP_NONE, "lane" => link.name.clone()),
    }
}

/// The net field: a list to pick from, or the value alone when the diagram
/// cannot be edited.
fn field<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    scale: TextScale,
    i18n: &I18n,
    view: &'a TimingLanesView,
    row: &'a LaneRowView,
    on: impl Fn(TimingLaneMsg) -> M + Clone + 'a,
) -> Element<'a, M> {
    let (diagram, lane) = (view.diagram, row.link.lane);
    let face: Element<'a, M> = if view.editable {
        let menu = DropdownMenu {
            items: pick_items(i18n, view, row),
            shown: shown(i18n, &row.link),
            is_open: view.open == Some(lane),
            on_toggle: on(TimingLaneMsg::PickToggled { diagram, lane }),
            on_close: on(TimingLaneMsg::PickClosed),
        };
        let pick = on.clone();
        dropdown_menu(tokens, scale, menu, move |net| {
            pick(TimingLaneMsg::NetPicked { diagram, lane, net })
        })
    } else {
        text(shown(i18n, &row.link))
            .size(TS.body)
            .color(ti(tokens.text))
            .boxed()
    };
    let face = iced::widget::container(face).width(Length::Fill).boxed();
    tooltip::tooltip(face, tip(i18n, row), tokens, Position::Top)
}

/// The list: the case-fold matches first, then auto or no net, the sheet's
/// nets, each bus's members and the project's other nets.
fn pick_items<'a>(
    i18n: &I18n,
    view: &'a TimingLanesView,
    row: &'a LaneRowView,
) -> Vec<DropdownItem<'a, Option<String>>> {
    let entry = |net: &String| DropdownItem::entry(Some(net.clone()), UserText::new(net.clone()));
    let head = |line: Localized| DropdownItem::Heading(line.into());
    let mut items = Vec::new();
    if !row.candidates.is_empty() {
        items.push(head(t!(i18n, ids::TIMING_LANES_HEAD_CASE)));
        items.extend(row.candidates.iter().map(|(net, _)| entry(net)));
    }
    let auto: Label<'a> = match &row.auto_net {
        Some(net) => t!(i18n, ids::TIMING_LANES_AUTO, "net" => net.clone()).into(),
        None => t!(i18n, ids::TIMING_LANES_NONE).into(),
    };
    items.push(DropdownItem::entry(None, auto));
    if !view.sheet_nets.is_empty() {
        items.push(head(t!(i18n, ids::TIMING_LANES_HEAD_SHEET)));
        items.extend(view.sheet_nets.iter().map(entry));
    }
    for (bus, members) in &view.buses {
        items.push(head(
            t!(i18n, ids::TIMING_LANES_HEAD_BUS, "bus" => bus.clone()),
        ));
        items.extend(members.iter().map(entry));
    }
    if !view.project_nets.is_empty() {
        items.push(head(t!(i18n, ids::TIMING_LANES_HEAD_PROJECT)));
        items.extend(view.project_nets.iter().map(entry));
    }
    items
}

/// The line under an ambiguous row (which nets match) or a stale one (what
/// it was bound as, with Keep for <new name>).
fn note<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    i18n: &I18n,
    view: &'a TimingLanesView,
    row: &'a LaneRowView,
    on: impl Fn(TimingLaneMsg) -> M + 'a,
) -> Option<Element<'a, M>> {
    let link = &row.link;
    if link.how == LaneHow::Ambiguous {
        let nets = listed(i18n, &row.candidates);
        let line = t!(i18n, ids::TIMING_LANES_AMBIGUOUS_NOTE,
            "nets" => nets, "count" => row.candidates.len());
        return Some(callout::callout(tokens, DialogIcon::Info, line));
    }
    let bound = link.stale_as.as_ref()?;
    let line = t!(i18n, ids::TIMING_LANES_STALE_NOTE,
        "number" => link.lane as usize + 1,
        "bound" => bound.clone(),
        "name" => link.name.clone(),
        "net" => link.net.clone().unwrap_or_default());
    let keep = t!(i18n, ids::TIMING_LANES_KEEP, "name" => link.name.clone());
    let press = view.editable.then(|| {
        on(TimingLaneMsg::NameKept {
            diagram: view.diagram,
            lane: link.lane,
        })
    });
    let action = button::small_labelled(keep.into(), button::small(tokens), press);
    Some(
        Column::new()
            .spacing(SP.xs)
            .push(callout::callout(tokens, DialogIcon::Warn, line))
            .push(action)
            .boxed(),
    )
}

/// "HOLD_N (flash) and Hold_N (io)": each net with its sheet.
fn listed(i18n: &I18n, candidates: &[(String, Option<String>)]) -> String {
    let named: Vec<String> = candidates
        .iter()
        .map(|(net, sheet)| match sheet {
            Some(sheet) => i18n.message_plain(
                ids::TIMING_LANES_NET_ON_SHEET,
                &[
                    ("net", signex_i18n::Arg::from(net.clone())),
                    ("sheet", signex_i18n::Arg::from(sheet.clone())),
                ],
            ),
            None => net.clone(),
        })
        .collect();
    match named.as_slice() {
        [first, second] => i18n.message_plain(
            ids::TIMING_LANES_PAIR,
            &[
                ("first", signex_i18n::Arg::from(first.clone())),
                ("second", signex_i18n::Arg::from(second.clone())),
            ],
        ),
        _ => named.join(", "),
    }
}

#[cfg(test)]
mod tests {
    use signex_net::{NetNames, link_lanes};
    use signex_types::schematic::LaneBinding;
    use signex_types::theme::{ThemeId, theme_tokens};

    use super::*;

    const SCALE: TextScale = TextScale::DEFAULT;

    /// `text` without the isolation marks around its arguments.
    fn plain(text: &str) -> String {
        text.replace(['\u{2068}', '\u{2069}'], "")
    }

    /// The mockup's rows: SCK auto, DATA3 bound to D3, hold_n with two
    /// matches, DQ2 stale.
    fn view() -> TimingLanesView {
        let nets = NetNames::new(
            ["SCK", "D3", "D2"].map(String::from),
            ["HOLD_N", "Hold_N"].map(String::from),
        );
        let binding = |lane, lane_name: &str, net: &str| LaneBinding {
            lane,
            lane_name: lane_name.into(),
            net: net.into(),
            unknown: Default::default(),
        };
        let lanes = [(0, "SCK"), (1, "DATA3"), (2, "hold_n"), (3, "DQ2")];
        let bound = [binding(1, "DATA3", "D3"), binding(3, "DATA2", "D2")];
        let rows = link_lanes(&lanes, &bound, &nets)
            .into_iter()
            .map(|link| LaneRowView {
                auto_net: (link.lane == 0).then(|| "SCK".to_string()),
                candidates: link.candidates.iter().map(|n| (n.clone(), None)).collect(),
                link,
            })
            .collect();
        TimingLanesView {
            diagram: Uuid::from_u128(7),
            rows,
            sheet_nets: vec!["SCK".into()],
            buses: vec![("D[0..3]".into(), vec!["D2".into(), "D3".into()])],
            project_nets: vec!["HOLD_N".into(), "Hold_N".into()],
            open: Some(2),
            editable: true,
            closed_sheets: 0,
        }
    }

    #[test]
    fn each_row_shows_its_net_and_its_pill_as_the_mockup() {
        let i18n = I18n::en_us();
        let view = view();
        let shown: Vec<String> = (view.rows.iter())
            .map(|r| plain(shown(&i18n, &r.link).as_str()))
            .collect();
        assert_eq!(shown, ["auto (SCK)", "D3", "2 matches", "D2"]);
        let pills: Vec<Option<PillTone>> = (view.rows.iter())
            .map(|r| pill(&i18n, &r.link).map(|(tone, _)| tone))
            .collect();
        let expected = [
            None,
            Some(PillTone::Neutral),
            Some(PillTone::Info),
            Some(PillTone::Warn),
        ];
        assert_eq!(pills, expected);
    }

    #[test]
    fn an_ambiguous_list_puts_its_matches_first() {
        let i18n = I18n::en_us();
        let view = view();
        let items = pick_items(&i18n, &view, &view.rows[2]);
        let words: Vec<String> = items
            .iter()
            .map(|item| match item {
                DropdownItem::Heading(head) => format!("# {}", plain(head.as_str())),
                DropdownItem::Entry { label, .. } => plain(label.as_str()),
            })
            .collect();
        let expected = [
            "# Match ignoring case",
            "HOLD_N",
            "Hold_N",
            "no net",
            "# Nets on this sheet",
            "SCK",
            "# Bus D[0..3]",
            "D2",
            "D3",
            "# Nets of the project",
            "HOLD_N",
            "Hold_N",
        ];
        assert_eq!(words, expected);
        assert_eq!(items[3].pickable(), Some(&None), "no net unbinds");
    }

    #[test]
    fn the_stale_note_names_both_names_and_the_two_matches() {
        let i18n = I18n::en_us();
        let stale = &view().rows[3].link;
        let line = t!(i18n, ids::TIMING_LANES_STALE_NOTE,
            "number" => 4usize,
            "bound" => "DATA2".to_string(),
            "name" => "DQ2".to_string(),
            "net" => "D2".to_string());
        let line = plain(&line.into_string());
        let named = line.starts_with("Bound when lane 4 was named DATA2");
        assert!(named, "{line}");
        assert_eq!(stale.stale_as.as_deref(), Some("DATA2"));
        let candidates = [
            ("HOLD_N".to_string(), Some("flash".to_string())),
            ("Hold_N".to_string(), Some("io".to_string())),
        ];
        assert_eq!(listed(&i18n, &candidates), "HOLD_N (flash) and Hold_N (io)");
    }

    #[test]
    fn the_section_builds_editable_and_read_only() {
        let i18n = I18n::en_us();
        let tokens = theme_tokens(ThemeId::GraphiteLight);
        let close = TimingLaneMsg::PickClosed;
        let editable = view();
        let read_only = TimingLanesView {
            editable: false,
            ..view()
        };
        let _open: Element<'_, TimingLaneMsg> = lanes_and_nets(
            &tokens,
            SCALE,
            &i18n,
            &editable,
            false,
            close.clone(),
            |m| m,
        );
        let _read_only: Element<'_, TimingLaneMsg> =
            lanes_and_nets(&tokens, SCALE, &i18n, &read_only, true, close, |m| m);
    }
}
