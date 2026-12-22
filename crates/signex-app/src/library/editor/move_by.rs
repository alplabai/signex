//! The "Move Selection By" dialog both library editors open: two typed mm
//! offsets, X and Y, then Cancel or Move. The footprint editor
//! (`footprint::move_by_modal`) and the symbol editor (#2602) each keep a
//! [`MoveByModal`] on their own state and map the card's [`MoveByEvent`]s
//! into their own messages.

use iced::widget::{Id, column, container, operation, row};
use iced::{Element, Font, Length, Task, Widget as _};
use signex_widgets::{text, text_input};

use signex_i18n::{I18n, MessageId, ids, t};
use signex_types::theme::ThemeTokens;

use crate::library::messages::LibraryMessage;
use crate::library::modal_chrome;
use crate::styles::{TextScale, ti};

/// Card width and label column, in body-text ems.
const CARD_EM: f32 = 21.0;
const LABEL_EM: f32 = 4.2;

/// The dialog's two erasable buffers (same pattern as `dimension_input`),
/// so typing "-" or "." mid-entry does not fight an f64 binding.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MoveByModal {
    pub dx_buf: String,
    pub dy_buf: String,
}

/// What Confirm on the [`MoveByModal`] should do with its buffers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MoveByInput {
    /// Both buffers are finite numbers, in mm.
    Offset(f64, f64),
    /// A buffer is not a number at all: nothing moves and the dialog closes.
    NotANumber,
    /// A buffer holds `nan` / `inf` / an overflow (#828), already reported
    /// to the Messages panel: nothing moves and the dialog stays open.
    Refused,
}

impl MoveByModal {
    /// Classify both buffers as mm. Both are read, so a refusal on either
    /// axis is reported, before anything moves.
    pub fn parsed(&self) -> MoveByInput {
        use crate::numeric_field::{FieldNumber, parse_named_field_number};
        let dx = parse_named_field_number("Move Selection By X", &self.dx_buf);
        let dy = parse_named_field_number("Move Selection By Y", &self.dy_buf);
        match (dx, dy) {
            (FieldNumber::Number(dx), FieldNumber::Number(dy)) => MoveByInput::Offset(dx, dy),
            (FieldNumber::Refused, _) | (_, FieldNumber::Refused) => MoveByInput::Refused,
            _ => MoveByInput::NotANumber,
        }
    }
}

/// What the card reports.
#[derive(Debug, Clone, PartialEq)]
pub enum MoveByEvent {
    XEdited(String),
    YEdited(String),
    Confirmed,
    Cancelled,
}

/// Focus the X field `x_field` and select its text: the task an editor's
/// dispatcher returns when the dialog opens.
pub fn focus_x_field<T: 'static>(x_field: &'static str) -> Task<T> {
    Task::batch([
        operation::focus(Id::new(x_field)),
        operation::text_input::select_all(Id::new(x_field)),
    ])
}

/// The dialog card for `modal` at `scale`, its X field named `x_field`;
/// `wrap` turns what the card reports into the editor's own message.
pub fn view_card<'a>(
    modal: &'a MoveByModal,
    x_field: &'static str,
    wrap: impl Fn(MoveByEvent) -> LibraryMessage + Clone + 'a,
    (tokens, i18n): (&'a ThemeTokens, &I18n),
    scale: TextScale,
) -> Element<'a, LibraryMessage> {
    let (ts, sp) = (scale.type_scale, scale.spacing);
    let text_muted = ti(tokens.text_secondary);

    let header = modal_chrome::header(
        &i18n.message_plain(ids::DIALOG_MOVE_BY_TITLE, &[]),
        wrap(MoveByEvent::Cancelled),
        false,
        tokens,
    );

    let field = |label: MessageId,
                 value: &'a str,
                 id: Option<&'static str>,
                 ctor: fn(String) -> MoveByEvent|
     -> Element<'a, LibraryMessage> {
        let on_input = wrap.clone();
        let mut input = text_input(t!(i18n, ids::PLACEHOLDER_MOVE_OFFSET), value)
            .style(crate::panels::form_look::text_input_style)
            .font(Font::MONOSPACE)
            .size(ts.body)
            .padding([sp.xs, sp.s])
            .width(Length::Fill)
            .on_input(move |s| on_input(ctor(s)))
            .on_submit(wrap(MoveByEvent::Confirmed));
        if let Some(id) = id {
            input = input.id(Id::new(id));
        }
        row![
            container(text(t!(i18n, label)).size(ts.body).color(text_muted))
                .width(Length::Fixed(ts.body * LABEL_EM)),
            // An offset in mm: the keypad's decimal key types `.` on a comma
            // layout too (#2182).
            signex_widgets::numpad_point::numpad_point(input.boxed()),
        ]
        .spacing(sp.s)
        .align_y(iced::Alignment::Center)
        .boxed()
    };

    let body = column![
        field(
            ids::DIALOG_MOVE_BY_X,
            &modal.dx_buf,
            Some(x_field),
            MoveByEvent::XEdited,
        ),
        field(
            ids::DIALOG_MOVE_BY_Y,
            &modal.dy_buf,
            None,
            MoveByEvent::YEdited,
        ),
    ]
    .spacing(sp.s);

    let footer = modal_chrome::footer_strip(
        Vec::new(),
        vec![
            modal_chrome::cancel_btn(
                t!(i18n, ids::DIALOG_BUTTON_CANCEL),
                wrap(MoveByEvent::Cancelled),
                tokens,
            ),
            modal_chrome::primary_btn(
                t!(i18n, ids::DIALOG_BUTTON_MOVE),
                wrap(MoveByEvent::Confirmed),
                tokens,
            ),
        ],
        tokens,
    );

    container(
        column![header, container(body).padding(sp.l), footer]
            .width(Length::Fixed(ts.body * CARD_EM)),
    )
    .style(crate::styles::modal_card(tokens))
    .clip(true)
    .boxed()
}

