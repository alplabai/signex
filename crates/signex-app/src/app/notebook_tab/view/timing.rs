//! The timing blocks' surfaces (#3522, mockup row 230), all on kit pieces:
//! the Block ▾ ▸ Timing diagram ▸ cascade of the crate's 18 templates in
//! its five groups, the `#wav…` completion card, the peek and the Problems
//! rows of a block that does not read or is not drawn, the wavy underline
//! at an error's column, and a timing figure's right-click menu.

use iced::widget::{Space, column, row};
use iced::{Element, Length, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_wavedrom::{TemplateGroup, templates};
use signex_widgets::{Label, button, text};

use super::{Look, SP, TS, user};
use crate::app::notebook_tab::open::MAIN_FILE;
use crate::app::notebook_tab::timing::{Completion, FigureMenu, TimingMsg, TimingNote};
use crate::app::notebook_tab::{NotebookMsg, NotebookTab};
use crate::kit::MenuItem;
use crate::styles::ti;

/// The cascade's width and the completion card's, in body-text ems.
pub(super) const CASCADE_EMS: f32 = 13.0;
const COMPLETION_EMS: f32 = 26.0;
/// The figure menu's width, in body-text ems.
const FIGURE_MENU_EMS: f32 = 12.0;
/// The editor lines the completion card takes below its line.
pub(super) const COMPLETION_LINES: usize = 5;
/// The wavy underline's width in characters and its height in px.
const SQUIGGLE_CHARS: f32 = 2.0;
const SQUIGGLE_HEIGHT: f32 = 4.0;

/// The timing notes of the newest compile that sit in the notebook file.
pub(super) fn main_notes(tab: &NotebookTab) -> impl Iterator<Item = &TimingNote> {
    tab.compile
        .last
        .iter()
        .flat_map(|outcome| outcome.timing.notes.iter())
        .filter(|note| note.file == MAIN_FILE && note.line > 0)
}

/// Every timing note of the newest compile.
pub(super) fn all_notes(tab: &NotebookTab) -> impl Iterator<Item = &TimingNote> {
    tab.compile
        .last
        .iter()
        .flat_map(|outcome| outcome.timing.notes.iter())
}

/// The catalog name of a template group.
fn group_label(group: TemplateGroup) -> MessageId {
    match group {
        TemplateGroup::Basic => ids::TIMING_TEMPLATE_GROUP_BASIC,
        TemplateGroup::BusProtocols => ids::TIMING_TEMPLATE_GROUP_BUS_PROTOCOLS,
        TemplateGroup::Memory => ids::TIMING_TEMPLATE_GROUP_MEMORY,
        TemplateGroup::DebugAndTest => ids::TIMING_TEMPLATE_GROUP_DEBUG_AND_TEST,
        TemplateGroup::Annotations => ids::TIMING_TEMPLATE_GROUP_ANNOTATIONS,
    }
}

/// The catalog name of the template `id`; `None` for one the catalog does
/// not know yet, which shows the crate's own title.
pub(crate) fn template_label(id: &str) -> Option<MessageId> {
    Some(match id {
        "spi_transaction" => ids::TIMING_TEMPLATE_SPI_TRANSACTION,
        "i2c_start_stop" => ids::TIMING_TEMPLATE_I2C_START_STOP,
        "uart_byte" => ids::TIMING_TEMPLATE_UART_BYTE,
        "handshake" => ids::TIMING_TEMPLATE_HANDSHAKE,
        "axi4_read" => ids::TIMING_TEMPLATE_AXI4_READ,
        "axi4_write" => ids::TIMING_TEMPLATE_AXI4_WRITE,
        "can_frame" => ids::TIMING_TEMPLATE_CAN_FRAME,
        "i2s_audio" => ids::TIMING_TEMPLATE_I2S_AUDIO,
        "sdio_cmd" => ids::TIMING_TEMPLATE_SDIO_CMD,
        "ddr_read" => ids::TIMING_TEMPLATE_DDR_READ,
        "ddr4_write" => ids::TIMING_TEMPLATE_DDR4_WRITE,
        "jtag_tap" => ids::TIMING_TEMPLATE_JTAG_TAP,
        "pwm_output" => ids::TIMING_TEMPLATE_PWM_OUTPUT,
        "arrows" => ids::TIMING_TEMPLATE_ARROWS,
        "sharp_lines" => ids::TIMING_TEMPLATE_SHARP_LINES,
        "grouped_signals" => ids::TIMING_TEMPLATE_GROUPED_SIGNALS,
        "head_foot_ticks" => ids::TIMING_TEMPLATE_HEAD_FOOT_TICKS,
        "threshold_levels" => ids::TIMING_TEMPLATE_THRESHOLD_LEVELS,
        _ => return None,
    })
}

/// The cascade's lines: one head per template group, then its templates,
/// in the crate's order. A row inserts a new block holding that template.
pub(super) fn cascade_items<'a>(look: Look<'a>) -> Vec<MenuItem<'a, NotebookMsg>> {
    let mut items = Vec::new();
    let mut group = None;
    for template in templates() {
        if group != Some(template.group) {
            group = Some(template.group);
            items.push(MenuItem::head(look.t(group_label(template.group))));
        }
        let label: Label<'a> = match template_label(template.id) {
            Some(id) => look.t(id).into(),
            None => user(template.title).into(),
        };
        items.push(MenuItem::row(
            label,
            NotebookMsg::InsertPressed {
                project_id: look.id,
                insertion: signex_notebook::Insertion::Timing {
                    template: Some(template.id),
                },
            },
        ));
    }
    items
}

