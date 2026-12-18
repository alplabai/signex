//! The Fabrication Outputs dialog (#2388; laid out as mockup row 115): the kinds of
//! file in four groups over two columns, the destination, Generate, and the
//! outcome with its notes. State and rules: `app/fab_outputs/`.

mod kinds;
mod outcome;

#[cfg(test)]
mod tests;

use iced::widget::{Column, Space, container, scrollable};
use iced::{Element, Length, Widget as _};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::text;

use super::board_output::kit;
use super::sizes;
use crate::app::fab_outputs::{FabOutputKinds, FabOutputsMsg, FabOutputsState, ticked_count};
use crate::app::{Message, Signex};
use crate::kit::{FooterKind, ModalSpec};
use crate::styles::{PillTone, Spacing, TypeScale, tokens};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

fn fo(msg: FabOutputsMsg) -> Message {
    Message::from(msg)
}

impl Signex {
    pub(in crate::app::view) fn view_fab_outputs_dialog(&self) -> Element<'_, Message> {
        view_fab_outputs_dialog(self)
    }

    fn view_fab_outputs_card(&self) -> Element<'_, Message> {
        view_fab_outputs_card(self)
    }
}

fn view_fab_outputs_dialog(app: &Signex) -> Element<'_, Message> {
    app.wrap_centred_dialog(app.view_fab_outputs_card(), sizes::FAB_OUTPUTS)
}

fn view_fab_outputs_card(app: &Signex) -> Element<'_, Message> {
    let Some(state) = app.ui_state.fab_outputs.as_ref() else {
        return container(Space::new()).boxed();
    };
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let ticked = app.fab_output_kinds(state);
    let theme = app.ui_state.effective_theme_id();
    let body = scrollable(
        container(body(state, &ticked, theme, i18n, tokens)).padding([SP.l, SP.xl + SP.xs]),
    )
    .direction(crate::styles::thin_vertical())
    .height(Length::Fill);
    let spec = app
        .kit_sized_spec(
            "fab-outputs",
            t!(i18n, ids::FAB_OUTPUTS_TITLE).into(),
            fo(FabOutputsMsg::CancelRequested),
            sizes::FAB_OUTPUTS,
        )
        .subtitle(t!(i18n, ids::FAB_OUTPUTS_SUBTITLE, "board" => state.board_name.as_str()).into());
    crate::kit::modal_card(
        tokens,
        with_footer(spec, state, &ticked, i18n),
        body.boxed(),
        None,
    )
}

/// The intro, the panel banner, the kinds of file (`ticked` on), the
/// destination and the outcome.
fn body<'a>(
    state: &'a FabOutputsState,
    ticked: &FabOutputKinds,
    theme: ThemeId,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let mut col: Column<Element<'a, Message>> = Column::new().spacing(SP.l);
    col = col.push(
        text(t!(i18n, ids::FAB_OUTPUTS_INTRO))
            .size(TS.caption)
            .color(tokens::resolve(tokens).ink3)
            .boxed(),
    );
    // #2410: every file is the panel's while this box is ticked, so it
    // heads the dialog.
    if let Some((columns, rows)) = state.panel {
        let label = t!(
            i18n,
            ids::FAB_OUTPUTS_PANEL,
            "columns" => columns,
            "rows" => rows
        );
        let whole = kit::tick(
            state.whole_panel,
            label,
            Some(fo(FabOutputsMsg::WholePanelToggled)),
        );
        col = col.push(kit::banner(PillTone::Info, whole, None, tokens));
    }
    col = col.push(kinds::grid(ticked, state.step_with_vias, i18n, tokens));
    col = col.push(outcome::destination(state, theme, i18n, tokens));
    if let Some(result) = outcome::result(state, i18n, tokens) {
        col = col.push(result);
    }
    col.boxed()
}

/// The words left of the footer buttons: what Generate would write, that
/// it is writing (how far its STEP model is, or that it is stopping), or
/// when it last wrote.
fn footer_caption(
    state: &FabOutputsState,
    ticked: &FabOutputKinds,
    i18n: &I18n,
) -> Option<signex_i18n::Localized> {
    if state.writing.is_some() {
        if state.stopping {
            return Some(t!(i18n, ids::FAB_OUTPUTS_STOPPING));
        }
        return Some(match state.step_percent {
            Some(percent) => {
                t!(i18n, ids::FAB_OUTPUTS_WRITING_STEP, "percent" => usize::from(percent))
            }
            None => t!(i18n, ids::FAB_OUTPUTS_WRITING),
        });
    }
    match &state.outcome {
        None => Some(t!(i18n, ids::FAB_OUTPUTS_SELECTED, "count" => ticked_count(ticked))),
        Some(Ok(_)) => state.generated_at.map(|at| {
            let time = at.format("%H:%M").to_string();
            t!(i18n, ids::FAB_OUTPUTS_GENERATED, "time" => time.as_str())
        }),
        Some(Err(_)) => None,
    }
}

/// `spec` with the footer: before a run, Cancel and Generate; while one
/// runs, Stop (greyed once asked) and Generate greyed (#2498); after one
/// (the footer rule of the output dialogs), Generate again and Close.
fn with_footer<'a>(
    mut spec: ModalSpec<'a, Message>,
    state: &FabOutputsState,
    ticked: &FabOutputKinds,
    i18n: &I18n,
) -> ModalSpec<'a, Message> {
    let cancel = Some(fo(FabOutputsMsg::CancelRequested));
    let generate = state
        .can_generate(ticked)
        .then(|| fo(FabOutputsMsg::GenerateRequested));
    let actions = if state.writing.is_some() {
        let stop =
            (state.stop.is_some() && !state.stopping).then(|| fo(FabOutputsMsg::StopRequested));
        vec![
            kit::footer_action(FooterKind::Cancel, t!(i18n, ids::FAB_OUTPUTS_STOP), stop),
            kit::footer_action(
                FooterKind::Primary,
                t!(i18n, ids::FAB_OUTPUTS_GENERATE),
                generate,
            ),
        ]
    } else if state.has_run() {
        vec![
            kit::footer_action(
                FooterKind::Secondary,
                t!(i18n, ids::FAB_OUTPUTS_GENERATE_AGAIN),
                generate,
            ),
            kit::footer_action(
                FooterKind::Primary,
                t!(i18n, ids::FAB_OUTPUTS_CLOSE),
                cancel,
            ),
        ]
    } else {
        vec![
            kit::footer_action(
                FooterKind::Cancel,
                t!(i18n, ids::FAB_OUTPUTS_CANCEL),
                cancel,
            ),
            kit::footer_action(
                FooterKind::Primary,
                t!(i18n, ids::FAB_OUTPUTS_GENERATE),
                generate,
            ),
        ]
    };
    spec.actions = actions;
    spec.hint = footer_caption(state, ticked, i18n).map(Into::into);
    spec
}
