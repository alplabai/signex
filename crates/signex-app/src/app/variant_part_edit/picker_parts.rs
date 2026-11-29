//! The parts of the Alternate part picker (mockup row 208): the Base part
//! card, a candidate row, a status pill and the compare strip. Pure views.

use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Column, Row, Space, column, container, row};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_i18n::{I18n, Localized, MessageId, UserText, ids, t};
use signex_library::{AlternateStatus, AlternateSupply, LifecycleState};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, button, text};

use super::VariantPartEditMsg;
use super::candidates::{
    Candidate, CandidateStatus, PinCompare, alternate_values, compare_pins, same_footprint,
};
use super::state::EditedPart;
use super::wiring::{PinProblem, pin_problem};
use crate::app::Message;
use crate::library::alternate_supply_words::{SupplyValue, lifecycle_words, source_line};
use crate::library::picker::mono;
use crate::styles::tokens::resolve;
use crate::styles::{PillTone, Radii, Spacing, TypeScale, medium_font, pill, pill_colors, ti};

pub(super) const TS: TypeScale = TypeScale::DEFAULT;
pub(super) const SP: Spacing = Spacing::DEFAULT;

/// The candidate columns (mockup row 208): MPN and Manufacturer share what
/// is left 6:5; Value, Footprint, Stock and Lifecycle are fixed, in
/// `body`-size characters. The header and every row use the same widths
/// and the same `SP.m` gap, so a caption sits over its column.
const SHARED_PORTIONS: [u16; 2] = [6, 5];
const FIXED_EMS: [f32; 4] = [8.5, 7.5, 5.5, 8.0];
/// The Stock column, which reads right-aligned (mockup row 208).
const STOCK: usize = 4;

/// The width of candidate column `at`.
fn column_width(at: usize) -> Length {
    match at {
        0 | 1 => Length::FillPortion(SHARED_PORTIONS[at]),
        _ => Length::Fixed(TS.body * FIXED_EMS[at - 2]),
    }
}

/// A row height, in `body`-size characters.
const ROW_EMS: f32 = 2.2;

/// A word in the catalog's text, sized for the picker.
fn words<'a>(label: Localized, size: f32, ink: Color) -> Element<'a, Message> {
    text(label)
        .size(size)
        .color(ink)
        .wrapping(Wrapping::None)
        .boxed()
}

/// User data (a part number, a value) in the mono face.
fn data<'a>(value: &str, ink: Color) -> Element<'a, Message> {
    text(UserText::new(value.to_string()))
        .size(TS.body)
        .font(mono())
        .color(ink)
        .wrapping(Wrapping::None)
        .boxed()
}

/// `content` with `tip` in the shared tooltip card above it.
pub(super) fn with_tip<'a>(
    content: Element<'a, Message>,
    tip: impl Into<Label<'a>>,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let tip = container(text(tip).size(TS.caption).color(ti(tokens.text)))
        .padding([SP.xs, SP.s])
        .style(crate::styles::context_menu(tokens));
    signex_widgets::tooltip(content, tip, iced::widget::tooltip::Position::Top)
        .gap(SP.xs)
        .boxed()
}

/// A small status pill.
pub(super) fn status_pill<'a>(
    label: Localized,
    tone: PillTone,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let label = text(label)
        .size(TS.caption)
        .font(medium_font())
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End);
    container(label)
        .padding([0.0, SP.s])
        .style(pill(tokens, tone))
        .boxed()
}

/// What the library says of a candidate, and its tone.
pub(super) fn status_words(status: CandidateStatus) -> (MessageId, PillTone) {
    match status {
        CandidateStatus::Alternate(AlternateStatus::Approved | AlternateStatus::Primary) => {
            (ids::VARIANT_EDIT_STATUS_APPROVED, PillTone::Ok)
        }
        CandidateStatus::Alternate(AlternateStatus::Conditional) => {
            (ids::VARIANT_EDIT_STATUS_CONDITIONAL, PillTone::Warn)
        }
        CandidateStatus::Alternate(AlternateStatus::Disqualified) => {
            (ids::VARIANT_EDIT_STATUS_DISQUALIFIED, PillTone::Err)
        }
        CandidateStatus::Lifecycle(LifecycleState::Released) => {
            (ids::LIBRARY_LIFECYCLE_RELEASED, PillTone::Ok)
        }
        CandidateStatus::Lifecycle(LifecycleState::Draft) => {
            (ids::LIBRARY_LIFECYCLE_DRAFT, PillTone::Neutral)
        }
        CandidateStatus::Lifecycle(LifecycleState::InReview) => {
            (ids::LIBRARY_LIFECYCLE_IN_REVIEW, PillTone::Neutral)
        }
        CandidateStatus::Lifecycle(LifecycleState::Deprecated) => {
            (ids::LIBRARY_LIFECYCLE_DEPRECATED, PillTone::Warn)
        }
        CandidateStatus::Lifecycle(LifecycleState::Obsolete) => {
            (ids::LIBRARY_LIFECYCLE_OBSOLETE, PillTone::Err)
        }
        _ => (ids::LIBRARY_LIFECYCLE_UNKNOWN, PillTone::Neutral),
    }
}

