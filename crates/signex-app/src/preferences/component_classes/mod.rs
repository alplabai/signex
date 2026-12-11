//! Library ▸ Component Classes page: the classes every new library starts
//! with (`prefs.json::component_classes`). Edits land on the draft list and
//! are kept by Save; this page's own view state (filter, drag, hover, the
//! pending Reset and the row Add Class appended) is [`ClassesViewState`].

mod rules;
mod table;

pub(crate) use rules::saved_classes;

use iced::widget::{Space, container, mouse_area, row};
use iced::{Element, Length, Padding, Widget as _};
use signex_i18n::{I18n, MessageId, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::setting_row;
use super::{PrefMsg, PrefNav, PrefsView};
use crate::kit::surface;
use crate::styles::{
    DialogButtonKind, Radii, Spacing, TypeScale, dialog_button, ti, tokens::resolve,
};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Width of the filter field in the toolbar: 240 px at the 12 px body.
const FILTER_W: f32 = TS.body * 20.0;

/// View state of the Component Classes page. Reset to its default whenever
/// Preferences opens; never saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClassesViewState {
    /// Text of the filter field. It narrows the rows shown, never the list.
    pub filter: String,
    /// Reset to Defaults… was pressed and waits for its confirmation.
    pub reset_pending: bool,
    /// Index of the row whose grip is being dragged.
    pub dragging: Option<usize>,
    /// Index of the row under the pointer: its × shows, and during a drag
    /// it is the drop target.
    pub hovered: Option<usize>,
    /// Index of the row Add Class appended: marked by a "new" pill until
    /// the list is saved.
    pub new_row: Option<usize>,
}

impl ClassesViewState {
    /// Widget id of the key field of the row Add Class appended.
    pub fn new_key_input_id() -> iced::widget::Id {
        iced::widget::Id::new("signex.preferences.classes.new_key")
    }

    /// Widget id of the table's scroller, scrolled to the end on Add Class.
    pub fn table_scroll_id() -> iced::widget::Id {
        iced::widget::Id::new("signex.preferences.classes.table")
    }

    /// Row `from` was moved to `to`: the drag is over and the new row keeps
    /// its marker.
    pub fn row_moved(&mut self, from: usize, to: usize) {
        self.dragging = None;
        self.hovered = None;
        self.new_row = self.new_row.map(|row| rules::follow_move(row, from, to));
    }

    /// The key row `index` takes when its label becomes `label`: the row Add
    /// Class appended keeps a key generated from its label (lower snake
    /// case) until the key is typed by hand (mockup row 150). `None` keeps
    /// the key as it is.
    pub fn generated_key(
        &self,
        index: usize,
        entry: &crate::fonts::ComponentClassEntry,
        label: &str,
    ) -> Option<String> {
        (self.new_row == Some(index) && rules::key_follows_label(entry))
            .then(|| rules::key_from_label(label))
    }

    /// Row `index` was removed: indices after it shift up by one.
    pub fn row_removed(&mut self, index: usize) {
        self.dragging = None;
        self.hovered = None;
        self.new_row = self
            .new_row
            .and_then(|row| rules::follow_remove(row, index));
    }
}

/// Messages of the Component Classes page's own view state. Key edits stay
/// on `PrefMsg::ComponentClassEditKey`; a label edit comes here first, so
/// the new row's generated key can follow it.
#[derive(Debug, Clone, PartialEq)]
pub enum ClassesViewMsg {
    /// The filter text changed.
    FilterChanged(String),
    /// The label of row `index` was edited.
    LabelEdited { index: usize, label: String },
    /// "+ Add Class" was pressed: a row is appended and its key focused.
    AddRequested,
    /// "Reset to Defaults…" was pressed: the confirmation shows.
    ResetRequested,
    /// The Reset confirmation was accepted: the list becomes the defaults.
    ResetConfirmed,
    /// The Reset confirmation was dismissed: nothing changes.
    ResetCancelled,
    /// The × of a row was pressed.
    RemoveRequested(usize),
    /// The pointer entered a row.
    RowEntered(usize),
    /// The pointer left a row.
    RowLeft(usize),
    /// The grip of a row was pressed: a drag began.
    DragStarted(usize),
    /// The drag was released over row `to`: row `from` takes its place.
    RowMoved { from: usize, to: usize },
    /// The mouse button was released anywhere on the page: the drag ends.
    DragEnded,
}

