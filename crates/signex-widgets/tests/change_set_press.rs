//! #3898: a row of `signex_widgets::cards::change_set` may carry a message
//! sent when the row itself is pressed. These tests build the whole change
//! set from outside the crate, lay it out on a real renderer and click it.

use std::rc::Rc;

use iced::advanced::Widget as _;
use iced::advanced::layout::Limits;
use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Shell, renderer};
use iced::{Element, Event, Font, Pixels, Point, Rectangle, Size, Vector, mouse};
use signex_i18n::UserText;
use signex_types::theme::{ThemeId, theme_tokens};
use signex_widgets::cards::{
    ActionOrder, ButtonFaces, ChangeGroup, ChangeKind, ChangeRow, ChangeSetOptions, KindMark,
    change_groups, change_set_with,
};
use signex_widgets::{Label, button};

const WINDOW: Size = Size::new(400.0, 200.0);
const BODY: f32 = 12.0;
/// The first row's messages: Keep, Undo and the row's own.
const KEEP: u8 = 4;
const UNDO: u8 = 5;
const SELECT: u8 = 9;
/// The column children of the card: the first row, a divider, the second.
const FIRST_ROW: usize = 0;
const SECOND_ROW: usize = 2;

fn sample(text: &str) -> Label<'static> {
    Label::from(UserText::new(text.to_owned()))
}

fn faces() -> ButtonFaces {
    ButtonFaces {
        primary: Rc::new(button::primary),
        secondary: Rc::new(button::secondary),
        danger: Rc::new(button::danger),
    }
}

fn renderer() -> iced::Renderer {
    iced::Renderer::Secondary(iced_vello_cpu::Renderer::new(renderer::Settings {
        font: Font::DEFAULT,
        text_size: Pixels(BODY),
        ..renderer::Settings::default()
    }))
}

/// Two rows; the first sends [`SELECT`] when pressed if `pressable`, the
/// second never does.
fn change_set_of(pressable: bool) -> Element<'static, u8> {
    change_set_with_options(pressable, ChangeSetOptions::default())
}

/// [`change_set_of`] drawn as `options` say.
fn change_set_with_options(pressable: bool, options: ChangeSetOptions) -> Element<'static, u8> {
    let first = ChangeRow::new(
        ChangeKind::Changed,
        sample("U2 moved"),
        (sample("Keep"), KEEP),
        (sample("Undo"), UNDO),
    );
    let first = if pressable {
        first.on_press(SELECT)
    } else {
        first
    };
    let second = ChangeRow::new(
        ChangeKind::Added,
        sample("C4 added"),
        (sample("Keep"), 6),
        (sample("Undo"), 7),
    );
    change_set_with(
        vec![first, second],
        &faces(),
        &theme_tokens(ThemeId::GraphiteLight),
        BODY,
        options,
    )
}

/// Two groups, `+1 ~1` and `−1`, as `options` say.
fn groups_with_options(options: ChangeSetOptions) -> Element<'static, u8> {
    let row = |kind| {
        ChangeRow::new(
            kind,
            sample("change"),
            (sample("Keep"), 6),
            (sample("Undo"), 7),
        )
    };
    change_groups(
        vec![
            ChangeGroup::new(
                sample("a.snxsch"),
                vec![row(ChangeKind::Added), row(ChangeKind::Changed)],
            ),
            ChangeGroup::new(sample("b.snxsch"), vec![row(ChangeKind::Removed)]),
        ],
        &faces(),
        &theme_tokens(ThemeId::GraphiteLight),
        BODY,
        options,
    )
}

fn lay_out(element: &mut Element<'static, u8>, renderer: &iced::Renderer) -> Tree {
    let mut tree = Tree::new(&*element);
    tree.diff(element);
    element.layout(&mut tree, renderer, &Limits::new(Size::ZERO, WINDOW));
    tree
}

/// Bounds of column child `index` of the card, in the window.
fn bounds_of(tree: &Tree, index: usize) -> Rectangle {
    let column = &tree.children[0];
    let child = &column.children[index];
    let origin = Point::ORIGIN + tree.translation + column.translation + child.translation;
    Rectangle::new(origin, child.size)
}

/// The column children's translations and sizes.
fn rows_of(tree: &Tree) -> Vec<(Vector, Size)> {
    tree.children[0]
        .children
        .iter()
        .map(|c| (c.translation, c.size))
        .collect()
}

/// Move to `at`, press and release the left button there; what was sent.
fn click(pressable: bool, at: impl Fn(&Tree) -> Point) -> Vec<u8> {
    click_in(change_set_of(pressable), at)
}