#[cfg(test)]
mod tests {
    /// The dialog's fixed text comes from the catalog.
    #[test]
    fn move_by_text_reads_from_the_catalog() {
        let en = signex_i18n::I18n::en_us_ref();
        let text = |id| en.message_plain(id, &[]);
        assert_eq!(
            text(signex_i18n::ids::DIALOG_MOVE_BY_TITLE),
            "Move Selection By"
        );
        assert_eq!(text(signex_i18n::ids::DIALOG_MOVE_BY_X), "X (mm)");
        assert_eq!(text(signex_i18n::ids::DIALOG_MOVE_BY_Y), "Y (mm)");
        assert_eq!(text(signex_i18n::ids::DIALOG_BUTTON_MOVE), "Move");
    }

    /// The footprint message the keypad's decimal key sends on a comma
    /// layout from the footprint editor's dialog field showing `shown`
    /// (#2182).
    fn keypad_decimal_sent(shown: &str) -> Vec<crate::library::messages::FootprintEditorMsg> {
        use crate::library::messages::{LibraryMessage, PrimitiveEdit};
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("t"));
        let mut editor =
            crate::app::FootprintDocument::new(std::path::PathBuf::from("t.snxfpt"), file);
        editor.gui.state.move_by_modal = Some(super::MoveByModal {
            dx_buf: "77".into(),
            dy_buf: "78".into(),
        });
        let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
        let i18n = signex_i18n::I18n::en_us_ref();
        let card = || {
            crate::library::editor::footprint::move_by_modal::view_move_by_modal(
                &editor,
                &tokens,
                i18n,
                crate::styles::TextScale::DEFAULT,
            )
            .expect("the dialog is open")
        };
        crate::keypad_probe::keypad_decimal_in(card, iced::Size::new(600.0, 400.0), shown)
            .into_iter()
            .filter_map(|m| match m {
                LibraryMessage::PrimitiveEditorEvent {
                    msg: PrimitiveEdit::Footprint(msg),
                    ..
                } => Some(msg),
                _ => None,
            })
            .collect()
    }

    /// #2182: on a comma layout the keypad's decimal key types `.` in X.
    #[test]
    fn the_keypad_decimal_key_types_a_point_in_x() {
        use crate::library::messages::FootprintEditorMsg;
        let typed = crate::keypad_probe::last_typed(keypad_decimal_sent("77"), |m| match m {
            FootprintEditorMsg::MoveBySetX(text) => Some(text),
            _ => None,
        });
        assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
    }

    /// #2182: on a comma layout the keypad's decimal key types `.` in Y.
    #[test]
    fn the_keypad_decimal_key_types_a_point_in_y() {
        use crate::library::messages::FootprintEditorMsg;
        let typed = crate::keypad_probe::last_typed(keypad_decimal_sent("78"), |m| match m {
            FootprintEditorMsg::MoveBySetY(text) => Some(text),
            _ => None,
        });
        assert!(typed.contains('.') && !typed.contains(','), "{typed:?}");
    }
}