fn classes_msg(msg: ClassesViewMsg) -> PrefMsg {
    PrefMsg::ClassesView(msg)
}

/// The page: heading, toolbar, the Reset confirmation while it is asked,
/// and the table.
pub(super) fn content_component_classes<'a>(v: PrefsView<'a>) -> Element<'a, PrefMsg> {
    let (i18n, tokens, classes, view) = (
        v.i18n,
        v.panel_tokens,
        v.draft_component_classes,
        v.classes_view,
    );
    let unsaved = v.dirty_pages.contains(&PrefNav::ComponentClasses);
    let mut items = vec![
        setting_row::page_heading(
            t!(i18n, ids::PREFERENCES_CLASSES_TITLE),
            t!(i18n, ids::PREFERENCES_CLASSES_HELP),
            tokens,
        ),
        toolbar(classes.len(), &view.filter, tokens, i18n),
    ];
    if view.reset_pending {
        items.push(reset_confirmation(classes.len(), tokens, i18n));
    }
    items.push(table::table(classes, view, unsaved, tokens, i18n));
    // A release anywhere on the page ends a drag; one over a row has already
    // moved it there. Always a mouse area, so the tree keeps its shape (and
    // a field its focus) when a drag starts.
    let mut area = mouse_area(setting_row::page(items));
    if view.dragging.is_some() {
        area = area.on_release(classes_msg(ClassesViewMsg::DragEnded));
    }
    area.boxed()
}

/// Filter field, class count, then Reset to Defaults… and + Add Class at
/// the right end.
fn toolbar<'a>(
    count: usize,
    filter: &'a str,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, PrefMsg> {
    // `.btn.sm`: 22 px high, content width, like the mockup's toolbar.
    let small = crate::kit::button::size(true);
    let action = |label: MessageId, msg: ClassesViewMsg, ghost: bool| {
        let look = button(crate::kit::button::centred(
            text(t!(i18n, label)).size(TS.caption),
        ))
        .height(small.height)
        .padding(small.padding)
        .on_press(classes_msg(msg));
        if ghost {
            look.style(crate::kit::button::ghost(tokens))
        } else {
            look.style(crate::kit::button::small(tokens))
        }
    };
    // 12 px under the intro (4 px already in its padding), 8 px above the table.
    let bar = row![
        container(crate::kit::search_field(
            tokens,
            t!(i18n, ids::PREFERENCES_CLASSES_FILTER),
            filter,
            |q| classes_msg(ClassesViewMsg::FilterChanged(q)),
            None,
        ))
        .width(FILTER_W),
        text(t!(i18n, ids::PREFERENCES_CLASSES_COUNT, "count" => count))
            .size(TS.caption)
            .color(resolve(tokens).ink3),
        Space::new().width(Length::Fill),
        action(
            ids::PREFERENCES_CLASSES_RESET,
            ClassesViewMsg::ResetRequested,
            true
        ),
        action(
            ids::PREFERENCES_CLASSES_ADD,
            ClassesViewMsg::AddRequested,
            false
        ),
    ]
    .spacing(SP.m)
    .align_y(iced::Alignment::Center);
    container(bar)
        .padding(Padding {
            top: SP.m,
            bottom: SP.m,
            ..Padding::ZERO
        })
        .boxed()
}