/// [`click`] on `element`, laid out in the window.
fn click_in(mut element: Element<'static, u8>, at: impl Fn(&Tree) -> Point) -> Vec<u8> {
    let renderer = renderer();
    let mut tree = lay_out(&mut element, &renderer);
    let at = at(&tree);
    let layout = Layout::new(tree.size);
    let cursor = mouse::Cursor::Available(at);
    let mut bus = Bus::new();
    for event in [
        mouse::Event::CursorMoved { position: at },
        mouse::Event::ButtonPressed(mouse::Button::Left),
        mouse::Event::ButtonReleased(mouse::Button::Left),
    ] {
        // One shell per event, as the runtime does: a captured press would
        // otherwise mask the release.
        let mut shell = Shell::new(&iced::window::Headless, Waker::noop(), &mut bus);
        element.update(
            &mut tree,
            &Event::Mouse(event),
            layout,
            cursor,
            &renderer,
            &mut shell,
            &Rectangle::with_size(WINDOW),
        );
    }
    bus.drain().map(|(message, _)| message).collect()
}

/// Over the label of column child `index`: past the kind mark, short of
/// the Keep and Undo buttons at the right.
fn on_the_label(index: usize) -> impl Fn(&Tree) -> Point {
    move |tree| {
        let b = bounds_of(tree, index);
        Point::new(b.x + b.width * 0.4, b.center_y())
    }
}

/// Over the Undo button, the last thing at the right of the first row.
fn on_undo(tree: &Tree) -> Point {
    let b = bounds_of(tree, FIRST_ROW);
    Point::new(b.x + b.width - 3.0, b.center_y())
}

#[test]
fn a_click_on_a_row_with_a_message_sends_it_once() {
    assert_eq!(click(true, on_the_label(FIRST_ROW)), [SELECT]);
}

#[test]
fn a_click_on_undo_sends_undo_only_not_the_rows_message() {
    assert_eq!(click(true, on_undo), [UNDO]);
}

#[test]
fn a_row_without_a_message_sends_nothing_and_its_buttons_still_work() {
    assert!(click(true, on_the_label(SECOND_ROW)).is_empty());
    assert!(click(false, on_the_label(FIRST_ROW)).is_empty());
    assert_eq!(click(false, on_undo), [UNDO]);
}

/// A message changes nothing in the layout: the card, each row and the
/// divider between them keep their places and sizes.
#[test]
fn a_message_leaves_the_card_laid_out_as_before() {
    let renderer = renderer();
    let mut plain = change_set_of(false);
    let plain = lay_out(&mut plain, &renderer);
    let mut pressable = change_set_of(true);
    let pressable = lay_out(&mut pressable, &renderer);
    assert_eq!(pressable.size, plain.size);
    assert_eq!(rows_of(&pressable), rows_of(&plain));
    assert_eq!(rows_of(&plain).len(), 3, "two rows and a divider");
}

/// Undo first puts Keep at the right end, where Undo was: the same press
/// point sends the other answer.
#[test]
fn undo_first_swaps_the_two_answers() {
    let undo_first = ChangeSetOptions::default().action_order(ActionOrder::UndoFirst);
    assert_eq!(
        click_in(change_set_with_options(false, undo_first), on_undo),
        [KEEP]
    );
    assert_eq!(
        click_in(
            change_set_with_options(false, ChangeSetOptions::default()),
            on_undo
        ),
        [UNDO]
    );
}

/// A kind sign in place of the mark keeps the card's geometry and the row's
/// own press.
#[test]
fn a_kind_sign_keeps_the_card_laid_out_as_before() {
    let renderer = renderer();
    let sign = ChangeSetOptions::default().kind_mark(KindMark::Sign);
    let mut boxed = change_set_with_options(true, ChangeSetOptions::default());
    let boxed = lay_out(&mut boxed, &renderer);
    let mut signed = change_set_with_options(true, sign);
    let signed = lay_out(&mut signed, &renderer);
    assert_eq!(signed.size, boxed.size);
    assert_eq!(rows_of(&signed), rows_of(&boxed));
    assert_eq!(
        click_in(change_set_with_options(true, sign), on_the_label(FIRST_ROW)),
        [SELECT]
    );
}

/// The widgets of a group header's row: the title, then one per count.
fn header_parts(options: ChangeSetOptions) -> usize {
    let renderer = renderer();
    let mut element = groups_with_options(options);
    let tree = lay_out(&mut element, &renderer);
    // The card's column, its first child (the header) and that one's row.
    tree.children[0].children[0].children[0].children.len()
}

#[test]
fn header_counts_add_one_widget_per_kind_the_group_holds() {
    assert_eq!(header_parts(ChangeSetOptions::default()), 1);
    assert_eq!(
        header_parts(ChangeSetOptions::default().header_counts(true)),
        3,
        "the title, `+1` and `~1`"
    );
}
