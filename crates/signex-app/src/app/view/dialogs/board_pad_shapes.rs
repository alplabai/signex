//! The Remove Unused Pad Shapes and Restore Pad Shapes dialog (#3499),
//! built from the Graphite kit: the intro, the scope and kinds segmented
//! rows, the outer-layers switch (Remove) or the layer pick (Restore), the
//! Chosen nets list, and the per-layer preview table, then Cancel and the
//! counted OK. State and rules: `app/board_pad_shapes/`.

use iced::alignment::Horizontal;
use iced::widget::{Column, Space, container, scrollable};
use iced::{Element, Length, Widget as _};
use signex_engine::pcb::board_tools::PadShapeKinds;
use signex_i18n::{I18n, Localized, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::sizes;
use crate::app::board_pad_shapes::preview::{rows, totals};
use crate::app::board_pad_shapes::{
    PadShapesMode, PadShapesMsg, PadShapesProblem, PadShapesScopeChoice, PadShapesState,
};
use crate::app::{Message, Signex};
use crate::kit::{
    FooterKind, PipMark, Segment, TableCell, TableColumn, TableRow, ToggleRow, check_pip,
};
use crate::pcb_canvas::layer_style::copper_name;
use crate::styles::{DialogIcon, Spacing, TypeScale, tokens};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// Width of the Vias and Pads columns of the preview.
const COUNT_W: f32 = TS.body * 6.0;
/// Height of the Chosen nets list and of Restore's layer pick.
const PICK_LIST_H: f32 = TS.body * 12.0;

fn ps(msg: PadShapesMsg) -> Message {
    Message::from(msg)
}

fn plain<'a>(value: String) -> Label<'a> {
    UserText::new(value).into()
}

impl Signex {
    pub(in crate::app::view) fn view_board_pad_shapes_dialog(&self) -> Element<'_, Message> {
        view_board_pad_shapes_dialog(self)
    }

    fn view_board_pad_shapes_card(&self) -> Element<'_, Message> {
        view_board_pad_shapes_card(self)
    }
}

fn view_board_pad_shapes_dialog(app: &Signex) -> Element<'_, Message> {
    app.wrap_centred_dialog(app.view_board_pad_shapes_card(), sizes::BOARD_PAD_SHAPES)
}

fn view_board_pad_shapes_card(app: &Signex) -> Element<'_, Message> {
    let Some(state) = app.ui_state.pad_shapes.as_deref() else {
        return container(Space::new()).boxed();
    };
    let tokens = &app.document_view.panel_ctx.tokens;
    let i18n = app.ui_state.i18n.as_ref();
    let (title, ok) = match state.mode {
        PadShapesMode::Remove => (
            ids::PCB_PAD_SHAPES_REMOVE_TITLE,
            ids::PCB_PAD_SHAPES_REMOVE_OK,
        ),
        PadShapesMode::Restore => (
            ids::PCB_PAD_SHAPES_RESTORE_TITLE,
            ids::PCB_PAD_SHAPES_RESTORE_OK,
        ),
    };
    let (vias, pads) = totals(state);
    let body = scrollable(container(body(state, i18n, tokens)).padding([SP.l, SP.xl]))
        .height(Length::Fill);
    let spec = app
        .kit_sized_spec(
            "board-pad-shapes",
            t!(i18n, title).into(),
            ps(PadShapesMsg::CancelRequested),
            sizes::BOARD_PAD_SHAPES,
        )
        .subtitle(
            t!(i18n, ids::PCB_PAD_SHAPES_SUBTITLE, "board" => state.board_name.as_str()).into(),
        )
        .hint(t!(i18n, ids::PCB_PAD_SHAPES_FOOTER_NOTE).into())
        .action(
            FooterKind::Cancel,
            t!(i18n, ids::PCB_PAD_SHAPES_CANCEL).into(),
            Some(ps(PadShapesMsg::CancelRequested)),
        )
        .action(
            FooterKind::Primary,
            t!(i18n, ok, "count" => vias + pads).into(),
            state
                .can_execute()
                .then(|| ps(PadShapesMsg::ExecuteRequested)),
        );
    crate::kit::modal_card(tokens, spec, body.boxed(), None)
}