/// The Base part on top: the designator, its facts, and whether the edited
/// variant fits it (`fitted`).
pub(super) fn base_card<'a>(
    part: &EditedPart,
    fitted: bool,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let r = resolve(tokens);
    let ink = ti(tokens.text);
    let fact = |label: MessageId, value: &str| -> Element<'a, Message> {
        row![words(t!(i18n, label), TS.caption, r.ink3), data(value, ink)]
            .spacing(SP.xs)
            .align_y(Alignment::Center)
            .boxed()
    };
    let base = &part.base;
    let pins = base.pins.len().to_string();
    let facts = row![
        fact(ids::VARIANT_EDIT_FACT_MPN, &base.mpn),
        fact(ids::VARIANT_EDIT_FACT_MANUFACTURER, &base.manufacturer),
        fact(ids::VARIANT_EDIT_FACT_VALUE, &base.value),
        fact(ids::VARIANT_EDIT_FACT_FOOTPRINT, &base.footprint),
        fact(ids::VARIANT_EDIT_FACT_PINS, &pins),
    ]
    .spacing(SP.l)
    .wrap();
    let who = column![
        text(UserText::new(part.this_part.designator.clone()))
            .size(TS.heading)
            .font(mono())
            .color(ink),
        words(t!(i18n, ids::VARIANT_EDIT_BASE_PART), TS.caption, r.ink4),
    ]
    .spacing(SP.xs / 2.0);
    let (fit, tone) = if fitted {
        (ids::VARIANT_EDIT_FITTED_IN, PillTone::Neutral)
    } else {
        (ids::VARIANT_EDIT_NOT_FITTED_IN, PillTone::Warn)
    };
    let fit = status_pill(
        t!(i18n, fit, "variant" => part.variant.as_str()),
        tone,
        tokens,
    );
    let fill = r.sunken;
    container(
        row![who, facts, fit]
            .spacing(SP.l)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([SP.s, SP.m])
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

/// The column captions over the candidate rows.
pub(super) fn head_row<'a>(i18n: &I18n, tokens: &ThemeTokens) -> Element<'a, Message> {
    let ink = resolve(tokens).ink3;
    let heads = [
        ids::VARIANT_EDIT_FACT_MPN,
        ids::VARIANT_EDIT_FACT_MANUFACTURER,
        ids::VARIANT_EDIT_FACT_VALUE,
        ids::VARIANT_EDIT_FACT_FOOTPRINT,
        ids::VARIANT_EDIT_FACT_STOCK,
        ids::VARIANT_EDIT_FACT_LIFECYCLE,
    ];
    let mut line = table_line();
    for (at, head) in heads.into_iter().enumerate() {
        let caption = one_line(text(t!(i18n, head)).size(TS.caption).color(ink), at);
        line = line.push(cell(caption.boxed(), at));
    }
    container(line)
        .padding([SP.xs, SP.m])
        .width(Length::Fill)
        .boxed()
}

/// A row of candidate cells, the columns `SP.m` apart.
fn table_line<'a>() -> Row<Element<'a, Message>> {
    Row::new()
        .spacing(SP.m)
        .width(Length::Fill)
        .align_y(Alignment::Center)
}

/// Column `at` holding `face`; nothing draws past its edge.
fn cell<'a>(face: Element<'a, Message>, at: usize) -> Element<'a, Message> {
    container(face).width(column_width(at)).clip(true).boxed()
}

/// `face` on one line filling column `at`, cut with an ellipsis at its edge;
/// Stock reads right-aligned.
fn one_line<'a>(face: iced::widget::Text<'a>, at: usize) -> iced::widget::Text<'a> {
    let face = face
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End)
        .width(Length::Fill);
    if at == STOCK {
        face.align_x(iced::alignment::Horizontal::Right)
    } else {
        face
    }
}

