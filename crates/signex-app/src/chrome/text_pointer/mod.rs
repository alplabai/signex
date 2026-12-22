//! The text pointer on Windows (#4194): over a text box the system shows its
//! I-beam, which in the default scheme has no colour of its own and is hard
//! to see on a light field. When the person has no text pointer of their own,
//! every window shows ours instead: a dark I-beam with a light outline, at the
//! person's pointer size times the window's display scale. Elsewhere, or with
//! their own pointer set, the system's stays. Rule and known limits:
//! docs/DECISIONS.md, the #4194 row.
//!
//! The setting is read once at start ([`read_source`]); a cursor is made per
//! pixel size when a window shows that size ([`TextPointer::create_for`]);
//! the view only looks the cursor up and wraps each window
//! ([`with_text_pointer`]).

mod image;
mod source;

use std::collections::{BTreeMap, BTreeSet};

use iced::mouse::Interaction;
use iced::window::cursor;
use iced::{Element, Task};

use crate::styles::pass_through::{Hook, pass_through};

pub use source::PointerSource;

/// The text pointer's events (`WindowMsg::TextPointer`).
#[derive(Debug, Clone)]
pub enum TextPointerMsg {
    /// The start-up read of the person's pointer setting answered; an error
    /// when its background job failed.
    SourceRead(Result<PointerSource, String>),
    /// The cursor for `size` px windows was made.
    CursorCreated { size: u16, id: cursor::Id },
}

/// Which text pointer is shown and the cursors made for it.
#[derive(Debug, Default)]
pub struct TextPointer {
    /// `None` until the start-up read answers.
    source: Option<PointerSource>,
    /// The cursor made for each pixel size.
    cursors: BTreeMap<u16, cursor::Id>,
    /// Every pixel size a cursor was asked for, made or not, so a size the
    /// system refused is not asked for again.
    requested: BTreeSet<u16>,
}

impl TextPointer {
    /// Apply `message`; `scales` are the display scales of the open windows.
    pub(crate) fn update(
        &mut self,
        message: TextPointerMsg,
        scales: impl IntoIterator<Item = f32>,
    ) -> Task<TextPointerMsg> {
        match message {
            TextPointerMsg::SourceRead(read) => {
                let source = read.unwrap_or_else(|error| {
                    crate::diagnostics::log_debug(format!(
                        "Text pointer: the pointer setting was not read ({error}); \
                         the system pointer stays"
                    ));
                    PointerSource::System
                });
                self.source = Some(source);
                self.create_for(scales)
            }
            TextPointerMsg::CursorCreated { size, id } => {
                self.cursors.insert(size, id);
                Task::none()
            }
        }
    }

    /// Ask for the cursor of each of `scales` that has not been asked for.
    /// Nothing while the system pointer is shown or the setting is unread.
    pub(crate) fn create_for(
        &mut self,
        scales: impl IntoIterator<Item = f32>,
    ) -> Task<TextPointerMsg> {
        let Some(PointerSource::Ours { base_px }) = self.source else {
            return Task::none();
        };
        let mut created = Vec::new();
        for scale in scales {
            let size = pixel_size(base_px, scale);
            if self.requested.insert(size) {
                created.push(create_cursor(size));
            }
        }
        Task::batch(created)
    }

    /// The cursor for a window at display `scale`, once it is made.
    pub(crate) fn cursor_for(&self, scale: f32) -> Option<cursor::Id> {
        let Some(PointerSource::Ours { base_px }) = self.source else {
            return None;
        };
        self.cursors.get(&pixel_size(base_px, scale)).copied()
    }
}

/// The pointer size in pixels for a `base_px` pointer at display `scale`.
pub(crate) fn pixel_size(base_px: u16, scale: f32) -> u16 {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let px = (f32::from(base_px) * scale).round();
    px.clamp(f32::from(image::MIN_PX), f32::from(image::MAX_PX)) as u16
}

/// Make the `size` px cursor.
fn create_cursor(size: u16) -> Task<TextPointerMsg> {
    let image = image::draw(size);
    let (x, y) = image.hotspot;
    iced::window::create_cursor(
        image.rgba,
        iced::Size::new(image.size, image.size),
        iced::Vector::new(x, y),
    )
    .map(move |id| TextPointerMsg::CursorCreated { size, id })
}

/// Read once at start which text pointer to show. Off Windows nothing is
/// read and the system pointer stays.
pub(crate) fn read_source() -> Task<TextPointerMsg> {
    if !cfg!(windows) {
        return Task::none();
    }
    Task::perform(
        crate::io_ports::worker::run_job(source::read),
        TextPointerMsg::SourceRead,
    )
}

/// The pointer asked for, with the text pointer replaced by `cursor`.
pub(crate) fn remap(asked: Interaction, cursor: Option<cursor::Id>) -> Interaction {
    match (asked, cursor) {
        (Interaction::Text, Some(id)) => Interaction::Custom(id),
        _ => asked,
    }
}

/// `content` with every text box in it, its overlays included, showing
/// `cursor`; as it is while there is none.
pub(crate) fn with_text_pointer<'a, Message: 'a>(
    content: Element<'a, Message>,
    cursor: Option<cursor::Id>,
) -> Element<'a, Message> {
    match cursor {
        Some(id) => pass_through(content, TextPointerHook(id)),
        None => content,
    }
}

#[derive(Debug, Clone, Copy)]
struct TextPointerHook(cursor::Id);

impl Hook for TextPointerHook {
    const COVERS_OVERLAYS: bool = true;

    fn interaction(&self, asked: Interaction) -> Interaction {
        remap(asked, Some(self.0))
    }
}

#[cfg(test)]
mod overlay_tests;
#[cfg(test)]
mod preview_tests;
#[cfg(test)]
mod tests;
