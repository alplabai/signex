//! The compare bar under the toolbar and the stale-board banner (mockup row
//! 193d). Reading the board shows its own line; a board that is not found,
//! or cannot be read, shows what happened with Pick a board; a board read
//! shows its name, the tolerance, the two switches, Compare again and Stop
//! comparing.

use iced::widget::{Row, Space, container, mouse_area, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_widgets::toggle_switch::{ToggleSwitchStyle, toggle_switch};
use signex_widgets::{button, text, text_input};

use super::run::CompareFailure;
use super::state::{CompareState, NeedBoard, Phase, file_name};
use super::{CompareMsg, stale, tolerance};
use crate::app::gerber_viewer::view::Look;
use crate::app::gerber_viewer::view::icons::{Icon, icon};
use crate::app::gerber_viewer::{GerberViewerMsg, LengthUnit};
use crate::kit::surface;
use crate::panels::graphite::hint_tooltip;
use crate::styles::tokens::{on_accent, resolve};
use crate::styles::{Spacing, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// The tolerance field's width, in body-text ems.
const FIELD_EMS: f32 = 6.0;

type Line<'a> = Row<Element<'a, GerberViewerMsg>>;

fn msg(msg: CompareMsg) -> GerberViewerMsg {
    GerberViewerMsg::Compare(msg)
}

fn tip_below() -> iced::widget::tooltip::Position {
    iced::widget::tooltip::Position::Bottom
}

/// The compare bar for the package's compare.
pub fn bar<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    compare: &'a CompareState,
) -> Element<'a, GerberViewerMsg> {
    let r = resolve(look.tokens);
    let stop = ghost(
        look,
        look.t(ids::GERBER_COMPARE_BAR_STOP),
        None,
        msg(CompareMsg::StopPressed),
    );
    let mut line: Line<'a> = Row::new().spacing(SP.s).align_y(Alignment::Center);
    let fill = || Space::new().width(Length::Fill).boxed();
    match &compare.phase {
        Phase::Running => {
            line = line
                .push(
                    text(look.t(ids::GERBER_COMPARE_BAR_READING))
                        .size(TS.dense)
                        .color(r.ink3)
                        .boxed(),
                )
                .push(fill())
                .push(stop);
        }
        Phase::NeedsBoard(why) => {
            let words = match why {
                NeedBoard::Unknown => look.t(ids::GERBER_COMPARE_PICK_UNKNOWN),
                NeedBoard::NotFound(path) => t!(
                    look.i18n,
                    ids::GERBER_COMPARE_PICK_NOT_FOUND,
                    "board" => path.as_deref().map(file_name).unwrap_or_default()
                ),
            };
            line = prompt(look, line, words.into_string())
                .push(fill())
                .push(stop);
        }
        Phase::Failed(failure) => {
            line = prompt(look, line, failure_words(look, failure))
                .push(fill())
                .push(stop);
        }
        Phase::Ready => line = ready(look, unit, compare, line, stop),
    }
    container(line)
        .width(Length::Fill)
        .padding([SP.xs, SP.m])
        .style(crate::styles::panel_region(look.tokens))
        .boxed()
}