/// The intro, the problem if any, the options and the preview.
fn body<'a>(state: &'a PadShapesState, i18n: &I18n, tokens: &ThemeTokens) -> Element<'a, Message> {
    let intro = match state.mode {
        PadShapesMode::Remove => ids::PCB_PAD_SHAPES_REMOVE_INTRO,
        PadShapesMode::Restore => ids::PCB_PAD_SHAPES_RESTORE_INTRO,
    };
    let mut col: Column<Element<'a, Message>> = Column::new().spacing(SP.l);
    col = col.push(
        text(t!(i18n, intro))
            .size(TS.body)
            .color(tokens::muted_text(tokens))
            .boxed(),
    );
    if let Some(problem) = state.problem.as_ref() {
        col = col.push(crate::kit::callout(
            tokens,
            DialogIcon::Warn,
            problem_text(problem, i18n),
        ));
    }
    col = col.push(labelled(
        t!(i18n, ids::PCB_PAD_SHAPES_SCOPE),
        scope_row(state, i18n, tokens),
        tokens,
    ));
    if state.scope == PadShapesScopeChoice::Nets {
        col = col.push(labelled(
            t!(i18n, ids::PCB_PAD_SHAPES_NETS),
            net_list(state, i18n, tokens),
            tokens,
        ));
    }
    col = col.push(labelled(
        t!(i18n, ids::PCB_PAD_SHAPES_KINDS),
        kinds_row(state, i18n, tokens),
        tokens,
    ));
    col = col.push(match state.mode {
        PadShapesMode::Remove => outer_switch(state, i18n, tokens),
        PadShapesMode::Restore => labelled(
            t!(i18n, ids::PCB_PAD_SHAPES_LAYERS),
            layer_list(state, i18n, tokens),
            tokens,
        ),
    });
    col = col.push(preview(state, i18n, tokens));
    col.boxed()
}

/// A muted caption over `content`.
fn labelled<'a>(
    label: Localized,
    content: Element<'a, Message>,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    Column::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .push(
            text(label)
                .size(TS.label)
                .color(tokens::muted_text(tokens))
                .boxed(),
        )
        .push(content)
        .boxed()
}

fn scope_row<'a>(
    state: &'a PadShapesState,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let segments = vec![
        Segment::new(
            PadShapesScopeChoice::WholeBoard,
            t!(i18n, ids::PCB_PAD_SHAPES_SCOPE_BOARD),
        ),
        Segment::new(
            PadShapesScopeChoice::Selection,
            t!(i18n, ids::PCB_PAD_SHAPES_SCOPE_SELECTION),
        )
        .enabled(!state.selection.is_empty()),
        Segment::new(
            PadShapesScopeChoice::Nets,
            t!(i18n, ids::PCB_PAD_SHAPES_SCOPE_NETS),
        )
        .enabled(!state.nets.is_empty()),
    ];
    crate::kit::segmented(tokens, segments, state.scope, |scope| {
        ps(PadShapesMsg::ScopePicked(scope))
    })
}

fn kinds_row<'a>(
    state: &'a PadShapesState,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let segments = vec![
        Segment::new(
            PadShapeKinds::Vias,
            t!(i18n, ids::PCB_PAD_SHAPES_KINDS_VIAS),
        ),
        Segment::new(
            PadShapeKinds::Pads,
            t!(i18n, ids::PCB_PAD_SHAPES_KINDS_PADS),
        ),
        Segment::new(
            PadShapeKinds::Both,
            t!(i18n, ids::PCB_PAD_SHAPES_KINDS_BOTH),
        ),
    ];
    crate::kit::segmented(tokens, segments, state.kinds, |kinds| {
        ps(PadShapesMsg::KindsPicked(kinds))
    })
}

/// Include outer layers (vias): off while only pads are in scope, whose
/// outer rings always stay.
fn outer_switch<'a>(
    state: &'a PadShapesState,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let live = state.kinds != PadShapeKinds::Pads;
    let toggle = live.then(|| ps(PadShapesMsg::OuterLayersToggled(!state.include_outer)));
    crate::kit::toggle_row(
        tokens,
        ToggleRow::new(
            t!(i18n, ids::PCB_PAD_SHAPES_OUTER),
            state.include_outer && live,
            toggle,
        ),
    )
}

