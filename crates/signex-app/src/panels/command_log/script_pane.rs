//! The pane of two or more picked rows (#2692), in place of one row's
//! detail: how many are picked, Copy as script, the script itself, and the
//! picked rows it leaves out with why. Rules: `docs/COMMAND_LOG.md`, "Copy
//! as script".

use iced::widget::{Column, container};
use iced::{Border, Element, Length, Theme, Widget as _};
use signex_i18n::{I18n, Localized, ids, t};
use signex_widgets::text;

use super::detail::{code_block, gap};
use super::{
    CommandLogMsg, CommandLogState, CopyTarget, GLYPH_THEME, LeftOut, LogRow, Look, PanelContext,
    PanelMsg, SP, TS, labelled_button, message, weighted,
};
use crate::styles::{HAIRLINE, ti, tokens::resolve};

/// The pane for the picked rows `picked` (oldest first), `width` wide.
pub(super) fn view<'a>(
    ctx: &'a PanelContext,
    state: &'a CommandLogState,
    picked: &[&'a LogRow],
    width: f32,
) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let i18n: &I18n = &ctx.i18n;
    let r = resolve(tokens);
    let script = super::script::script_of(picked);
    let mut col: Column<Element<'a, PanelMsg>> = Column::new().width(Length::Fill);
    col = col.push(
        text(t!(i18n, ids::COMMAND_LOG_SCRIPT_TITLE, "count" => picked.len()))
            .size(TS.title)
            .font(weighted(iced::font::Weight::Semibold))
            .color(ti(tokens.text))
            .boxed(),
    );
    col = col.push(gap(SP.xs));
    col = col.push(
        text(t!(i18n, ids::COMMAND_LOG_SCRIPT_HINT))
            .size(TS.caption)
            .color(r.ink4)
            .width(Length::Fill)
            .boxed(),
    );
    col = col.push(gap(SP.m));
    col = col.push(copy_button(ctx, state, script.commands > 0));
    col = col.push(gap(SP.m));
    col = col.push(if script.commands == 0 {
        text(t!(i18n, ids::COMMAND_LOG_SCRIPT_EMPTY))
            .size(TS.caption)
            .color(r.ink4)
            .width(Length::Fill)
            .boxed()
    } else {
        code_block(tokens, script.text.clone())
    });
    if !script.left_out.is_empty() {
        col = col.push(gap(SP.m + SP.xs));
        col = col.push(
            text(t!(
                i18n, ids::COMMAND_LOG_SCRIPT_LEFT_OUT,
                "count" => script.left_out.len()
            ))
            .size(TS.body)
            .font(weighted(iced::font::Weight::Medium))
            .color(ti(tokens.text))
            .boxed(),
        );
        for (seq, why) in &script.left_out {
            let label = picked
                .iter()
                .find(|row| row.seq == *seq)
                .map_or("", |row| row.label.as_str());
            col = col.push(gap(SP.xs));
            col = col.push(
                text(left_out_text(i18n, *why, label))
                    .size(TS.caption)
                    .color(r.ink3)
                    .width(Length::Fill)
                    .boxed(),
            );
        }
    }
    let body = crate::panels::panel_scrollable(
        container(col)
            .padding([SP.l, SP.l + SP.xs])
            .width(Length::Fill)
            .boxed(),
    );
    let edge = ti(tokens.border);
    container(body.boxed())
        .width(width)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            border: Border {
                left: iced::border::Side::default().color(edge).width(HAIRLINE),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// Copy as script, saying "Copied" for a moment after a press; greyed when
/// the script holds no command.
fn copy_button<'a>(
    ctx: &'a PanelContext,
    state: &'a CommandLogState,
    has_commands: bool,
) -> Element<'a, PanelMsg> {
    let i18n: &I18n = &ctx.i18n;
    let copied = matches!(state.copied, Some((CopyTarget::Script, _)));
    let (glyph, label) = if copied {
        (
            crate::icons::icon_log_check(GLYPH_THEME),
            t!(i18n, ids::COMMAND_LOG_COPIED),
        )
    } else {
        (
            crate::icons::icon_log_copy(GLYPH_THEME),
            t!(i18n, ids::COMMAND_LOG_COPY_AS_SCRIPT),
        )
    };
    labelled_button(
        &ctx.tokens,
        Look::Primary,
        false,
        glyph,
        label,
        has_commands.then(|| message(CommandLogMsg::CopyScriptRequested)),
    )
}

/// Why the row labelled `command` is not in the script.
fn left_out_text(i18n: &I18n, why: LeftOut, command: &str) -> Localized {
    let id = match why {
        LeftOut::Failed => ids::COMMAND_LOG_SCRIPT_LEFT_FAILED,
        LeftOut::Undone => ids::COMMAND_LOG_SCRIPT_LEFT_UNDONE,
        LeftOut::UndoStep => ids::COMMAND_LOG_SCRIPT_LEFT_UNDO_STEP,
        LeftOut::Window => ids::COMMAND_LOG_SCRIPT_LEFT_WINDOW,
        LeftOut::Extension => ids::COMMAND_LOG_SCRIPT_LEFT_EXTENSION,
    };
    t!(i18n, id, "command" => command)
}