/// The cascade card.
pub(super) fn cascade<'a>(look: Look<'a>) -> Element<'a, NotebookMsg> {
    crate::kit::menu(look.tokens, cascade_items(look), TS.body * CASCADE_EMS)
}

/// The completion card under the line being typed (mockup row 230 E5).
pub(super) fn completion_card<'a>(look: Look<'a>, open: &Completion) -> Element<'a, NotebookMsg> {
    let head = t!(
        look.i18n, ids::NOTEBOOK_TAB_COMPLETION_HEAD,
        "typed" => open.typed.as_str(), "count" => open.rows.len()
    );
    let mut items = vec![MenuItem::head(head)];
    for (index, completion) in open.rows.iter().enumerate() {
        let what = match completion.kind {
            signex_notebook::BlockCompletionKind::Timing => ids::NOTEBOOK_TAB_COMPLETION_TIMING,
            signex_notebook::BlockCompletionKind::Register => ids::NOTEBOOK_TAB_COMPLETION_REGISTER,
        };
        items.push(MenuItem::pick(
            user(format!("#{}", completion.function)),
            look.t(what),
            index == open.row,
            NotebookMsg::Timing(TimingMsg::CompletionAccepted {
                project_id: look.id,
                row: Some(index),
            }),
        ));
    }
    items.push(MenuItem::note(look.t(ids::NOTEBOOK_TAB_COMPLETION_KEYS)));
    crate::kit::menu(look.tokens, items, TS.body * COMPLETION_EMS)
}

/// The peek of a timing note under its line: red for a source that does
/// not read, amber for a block that is not drawn or a warning (Caner #3).
pub(super) fn note_peek<'a>(look: Look<'a>, note: &TimingNote) -> Element<'a, NotebookMsg> {
    let icon = if note.is_error() {
        crate::styles::DialogIcon::Error
    } else {
        crate::styles::DialogIcon::Warn
    };
    crate::kit::callout(look.tokens, icon, note.text(look.i18n))
}

/// A Problems strip row of a timing note: its place, then its text; a row
/// in the notebook file moves the cursor there.
pub(super) fn note_row<'a>(look: Look<'a>, note: &TimingNote) -> Element<'a, NotebookMsg> {
    let ink = if note.is_error() {
        ti(look.tokens.error)
    } else {
        ti(look.tokens.warning)
    };
    let at = t!(
        look.i18n,
        ids::NOTEBOOK_TAB_PROBLEM_AT,
        "file" => note.file.as_str(),
        "line" => note.line,
        "column" => note.column
    );
    let face = row![
        text(at)
            .size(TS.caption)
            .font(super::editor::mono())
            .color(ink)
            .boxed(),
        text(note.text(look.i18n)).size(TS.caption).boxed(),
    ]
    .spacing(SP.s);
    let in_main = note.file == MAIN_FILE && note.line > 0;
    button(face)
        .padding(iced::Padding::ZERO.left(SP.xs).right(SP.xs))
        .width(Length::Fill)
        .style(crate::styles::ghost_button(look.tokens))
        .on_press_maybe(in_main.then_some(NotebookMsg::LinePicked {
            project_id: look.id,
            line: note.line,
        }))
        .boxed()
}

/// The wavy underline under an error's column, `top` px down the code and
/// `left` px from its left edge; `advance` is one character's width.
pub(super) fn squiggle_at<'a>(
    look: Look<'a>,
    top: f32,
    left: f32,
    advance: f32,
) -> Element<'a, NotebookMsg> {
    let mark = crate::kit::squiggle(
        ti(look.tokens.error),
        advance * SQUIGGLE_CHARS,
        SQUIGGLE_HEIGHT,
    );
    column![
        Space::new().height(Length::Fixed((top - SQUIGGLE_HEIGHT).max(0.0))),
        row![Space::new().width(Length::Fixed(left.max(0.0))), mark],
    ]
    .boxed()
}

/// A timing figure's right-click menu (mockup row 230 state 8), at the
/// pointer on the page drawn at `scale`.
pub(super) fn figure_menu<'a>(
    look: Look<'a>,
    menu: &FigureMenu,
    scale: f32,
) -> Element<'a, NotebookMsg> {
    let id = look.id;
    let items = vec![
        MenuItem::row(
            look.t(ids::NOTEBOOK_TAB_TIMING_COPY_SVG),
            NotebookMsg::Timing(TimingMsg::CopySvgPicked { project_id: id }),
        ),
        MenuItem::row(
            look.t(ids::NOTEBOOK_TAB_TIMING_SAVE_SVG),
            NotebookMsg::Timing(TimingMsg::SaveSvgPicked { project_id: id }),
        ),
        MenuItem::row(
            look.t(ids::NOTEBOOK_TAB_TIMING_SHOW_IN_SOURCE),
            NotebookMsg::Timing(TimingMsg::ShowInSourcePicked { project_id: id }),
        ),
    ];
    let card = crate::kit::menu(look.tokens, items, TS.body * FIGURE_MENU_EMS);
    let left = menu.at.x as f32 * scale;
    let top = menu.at.y as f32 * scale;
    column![
        Space::new().height(Length::Fixed(top)),
        row![Space::new().width(Length::Fixed(left)), card],
    ]
    .boxed()
}