/// User data in column `at`, cut with an ellipsis, the whole of it in a
/// tooltip (mockup row 208), in the mono face when `is_mono`.
fn cut<'a>(
    value: &str,
    is_mono: bool,
    ink: Color,
    at: usize,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let mut face = text(UserText::new(value.to_string()))
        .size(TS.body)
        .color(ink);
    if is_mono {
        face = face.font(mono());
    }
    let face = one_line(face, at).boxed();
    if value.is_empty() {
        return face;
    }
    with_tip(face, UserText::new(value.to_string()), tokens)
}

/// A group heading in the list.
pub(super) fn group_head<'a>(label: Localized, tokens: &ThemeTokens) -> Element<'a, Message> {
    container(words(label, TS.caption, resolve(tokens).ink3))
        .padding([SP.s, SP.m])
        .width(Length::Fill)
        .boxed()
}

/// One candidate row; a click picks it. `at` is its index in
/// `Candidates::all`; `used_in` names a variant that already uses it.
#[expect(
    clippy::too_many_arguments,
    reason = "the candidate, its place, the part it would replace and the look are separate inputs of one row"
)]
pub(super) fn candidate_row<'a>(
    candidate: &Candidate,
    at: usize,
    is_picked: bool,
    base_footprint: &str,
    used_in: Option<&str>,
    part: &str,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    // The picked candidate is on the `selected` fill: its text takes the
    // ink, and the footprint warning stays a warning where it reads at 4.5:1.
    let r = crate::styles::tokens::resolve(tokens);
    let (ink, warn) = if is_picked {
        (
            r.selected_ink,
            crate::styles::tokens::status_on_selected(
                ti(tokens.warning),
                tokens,
                crate::styles::tokens::MIN_TEXT_CONTRAST,
            ),
        )
    } else {
        (ti(tokens.text), ti(tokens.warning))
    };
    let mut mpn: Row<Element<'a, Message>> = row![cut(&candidate.mpn, true, ink, 0, tokens)]
        .spacing(SP.xs)
        .align_y(Alignment::Center);
    // A library alternate's lifecycle column is its maker's lifecycle
    // (#3046), so an approval short of Approved moves beside its MPN.
    if candidate.supply.is_some()
        && matches!(
            candidate.status,
            CandidateStatus::Alternate(
                AlternateStatus::Conditional | AlternateStatus::Disqualified
            )
        )
    {
        let (approval, tone) = status_words(candidate.status);
        mpn = mpn.push(status_pill(t!(i18n, approval), tone, tokens));
    }
    if let Some(variant) = used_in {
        let tip = t!(i18n, ids::VARIANT_EDIT_USED_IN_TIP, "variant" => variant, "part" => part);
        let used = status_pill(
            t!(i18n, ids::VARIANT_EDIT_USED_IN, "variant" => variant),
            PillTone::Info,
            tokens,
        );
        mpn = mpn.push(with_tip(used, tip, tokens));
    }
    let footprint_ink =
        if candidate.footprint.is_empty() || same_footprint(&candidate.footprint, base_footprint) {
            ink
        } else {
            warn
        };
    let (stock, stock_text): (iced::widget::Text<'a>, Label<'a>) = match candidate.stock {
        Some(stock) => {
            let stock = UserText::new(stock.to_string());
            let face = text(stock.clone()).size(TS.body).font(mono());
            (face, stock.into())
        }
        None => {
            let unknown = t!(i18n, ids::VARIANT_EDIT_STOCK_UNKNOWN);
            (text(unknown.clone()).size(TS.body), unknown.into())
        }
    };
    let stock = one_line(stock.color(ink), STOCK).boxed();
    // A library alternate's stock and lifecycle tooltips say where the
    // value comes from; any other cell's tooltip is its whole text.
    let (stock, lifecycle) = match &candidate.supply {
        Some(supply) => {
            let (label, tone) = lifecycle_words(supply.lifecycle());
            (
                with_tip(stock, source_line(supply, SupplyValue::Stock, i18n), tokens),
                with_tip(
                    status_pill(t!(i18n, label), tone, tokens),
                    source_line(supply, SupplyValue::Lifecycle, i18n),
                    tokens,
                ),
            )
        }
        None => {
            let (status, tone) = status_words(candidate.status);
            let status = t!(i18n, status);
            (
                with_tip(stock, stock_text, tokens),
                with_tip(status_pill(status.clone(), tone, tokens), status, tokens),
            )
        }
    };
    let line = table_line()
        .push(cell(mpn.boxed(), 0))
        .push(cell(cut(&candidate.manufacturer, false, ink, 1, tokens), 1))
        .push(cell(cut(&candidate.value, true, ink, 2, tokens), 2))
        .push(cell(
            cut(&candidate.footprint, true, footprint_ink, 3, tokens),
            3,
        ))
        .push(cell(stock, STOCK))
        .push(cell(lifecycle, 5));
    button(
        container(line)
            .height(Length::Fixed(TS.body * ROW_EMS))
            .align_y(iced::alignment::Vertical::Center),
    )
    .padding([0.0, SP.m])
    .width(Length::Fill)
    .on_press(Message::from(VariantPartEditMsg::CandidatePicked(at)))
    .style(crate::styles::hover_row(tokens, is_picked))
    .boxed()
}

