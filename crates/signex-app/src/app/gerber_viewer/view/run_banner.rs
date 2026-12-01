//! The run banner (mockup row 193b): the Export Job run the files came from
//! (profile, variant, time), Back to run summary and a close; or, when the
//! run's files moved since, where they were.

use iced::widget::{Space, container, row};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::{button, text};

use super::{Look, SP, TS};
use crate::app::gerber_viewer::{CompareMsg, GerberViewerMsg, RunOrigin};
use crate::styles::ti;

pub(super) fn view<'a>(
    look: Look<'a>,
    origin: &'a RunOrigin,
    missing: bool,
) -> Element<'a, GerberViewerMsg> {
    let r = crate::styles::tokens::resolve(look.tokens);
    let (info_soft, info) = (r.info_soft, r.info);
    let line = match missing {
        true => t!(
            look.i18n,
            ids::OUTPUT_JOB_VIEWER_FILES_MISSING,
            "folder" => origin.folder.display().to_string()
        ),
        false => t!(
            look.i18n,
            ids::OUTPUT_JOB_VIEWER_FROM_RUN,
            "profile" => origin.profile.clone().unwrap_or_default(),
            "variant" => origin.variant.as_str(),
            "started" => origin.started.as_str()
        ),
    };
    let compare = button(text(look.t(ids::GERBER_COMPARE_TOOL)).size(TS.dense))
        .padding([SP.xs, SP.s])
        .style(crate::styles::ghost_button(look.tokens))
        // Without the run's files there is nothing to compare.
        .on_press_maybe((!missing).then_some(GerberViewerMsg::Compare(CompareMsg::Requested)));
    let back = button(text(look.t(ids::OUTPUT_JOB_VIEWER_BACK)).size(TS.dense))
        .padding([SP.xs, SP.s])
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(GerberViewerMsg::BackToRunPressed);
    let close = button(text(look.t(ids::OUTPUT_JOB_VIEWER_CLOSE)).size(TS.dense))
        .padding([SP.xs, SP.s])
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(GerberViewerMsg::RunBannerClosed);
    let content = row![
        text(line)
            .size(TS.dense)
            .color(ti(look.tokens.text))
            .boxed(),
        Space::new().width(Length::Fill).boxed(),
        compare.boxed(),
        back.boxed(),
        close.boxed(),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    container(content)
        .width(Length::Fill)
        .padding([SP.xs, SP.m])
        // An information banner, not a selection: the info tone (#3245).
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(info_soft)),
            border: Border {
                color: info,
                width: 1.0,
                ..Border::default()
            },
            ..Default::default()
        })
        .boxed()
}
