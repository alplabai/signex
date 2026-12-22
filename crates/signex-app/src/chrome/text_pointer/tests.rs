//! The text pointer (#4194): its picture, the setting it follows, the
//! cursors made per pixel size and the wrapper that shows them.

use std::collections::BTreeSet;

use iced::advanced::layout::Limits;
use iced::advanced::overlay::Group;
use iced::advanced::widget::Tree;
use iced::advanced::{Layout, Widget as _};
use iced::mouse::{Cursor, Interaction};
use iced::widget::{Column, Widget as _, container, text_editor};
use iced::window::cursor;
use iced::{Element, Point, Rectangle, Size, Vector};
use signex_i18n::UserText;
use signex_widgets::text_input;

use super::image::{self, Beam, CLEAR, DARK, LIGHT, PointerImage};
use super::source::{
    DEFAULT_BASE_PX, PointerSource, RawRead, STATUS_FILE_NOT_FOUND, STATUS_SUCCESS, read_verdict,
};
use super::{TextPointer, TextPointerMsg, pixel_size, remap, with_text_pointer};
use crate::app::{Message, Signex, WindowKind, WindowMsg};
use crate::layout_probe::headless_renderer;
use crate::panels::field_dropdown::FieldDropdown;

/// Display scales Windows offers, the odd ones included.
const SCALES: [f32; 8] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0];

const OURS: PointerSource = PointerSource::Ours {
    base_px: DEFAULT_BASE_PX,
};

fn pixel(image: &PointerImage, x: u16, y: u16) -> [u8; 4] {
    let at = (usize::from(y) * usize::from(image.size) + usize::from(x)) * 4;
    [
        image.rgba[at],
        image.rgba[at + 1],
        image.rgba[at + 2],
        image.rgba[at + 3],
    ]
}

/// The left, top, width and height of the dark pixels.
fn dark_box(image: &PointerImage) -> (u16, u16, u16, u16) {
    let mut dark = (0..image.size)
        .flat_map(|y| (0..image.size).map(move |x| (x, y)))
        .filter(|&(x, y)| pixel(image, x, y) == DARK)
        .peekable();
    let first = *dark.peek().expect("the image has dark pixels");
    let (mut left, mut top, mut right, mut bottom) = (first.0, first.1, first.0, first.1);
    for (x, y) in dark {
        (left, top) = (left.min(x), top.min(y));
        (right, bottom) = (right.max(x), bottom.max(y));
    }
    (left, top, right - left + 1, bottom - top + 1)
}

/// Fails before #4194: there was no picture of our own (`image::draw`).
#[test]
fn the_image_is_sharp_and_in_proportion_at_every_scale() {
    for scale in SCALES {
        let size = pixel_size(DEFAULT_BASE_PX, scale);
        let image = image::draw(size);
        assert_eq!(image.size, size, "{scale}");
        assert_eq!(image.rgba.len(), usize::from(size).pow(2) * 4, "{scale}");
        for colour in image.rgba.as_chunks::<4>().0 {
            assert!(
                [DARK, LIGHT, CLEAR].iter().any(|exact| exact == colour),
                "{scale}: a blended pixel {colour:?}"
            );
        }
        let unit = f32::from(size) / 32.0;
        let (_, _, width, height) = dark_box(&image);
        assert!(
            (f32::from(height) - 18.0 * unit).abs() <= 1.0,
            "{scale}: {height} px tall"
        );
        assert!(
            (f32::from(width) - 7.0 * unit).abs() <= 1.0,
            "{scale}: serifs {width} px wide"
        );
        let beam = Beam::for_size(size);
        let near_unit = |px: u16| (f32::from(px) - unit).abs() <= 0.5;
        assert!(near_unit(beam.stem), "{scale}: stem of {beam:?}");
        assert!(near_unit(beam.outline), "{scale}: outline of {beam:?}");
    }
}