/// The bar of a board read: its name and time, the tolerance, the two
/// switches, Compare again and Stop comparing.
fn ready<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    compare: &CompareState,
    line: Line<'a>,
    stop: Element<'a, GerberViewerMsg>,
) -> Line<'a> {
    let r = resolve(look.tokens);
    let name = compare
        .board
        .as_ref()
        .map(|board| file_name(&board.path))
        .unwrap_or_default();
    let mut line = line.push(
        text(t!(look.i18n, ids::GERBER_COMPARE_BAR_COMPARING, "board" => name))
            .size(TS.dense)
            .color(ti(look.tokens.text))
            .boxed(),
    );
    if let Some(saved) = compare.board.as_ref().and_then(|board| board.saved) {
        line = line.push(
            text(t!(
                look.i18n,
                ids::GERBER_COMPARE_BAR_SAVED,
                "time" => stale::stamp(saved)
            ))
            .size(TS.caption)
            .color(r.ink3)
            .boxed(),
        );
    }
    line.push(
        text(look.t(ids::GERBER_COMPARE_BAR_TOLERANCE))
            .size(TS.caption)
            .color(r.ink3)
            .boxed(),
    )
    .push(tolerance_field(look, unit, compare))
    .push(switch(
        look,
        ids::GERBER_COMPARE_BAR_OVERLAY,
        ids::GERBER_COMPARE_BAR_OVERLAY_TIP,
        compare.overlay,
        CompareMsg::OverlayToggled,
    ))
    .push(switch(
        look,
        ids::GERBER_COMPARE_BAR_DIFFERENCES_ONLY,
        ids::GERBER_COMPARE_BAR_DIFFERENCES_ONLY_TIP,
        compare.differences_only,
        CompareMsg::DifferencesOnlyToggled,
    ))
    .push(Space::new().width(Length::Fill).boxed())
    .push(again(look))
    .push(stop)
}

/// The sentence for a board that is there and cannot be read.
fn failure_words(look: Look<'_>, failure: &CompareFailure) -> String {
    let (id, path, why) = match failure {
        CompareFailure::Unreadable { path, why } => (ids::GERBER_COMPARE_FAILED_READ, path, why),
        CompareFailure::NotABoard { path, why } => (ids::GERBER_COMPARE_FAILED_PARSE, path, why),
        CompareFailure::Worker(why) => return why.clone(),
        CompareFailure::NotFound(_) => return String::new(),
        CompareFailure::FontsNotRead { path } => {
            return super::run::fonts_failure(path).render(look.i18n);
        }
        CompareFailure::NotInProject { path } => {
            return super::run::no_project_failure(path).render(look.i18n);
        }
        CompareFailure::PourFillsFailed { path, failed } => {
            return super::run::pours_failure(path, failed).render(look.i18n);
        }
        CompareFailure::ZoneOutlinesFailed { path, failed } => {
            return super::run::zones_failure(path, failed).render(look.i18n);
        }
        CompareFailure::PadsUnbuildable { path, pads } => {
            return super::run::pads_failure(path, pads).render(look.i18n);
        }
        CompareFailure::OpeningsUnbuildable { path, openings } => {
            return super::run::openings_failure(path, openings).render(look.i18n);
        }
        CompareFailure::UnknownLayers { path, items } => {
            return super::run::unknown_layers_failure(path, items).render(look.i18n);
        }
    };
    t!(look.i18n, id, "board" => file_name(path), "why" => why.as_str()).into_string()
}

/// A line of words and Pick a board.
fn prompt<'a>(look: Look<'a>, line: Line<'a>, words: String) -> Line<'a> {
    line.push(
        text(UserText::new(words))
            .size(TS.dense)
            .color(ti(look.tokens.text))
            .boxed(),
    )
    .push(ghost(
        look,
        look.t(ids::GERBER_COMPARE_PICK_BUTTON),
        None,
        msg(CompareMsg::BoardPickPressed),
    ))
}

/// The tolerance, typed in the viewer's unit; Enter applies it. A number
/// typed with a comma is outlined in the error colour and the tip says why
/// (#2182).
fn tolerance_field<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    compare: &CompareState,
) -> Element<'a, GerberViewerMsg> {
    let shown = compare
        .tolerance_edit
        .clone()
        .unwrap_or_else(|| unit.show(compare.tolerance_nm));
    let refused = compare.is_tolerance_refused();
    let error = refused.then(|| ti(look.tokens.error));
    let field = text_input(look.t(ids::GERBER_COMPARE_BAR_TOLERANCE), shown)
        .on_input(|typed| msg(CompareMsg::ToleranceEdited(typed)))
        .on_submit(msg(CompareMsg::ToleranceSubmitted))
        .size(TS.dense)
        .padding(SP.xs)
        .width(Length::Fixed(TS.body * FIELD_EMS))
        .style(crate::panels::form_look::refusable_input_style(error));
    let tip = if refused {
        look.t(ids::COMMAND_OPERAND_NUMBER_COMMA_DECIMAL)
    } else {
        look.t(ids::GERBER_COMPARE_BAR_TOLERANCE_TIP)
    };
    let field = hint_tooltip(field.boxed(), tip, look.tokens, tip_below());
    row![
        field,
        text(look.t(tolerance::unit_id(unit)))
            .size(TS.caption)
            .color(resolve(look.tokens).ink3)
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center)
    .boxed()
}