/// One cell of the compare strip: a heading in its tone and a detail line.
fn compare_cell<'a>(
    head: Localized,
    detail: Element<'a, Message>,
    tone: PillTone,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let (fill, ink) = pill_colors(tokens, tone);
    let line = resolve(tokens).line_soft;
    container(
        column![
            text(head).size(TS.body).font(medium_font()).color(ink),
            detail
        ]
        .spacing(SP.xs / 2.0),
    )
    .width(Length::Fill)
    .padding([SP.s, SP.m])
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width: 1.0,
            color: line,
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..container::Style::default()
    })
    .boxed()
}

/// The compare strip for `candidate` (mockup row 208): its pins, its
/// footprint, and what the variant gets. A difference is amber and says
/// what changes, naming the pin whose wiring changes once the placed part's
/// wired pins (`wired`) are read; Apply stays live (DECISIONS 2026-11-26).
pub(super) fn compare_strip<'a>(
    part: &EditedPart,
    candidate: &Candidate,
    wired: Option<&[String]>,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let detail = |label: Localized| -> Element<'a, Message> {
        text(label)
            .size(TS.caption)
            .color(ti(tokens.text_secondary))
            .boxed()
    };
    let base = &part.base;
    let pins = match compare_pins(&base.pins, candidate.pins.as_deref()) {
        PinCompare::Same { count } => compare_cell(
            t!(i18n, ids::VARIANT_EDIT_PINS_MATCH),
            detail(t!(i18n, ids::VARIANT_EDIT_PINS_MATCH_DETAIL, "count" => count)),
            PillTone::Ok,
            tokens,
        ),
        PinCompare::Differ { theirs, ours } => {
            let problem = wired
                .zip(candidate.pins.as_deref())
                .and_then(|(wired, pins)| pin_problem(&base.pins, wired, pins));
            let words = match problem {
                Some(PinProblem::LosesWire { pin, name }) => t!(
                    i18n,
                    ids::VARIANT_EDIT_PINS_LOSES_WIRE,
                    "theirs" => theirs,
                    "ours" => ours,
                    "pin" => pin,
                    "name" => name
                ),
                Some(PinProblem::NoWire { pin, name }) => t!(
                    i18n,
                    ids::VARIANT_EDIT_PINS_NO_WIRE,
                    "theirs" => theirs,
                    "ours" => ours,
                    "pin" => pin,
                    "name" => name
                ),
                None => t!(
                    i18n,
                    ids::VARIANT_EDIT_PINS_DIFFER_DETAIL,
                    "theirs" => theirs,
                    "ours" => ours
                ),
            };
            compare_cell(
                t!(i18n, ids::VARIANT_EDIT_PINS_DIFFER),
                detail(words),
                PillTone::Warn,
                tokens,
            )
        }
        PinCompare::Unknown => compare_cell(
            t!(i18n, ids::VARIANT_EDIT_PINS_UNKNOWN),
            detail(t!(i18n, ids::VARIANT_EDIT_PINS_UNKNOWN_DETAIL)),
            PillTone::Neutral,
            tokens,
        ),
    };
    let footprint = if candidate.footprint.is_empty()
        || same_footprint(&candidate.footprint, &base.footprint)
    {
        compare_cell(
            t!(i18n, ids::VARIANT_EDIT_SAME_FOOTPRINT_HEAD),
            detail(t!(
                i18n,
                ids::VARIANT_EDIT_SAME_FOOTPRINT_DETAIL,
                "footprint" => base.footprint.as_str(),
                "variant" => part.variant.as_str()
            )),
            PillTone::Ok,
            tokens,
        )
    } else {
        compare_cell(
            t!(i18n, ids::VARIANT_EDIT_FOOTPRINT_DIFFERS),
            detail(t!(
                i18n,
                ids::VARIANT_EDIT_FOOTPRINT_DIFFERS_DETAIL,
                "theirs" => candidate.footprint.as_str(),
                "ours" => base.footprint.as_str(),
                "variant" => part.variant.as_str()
            )),
            PillTone::Warn,
            tokens,
        )
    };
    let (mpn, value, footprint_set) = alternate_values(candidate, &base.value, &base.footprint);
    let gets = compare_cell(
        t!(i18n, ids::VARIANT_EDIT_GETS, "variant" => part.variant.as_str()),
        detail(t!(
            i18n,
            ids::VARIANT_EDIT_GETS_DETAIL,
            "mpn" => mpn,
            "value" => value.unwrap_or_else(|| base.value.clone()),
            "footprint" => footprint_set.unwrap_or_else(|| base.footprint.clone())
        )),
        PillTone::Neutral,
        tokens,
    );
    let mut strip = row![pins, footprint, gets]
        .spacing(SP.s)
        .width(Length::Fill);
    if let Some(supply) = &candidate.supply {
        strip = strip.push(supply_cell(candidate, supply, i18n, tokens));
    }
    strip.boxed()
}