/// A list of ticked and unticked names, each pressed to flip it.
fn tick_list<'a>(
    tokens: &ThemeTokens,
    items: Vec<(bool, Label<'a>, Message)>,
    empty: Localized,
) -> Element<'a, Message> {
    let columns = [
        TableColumn::blank(Length::Fixed(crate::kit::check_pip::SIDE + SP.m)),
        TableColumn::blank(Length::Fill),
    ];
    let rows = items
        .into_iter()
        .map(|(on, name, message)| {
            let mark = if on { PipMark::On } else { PipMark::Off };
            TableRow::new(vec![
                TableCell::from(check_pip(tokens, mark)),
                TableCell::from(name),
            ])
            .on_press(message)
        })
        .collect();
    let note = text(empty)
        .size(TS.body)
        .color(tokens::muted_text(tokens))
        .boxed();
    scrollable(crate::kit::table(tokens, &columns, rows, note))
        .height(Length::Fixed(PICK_LIST_H))
        .boxed()
}

fn net_list<'a>(
    state: &'a PadShapesState,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let items = state
        .nets
        .iter()
        .map(|net| {
            (
                state.chosen_nets.contains(&net.number),
                plain(net.name.clone()),
                ps(PadShapesMsg::NetToggled(net.number)),
            )
        })
        .collect();
    tick_list(tokens, items, t!(i18n, ids::PCB_PAD_SHAPES_NO_NETS))
}

fn layer_list<'a>(
    state: &'a PadShapesState,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let items = state
        .copper
        .layers()
        .iter()
        .map(|layer| {
            (
                state.layers.contains(layer),
                Label::from(copper_name(i18n, &state.copper, *layer)),
                ps(PadShapesMsg::LayerToggled(*layer)),
            )
        })
        .collect();
    tick_list(tokens, items, t!(i18n, ids::PCB_PAD_SHAPES_NOTHING_RESTORE))
}

/// The preview: one row per copper layer with its via and pad rings, or
/// why there is nothing to do.
fn preview<'a>(
    state: &'a PadShapesState,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let (heading, nothing) = match state.mode {
        PadShapesMode::Remove => (
            ids::PCB_PAD_SHAPES_PREVIEW_REMOVE,
            ids::PCB_PAD_SHAPES_NOTHING_REMOVE,
        ),
        PadShapesMode::Restore => (
            ids::PCB_PAD_SHAPES_PREVIEW_RESTORE,
            ids::PCB_PAD_SHAPES_NOTHING_RESTORE,
        ),
    };
    let count = |id: signex_i18n::MessageId| {
        TableColumn::measured(t!(i18n, id), COUNT_W).align(Horizontal::Right)
    };
    let columns = [
        TableColumn::new(t!(i18n, ids::PCB_PAD_SHAPES_COL_LAYER), Length::Fill),
        count(ids::PCB_PAD_SHAPES_COL_VIAS),
        count(ids::PCB_PAD_SHAPES_COL_PADS),
    ];
    let lines = rows(state)
        .into_iter()
        .map(|row| {
            TableRow::new(vec![
                TableCell::from(Label::from(copper_name(i18n, &state.copper, row.layer))),
                TableCell::from(plain(row.vias.to_string())),
                TableCell::from(plain(row.pads.to_string())),
            ])
        })
        .collect();
    let note = text(t!(i18n, nothing))
        .size(TS.body)
        .color(tokens::muted_text(tokens))
        .boxed();
    labelled(
        t!(i18n, heading),
        crate::kit::table(tokens, &columns, lines, note),
        tokens,
    )
}

/// Why OK is off or did not run, in the dialog's language.
fn problem_text(problem: &PadShapesProblem, i18n: &I18n) -> Localized {
    match problem {
        PadShapesProblem::ReadOnly => t!(i18n, ids::PCB_PAD_SHAPES_READ_ONLY),
        PadShapesProblem::Stale => t!(i18n, ids::PCB_PAD_SHAPES_STALE),
        PadShapesProblem::Refused(reason) => {
            t!(i18n, ids::PCB_PAD_SHAPES_REFUSED, "reason" => reason.as_str())
        }
    }
}