/// A switch with its label; a press on either flips it.
fn switch<'a>(
    look: Look<'a>,
    label: signex_i18n::MessageId,
    tip: signex_i18n::MessageId,
    on: bool,
    press: CompareMsg,
) -> Element<'a, GerberViewerMsg> {
    let r = resolve(look.tokens);
    let style = ToggleSwitchStyle::new(
        ti(look.tokens.accent),
        r.line_strong,
        on_accent(look.tokens),
    );
    let face = row![
        toggle_switch(on, style, Some(msg(press.clone()))),
        text(look.t(label))
            .size(TS.dense)
            .color(ti(look.tokens.text))
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center);
    let face = mouse_area(face).on_press(msg(press));
    hint_tooltip(face.boxed(), look.t(tip), look.tokens, tip_below())
}

/// A bar button on one line: its words never wrap.
fn ghost<'a>(
    look: Look<'a>,
    words: signex_i18n::Localized,
    tip: Option<signex_i18n::Localized>,
    press: GerberViewerMsg,
) -> Element<'a, GerberViewerMsg> {
    let words = text(words)
        .size(TS.dense)
        .wrapping(iced::widget::text::Wrapping::None);
    ghost_face(look, words.boxed(), tip, press)
}

/// Compare again, with its refresh icon.
fn again<'a>(look: Look<'a>) -> Element<'a, GerberViewerMsg> {
    let face = row![
        icon(Icon::Refresh, TS.body, ti(look.tokens.text)),
        text(look.t(ids::GERBER_COMPARE_BAR_AGAIN))
            .size(TS.dense)
            .wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center);
    ghost_face(
        look,
        face.boxed(),
        Some(look.t(ids::GERBER_COMPARE_BAR_AGAIN_TIP)),
        msg(CompareMsg::AgainPressed),
    )
}

fn ghost_face<'a>(
    look: Look<'a>,
    content: Element<'a, GerberViewerMsg>,
    tip: Option<signex_i18n::Localized>,
    press: GerberViewerMsg,
) -> Element<'a, GerberViewerMsg> {
    let face: Element<'a, GerberViewerMsg> = button(content)
        .padding([SP.xs, SP.s])
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(press)
        .boxed();
    match tip {
        Some(tip) => hint_tooltip(face, tip, look.tokens, tip_below()),
        None => face,
    }
}

/// The blue banner when the board was saved after the package was written,
/// until it is hidden; `None` when the rule does not hold.
pub fn banner<'a>(
    look: Look<'a>,
    compare: &'a CompareState,
) -> Option<Element<'a, GerberViewerMsg>> {
    if compare.banner_hidden {
        return None;
    }
    let late = compare.stale()?;
    let board = compare.board.as_ref()?;
    let r = resolve(look.tokens);
    let (info_soft, info) = (r.info_soft, r.info);
    let words = t!(
        look.i18n,
        ids::GERBER_COMPARE_STALE,
        "board" => file_name(&board.path),
        "saved" => stale::stamp(late.saved),
        "written" => stale::stamp(late.written)
    );
    let content = row![
        text(words)
            .size(TS.dense)
            .color(ti(look.tokens.text))
            .width(Length::Fill),
        ghost(
            look,
            look.t(ids::GERBER_COMPARE_STALE_HIDE),
            None,
            msg(CompareMsg::BannerHidden),
        ),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    Some(
        container(content)
            .width(Length::Fill)
            .padding([SP.xs, SP.m])
            // An information banner, not a selection: the info tone (#3245).
            .style(surface::framed(Some(info_soft), info, 0.0))
            .boxed(),
    )
}