/// The inline confirmation Reset to Defaults… asks before replacing the list.
fn reset_confirmation<'a>(count: usize, tokens: &ThemeTokens, i18n: &I18n) -> Element<'a, PrefMsg> {
    let (fill, line) = (resolve(tokens).warn_soft, ti(tokens.warning));
    let question = t!(
        i18n,
        ids::PREFERENCES_CLASSES_RESET_CONFIRM,
        "count" => count,
        "defaults" => crate::fonts::DEFAULT_COMPONENT_CLASSES.len()
    );
    container(
        row![
            text(question).size(TS.body).width(Length::Fill),
            dialog_button(
                t!(i18n, ids::DIALOG_BUTTON_CANCEL),
                DialogButtonKind::Secondary,
                Some(classes_msg(ClassesViewMsg::ResetCancelled)),
                tokens,
            ),
            dialog_button(
                t!(i18n, ids::PREFERENCES_CLASSES_RESET_CONFIRM_YES),
                DialogButtonKind::Danger,
                Some(classes_msg(ClassesViewMsg::ResetConfirmed)),
                tokens,
            ),
        ]
        .spacing(SP.m)
        .align_y(iced::Alignment::Center),
    )
    .padding([SP.m, SP.l])
    .width(Length::Fill)
    .style(surface::framed(Some(fill), line, Radii::GRAPHITE.card))
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, frame_around, lay_out_frames, lay_out_texts, root_size};
    use signex_types::theme::{ThemeId, theme_tokens};

    /// Mockup row 150: the toolbar is a 26 px filter beside 22 px small
    /// buttons, 8 px apart, 8 px under the heading's padding and 8 px above
    /// the table.
    #[test]
    fn the_toolbar_is_a_26_px_filter_beside_22_px_buttons_with_8_px_around() {
        let i18n = I18n::en_us();
        let window = iced::Size::new(900.0, 400.0);
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            let bar = || toolbar(12, "", &tokens, &i18n);
            let size = root_size(bar(), window);
            let tall = crate::kit::metrics::FIELD_HEIGHT;
            assert!(
                (size.height - (tall + 2.0 * SP.m)).abs() < 0.5,
                "{id:?}: {size:?} is not the 26 px filter plus 8 px above and below"
            );

            let texts = lay_out_texts(bar(), window);
            let reset = find(
                &texts,
                &t!(i18n, ids::PREFERENCES_CLASSES_RESET).into_string(),
            );
            let add = find(
                &texts,
                &t!(i18n, ids::PREFERENCES_CLASSES_ADD).into_string(),
            );
            let button_h = crate::kit::metrics::BUTTON_SMALL_HEIGHT;
            let frames = lay_out_frames(bar(), window);
            for label in [reset, add] {
                // The label is centred in a small button and fits within it
                // (#3844: the label box is one line tall, not the button's).
                let button = frame_around(&frames, label.bounds);
                assert!(
                    (button.height - button_h).abs() < 0.5,
                    "{id:?}: {button:?} around {label:?}"
                );
                assert!(
                    (label.bounds.center_y() - button.center_y()).abs() <= 1.0
                        && label.bounds.y >= button.y
                        && label.bounds.y + label.bounds.height <= button.y + button.height,
                    "{id:?}: {label:?} is not centred in {button:?}"
                );
                // Centred in the 26 px band, so a 22 px button fits in it.
                let mid = SP.m + tall / 2.0;
                assert!(
                    (label.bounds.center_y() - mid).abs() < 1.0,
                    "{id:?}: {label:?}"
                );
            }
            // Text to text: both buttons' side padding and the 8 px gap.
            let pad = crate::kit::metrics::BUTTON_SMALL_PAD_X;
            let gap = add.bounds.x - (reset.bounds.x + reset.bounds.width);
            assert!(
                (gap - (2.0 * pad + SP.m)).abs() < 1.0,
                "{id:?}: the buttons are {gap} px apart"
            );
        }
    }

    /// Mockup row 150: the help says the list only seeds new libraries, so
    /// removing a class here leaves existing libraries as they are.
    #[test]
    fn the_help_says_the_list_is_a_seed_for_new_libraries() {
        let help = I18n::en_us_ref().message_plain(ids::PREFERENCES_CLASSES_HELP, &[]);
        assert!(help.contains("seed list for new libraries"), "{help}");
        assert!(
            help.contains("removing a class here does not change existing libraries"),
            "{help}"
        );
    }

    #[test]
    fn only_the_added_row_generates_its_key() {
        let view = ClassesViewState {
            new_row: Some(1),
            ..ClassesViewState::default()
        };
        let blank = crate::fonts::ComponentClassEntry {
            key: String::new(),
            label: String::new(),
        };
        assert_eq!(
            view.generated_key(1, &blank, "Hall sensor"),
            Some("hall_sensor".to_owned())
        );
        assert_eq!(view.generated_key(0, &blank, "Hall sensor"), None);
    }
}