/// Fails before #4194: there was no picture of our own.
#[test]
fn the_image_has_a_dark_stem_with_a_light_outline_and_clear_corners() {
    for scale in [1.0, 1.5, 2.0] {
        let size = pixel_size(DEFAULT_BASE_PX, scale);
        let image = image::draw(size);
        let beam = Beam::for_size(size);
        let (x, y) = image.hotspot;
        let at = |x: u16| pixel(&image, x, y);
        assert_eq!(at(x), DARK, "{scale}: the stem at the hotspot");
        assert_eq!(at(beam.left - 1), LIGHT, "{scale}: left of the stem");
        assert_eq!(at(beam.left + beam.stem), LIGHT, "{scale}: right of it");
        let past_outline = beam.left - beam.outline - 1;
        assert_eq!(at(past_outline), CLEAR, "{scale}: past the outline");
        let far = size - 1;
        for (cx, cy) in [(0, 0), (far, 0), (0, far), (far, far)] {
            let corner = pixel(&image, cx, cy);
            assert_eq!(corner, CLEAR, "{scale}: corner ({cx}, {cy})");
        }
        // The hotspot is the middle of the ink, within half a pixel.
        let (left, top, width, height) = dark_box(&image);
        let middle = |start: u16, span: u16| f32::from(start) + f32::from(span) / 2.0 - 0.5;
        let near = |px: u16, mid: f32| (f32::from(px) - mid).abs() <= 0.5;
        assert!(near(x, middle(left, width)), "{scale}: hotspot x {x}");
        assert!(near(y, middle(top, height)), "{scale}: hotspot y {y}");
    }
}

/// Fails before #4194: no `pixel_size`.
#[test]
fn the_pixel_size_follows_the_window_scale() {
    let sizes = SCALES.map(|scale| pixel_size(DEFAULT_BASE_PX, scale));
    assert_eq!(sizes, [32, 40, 48, 56, 64, 72, 80, 96]);
    assert_eq!(pixel_size(48, 1.5), 72, "a larger base size");
    assert_eq!(pixel_size(DEFAULT_BASE_PX, f32::NAN), 32);
    assert_eq!(pixel_size(DEFAULT_BASE_PX, 0.0), 32);
    assert_eq!(pixel_size(DEFAULT_BASE_PX, 40.0), image::MAX_PX);
}

/// Fails before #4194: no `remap`.
#[test]
fn text_alone_becomes_the_custom_pointer() {
    let id = cursor::Id::unique();
    assert_eq!(remap(Interaction::Text, Some(id)), Interaction::Custom(id));
    let other = cursor::Id::unique();
    for asked in [
        Interaction::None,
        Interaction::Idle,
        Interaction::Pointer,
        Interaction::Grab,
        Interaction::Grabbing,
        Interaction::Crosshair,
        Interaction::Move,
        Interaction::NotAllowed,
        Interaction::Hidden,
        Interaction::ResizingHorizontally,
        Interaction::Custom(other),
    ] {
        assert_eq!(remap(asked, Some(id)), asked);
    }
}

/// Fails before #4194: no `remap`.
#[test]
fn with_no_cursor_text_stays_text() {
    assert_eq!(remap(Interaction::Text, None), Interaction::Text);
}

/// Fails before #4194: no `PointerSource`.
#[test]
fn an_empty_or_missing_ibeam_means_ours() {
    for ibeam in [None, Some(""), Some("   ")] {
        assert_eq!(PointerSource::from_settings(ibeam, None), OURS, "{ibeam:?}");
    }
}

/// Fails before #4194: no `PointerSource`.
#[test]
fn a_set_ibeam_keeps_the_system_pointer() {
    for ibeam in [
        r"%SystemRoot%\cursors\beam_r.cur",
        r"C:\Users\person\AppData\Local\Microsoft\Windows\Cursors\beam_eoa.cur",
    ] {
        assert_eq!(
            PointerSource::from_settings(Some(ibeam), Some(48)),
            PointerSource::System
        );
    }
}

/// Fails before #4194: no `PointerSource`.
#[test]
fn the_base_size_is_cursor_base_size_or_32() {
    let base = |raw| match PointerSource::from_settings(None, raw) {
        PointerSource::Ours { base_px } => base_px,
        PointerSource::System => panic!("no IBeam keeps ours"),
    };
    assert_eq!(base(None), 32);
    assert_eq!(base(Some(0)), 32);
    assert_eq!(base(Some(48)), 48);
    assert_eq!(base(Some(4)), image::MIN_PX);
    assert_eq!(base(Some(10_000)), image::MAX_PX);
}

/// A failed `IBeam` read was taken for a missing one, turning ours on over
/// a pointer the person may have set; only "not found" means missing.
#[test]
fn only_a_missing_value_reads_as_missing() {
    let found = (STATUS_SUCCESS, Some(String::from("beam.cur")));
    assert_eq!(read_verdict(found), Ok(Some(String::from("beam.cur"))));
    let missing: RawRead<String> = (STATUS_FILE_NOT_FOUND, None);
    assert_eq!(read_verdict(missing), Ok(None));
    for failed in [5, 234, 1018] {
        // Access denied, more data (after the retry), key deleted.
        let raw: RawRead<String> = (failed, None);
        assert_eq!(read_verdict(raw), Err(failed));
    }
}