/// The compare strip's fourth cell for a library alternate (#3046): its
/// stock and lifecycle, toned by the lifecycle, each line with the
/// tooltip of the candidate row saying where the value comes from.
fn supply_cell<'a>(
    candidate: &Candidate,
    supply: &AlternateSupply,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let line = |label: Localized| -> Element<'a, Message> {
        text(label)
            .size(TS.caption)
            .color(ti(tokens.text_secondary))
            .boxed()
    };
    let stock = match candidate.stock {
        Some(stock) => t!(i18n, ids::VARIANT_EDIT_SUPPLY_STOCK, "stock" => stock.to_string()),
        None => t!(
            i18n,
            ids::VARIANT_EDIT_SUPPLY_STOCK,
            "stock" => t!(i18n, ids::VARIANT_EDIT_STOCK_UNKNOWN).into_string()
        ),
    };
    let (lifecycle, tone) = lifecycle_words(supply.lifecycle());
    let lifecycle = t!(
        i18n,
        ids::VARIANT_EDIT_SUPPLY_LIFECYCLE,
        "lifecycle" => t!(i18n, lifecycle).into_string()
    );
    let detail = column![
        with_tip(
            line(stock),
            source_line(supply, SupplyValue::Stock, i18n),
            tokens
        ),
        with_tip(
            line(lifecycle),
            source_line(supply, SupplyValue::Lifecycle, i18n),
            tokens
        ),
    ]
    .spacing(SP.xs / 2.0)
    .boxed();
    compare_cell(
        t!(i18n, ids::VARIANT_EDIT_SUPPLY_HEAD),
        detail,
        tone,
        tokens,
    )
}

/// Whether the compare strip warns for `candidate`: its pins or footprint
/// differ from the placed part's.
pub(super) fn differs(part: &EditedPart, candidate: &Candidate) -> bool {
    let pins_differ = matches!(
        compare_pins(&part.base.pins, candidate.pins.as_deref()),
        PinCompare::Differ { .. }
    );
    let footprint_differs = !candidate.footprint.is_empty()
        && !same_footprint(&candidate.footprint, &part.base.footprint);
    pins_differ || footprint_differs
}

/// A line of the list that is no row: reading, failed or empty.
pub(super) fn list_note<'a>(label: Localized, tokens: &ThemeTokens) -> Element<'a, Message> {
    container(words(label, TS.caption, resolve(tokens).ink4))
        .padding([SP.m, SP.m])
        .width(Length::Fill)
        .boxed()
}

/// Empty space that keeps the footer's buttons right.
pub(super) fn fill<'a>() -> Element<'a, Message> {
    Space::new().width(Length::Fill).boxed()
}

/// Column layout used by the picker body.
pub(super) fn stacked<'a>(children: Vec<Element<'a, Message>>) -> Column<Element<'a, Message>> {
    Column::with_children(children).spacing(SP.m)
}