/// An `IBeam` read that failed keeps the system pointer; a failed
/// `CursorBaseSize` read draws ours at 32 px.
#[test]
fn an_unreadable_ibeam_keeps_the_system_pointer() {
    let (base, system) = (Ok(Some(48)), PointerSource::System);
    assert_eq!(PointerSource::from_reads(Err(5), base), system);
    assert_eq!(PointerSource::from_reads(Ok(None), Err(5)), OURS);
    let ours_at_48 = PointerSource::Ours { base_px: 48 };
    assert_eq!(PointerSource::from_reads(Ok(None), base), ours_at_48);
    let own = Ok(Some(String::from(r"C:\cursors\beam.cur")));
    assert_eq!(PointerSource::from_reads(own, base), system);
}

/// Fails before #4194: no `source::read` / `read_source`.
#[cfg(not(windows))]
#[test]
fn off_windows_the_system_pointer_stays() {
    assert_eq!(super::source::read(), PointerSource::System);
    assert_eq!(super::read_source().units(), 0);
}

/// How many cursors the read of `source` asks for with windows at `scales`.
fn read(pointer: &mut TextPointer, source: PointerSource, scales: &[f32]) -> usize {
    let answer = TextPointerMsg::SourceRead(Ok(source));
    pointer.update(answer, scales.iter().copied()).units()
}

/// Fails before #4194: no `TextPointer`.
#[test]
fn one_cursor_is_created_per_distinct_size() {
    let mut pointer = TextPointer::default();
    assert_eq!(read(&mut pointer, OURS, &[1.0, 1.5, 1.0, 2.0]), 3);
    assert_eq!(pointer.requested, BTreeSet::from([32, 48, 64]));
}

/// Fails before #4194: no `TextPointer`.
#[test]
fn a_repeat_scale_creates_no_second_cursor() {
    let mut pointer = TextPointer::default();
    assert_eq!(read(&mut pointer, OURS, &[]), 0);
    assert_eq!(pointer.create_for([1.25]).units(), 1);
    assert_eq!(pointer.create_for([1.25]).units(), 0, "asked for already");
    let made = cursor::Id::unique();
    let created = TextPointerMsg::CursorCreated { size: 40, id: made };
    let _ = pointer.update(created, std::iter::empty());
    assert_eq!(pointer.create_for([1.25, 1.25]).units(), 0, "made already");
    assert_eq!(pointer.cursor_for(1.25), Some(made));
}

/// Fails before #4194: no `TextPointer`.
#[test]
fn a_scale_seen_before_the_setting_is_read_gets_its_cursor_then() {
    let mut pointer = TextPointer::default();
    assert_eq!(pointer.create_for([1.5]).units(), 0, "unread: nothing yet");
    assert_eq!(read(&mut pointer, OURS, &[1.5]), 1);
}

/// Fails before #4194: no `TextPointer`.
#[test]
fn the_system_pointer_creates_nothing() {
    let reads = [Ok(PointerSource::System), Err(String::from("failed"))];
    for answer in reads {
        let mut pointer = TextPointer::default();
        let task = pointer.update(TextPointerMsg::SourceRead(answer), [1.0, 2.0]);
        assert_eq!(task.units(), 0);
        assert_eq!(pointer.cursor_for(1.0), None);
    }
}

/// Fails before #4194: no `TextPointer`.
#[test]
fn until_the_cursor_is_made_the_system_pointer_stays() {
    let mut pointer = TextPointer::default();
    assert_eq!(read(&mut pointer, OURS, &[1.0]), 1);
    assert_eq!(pointer.cursor_for(1.0), None);
}

fn pointer_message(msg: TextPointerMsg) -> Message {
    Message::Window(WindowMsg::TextPointer(msg))
}

/// Fails before #4194: no `WindowMsg::TextPointer` or `text_pointer_for`.
#[test]
fn two_windows_at_one_scale_share_a_cursor() {
    let (mut app, _boot) = Signex::new();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    let tab = iced::window::Id::unique();
    app.ui_state.windows.insert(
        tab,
        WindowKind::UndockedTab {
            path: std::path::PathBuf::from("sheet.snxsch"),
            title: String::new(),
        },
    );
    let _ = app.update(pointer_message(TextPointerMsg::SourceRead(Ok(OURS))));
    for window in [main, tab] {
        let _ = app.update(Message::Window(WindowMsg::WindowScaleChanged(window, 1.5)));
    }
    assert_eq!(app.ui_state.text_pointer.requested, BTreeSet::from([48]));
    assert_eq!(app.ui_state.text_pointer_for(main), None, "not made yet");
    let made = cursor::Id::unique();
    let _ = app.update(pointer_message(TextPointerMsg::CursorCreated {
        size: 48,
        id: made,
    }));
    assert_eq!(app.ui_state.text_pointer_for(main), Some(made));
    assert_eq!(app.ui_state.text_pointer_for(tab), Some(made));
    let unmeasured = iced::window::Id::unique();
    assert_eq!(app.ui_state.text_pointer_for(unmeasured), None);
}

pub(super) const WINDOW: Size = Size::new(800.0, 600.0);

/// The pointer `element` asks for at `at`, picked as the runtime picks it:
/// its overlays' (nested ones included) through the fork's `overlay::Group`,
/// else, when they ask for none, its own.
pub(super) fn interaction_at<M>(mut element: Element<'_, M>, at: Point) -> Interaction {
    let renderer = headless_renderer();
    let mut tree = Tree::new(&element);
    tree.diff(&mut element);
    element.layout(&mut tree, &renderer, &Limits::new(Size::ZERO, WINDOW));
    let layout = Layout::new(tree.size);
    let view = Rectangle::with_size(WINDOW);
    let cursor = Cursor::Available(at);
    let from_overlays = {
        let overlays = element.overlay(&mut tree, layout, &renderer, &view, Vector::ZERO, WINDOW);
        if overlays.is_empty() {
            Interaction::None
        } else {
            Group::new(overlays).mouse_interaction(cursor, &renderer)
        }
    };
    if from_overlays != Interaction::None {
        return from_overlays;
    }
    element.mouse_interaction(&tree, layout, cursor, &view, &renderer)
}

pub(super) fn input<'a>() -> Element<'a, ()> {
    text_input(UserText::new(String::new()), "")
        .on_input(|_| ())
        .width(200.0)
        .boxed()
}

fn editor(content: &text_editor::Content) -> Element<'_, ()> {
    text_editor(content)
        .on_action(|_| ())
        .width(200.0)
        .height(60.0)
        .boxed()
}

/// Fails before #4194: no `with_text_pointer`.
#[test]
fn a_text_input_under_the_wrapper_asks_for_the_custom_pointer() {
    let id = cursor::Id::unique();
    let at = Point::new(20.0, 8.0);
    let own = interaction_at(input(), at);
    assert_eq!(own, Interaction::Text, "the input's own ask");
    assert_eq!(
        interaction_at(with_text_pointer(input(), Some(id)), at),
        Interaction::Custom(id)
    );
    assert_eq!(
        interaction_at(with_text_pointer(input(), None), at),
        Interaction::Text,
        "no cursor yet: the system's"
    );
    let content = text_editor::Content::new();
    assert_eq!(interaction_at(editor(&content), at), Interaction::Text);
    assert_eq!(
        interaction_at(with_text_pointer(editor(&content), Some(id)), at),
        Interaction::Custom(id)
    );
}

/// A field 300 x 20 px with a text input floating under it.
pub(super) fn dropdown<'a>() -> Element<'a, ()> {
    let field = container(Column::<Element<'a, ()>>::new())
        .width(300.0)
        .height(20.0);
    FieldDropdown::new(field.boxed(), input(), 4.0).boxed()
}

/// The first point under the 20 px field of [`dropdown`] where `make()`
/// asks for the text pointer: every 10 px across, every 1 px down from 4 px
/// under the field.
pub(super) fn text_point_under_field(make: impl Fn() -> Element<'static, ()>) -> Point {
    let rows = 0..60u16;
    let cells = rows.flat_map(|row| (0..40u16).map(move |col| (col, row)));
    cells
        .map(|(col, row)| Point::new(f32::from(col) * 10.0, 24.0 + f32::from(row)))
        .find(|&at| interaction_at(make(), at) == Interaction::Text)
        .expect("the floating input asks for the text pointer under the field")
}

/// Fails before #4194: no `with_text_pointer`; a wrapper that only changed
/// the root's pointer would leave the floating input's `Text`.
#[test]
fn a_text_input_in_an_overlay_asks_for_the_custom_pointer() {
    let below_field = text_point_under_field(dropdown);
    let id = cursor::Id::unique();
    assert_eq!(
        interaction_at(with_text_pointer(dropdown(), Some(id)), below_field),
        Interaction::Custom(id)
    );
}
