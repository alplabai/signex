//! The STEP model of the footprint being edited (#3132). Tools ▸ Attach STEP
//! Model… and Attach STEP… on the Body 3D pane's card (not mounted yet) send
//! [`StepModelMsg::AttachRequested`]; the tab's host
//! (`app/dispatch/library/step_model.rs`) picks and reads the file off the UI
//! thread, refuses a file that is not STEP or is over the model limit, and
//! [`attach_to_editor`] embeds the rest in the file's `[[models]]` section
//! (#3107), keyed by its SHA-256, as one undo step. Nothing is written under
//! `step/`. Flow and messages: docs/USER_GUIDE.md, "The footprint's STEP model".

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::widget::{Space, Widget, column, container, row};
use iced::{Element, Length};
use signex_i18n::{I18n, ids, t};
use signex_library::{Footprint, FootprintFile, StepAttachment, StepFileRefusal};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};
use uuid::Uuid;

use crate::app::FootprintDocument;
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::styles::{Spacing, TypeScale};
use signex_widgets::theme_ext;

/// Hex digits of the model's SHA-256 the card shows.
const SHOWN_HASH_DIGITS: usize = 16;

/// The STEP model flow of one footprint tab.
#[derive(Debug, Clone)]
pub enum StepModelMsg {
    /// Attach STEP… or the Tools row was pressed: open the file dialog.
    AttachRequested,
    /// The dialog answered for `footprint`, the one being edited when it
    /// opened; `None` when it was cancelled.
    FilePicked {
        footprint: Uuid,
        file: Option<PathBuf>,
    },
    /// The picked `file` was read off the UI thread, or refused.
    FileRead {
        footprint: Uuid,
        file: PathBuf,
        read: Result<StepModelBytes, StepFileRefusal>,
    },
    /// Remove was pressed: drop the attachment of the footprint being edited.
    RemoveRequested,
}

/// A picked STEP file's bytes, shared so the message stays cheap to clone.
#[derive(Clone)]
pub struct StepModelBytes(pub Arc<[u8]>);

impl std::fmt::Debug for StepModelBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "StepModelBytes({} bytes)", self.0.len())
    }
}

/// The message `msg` sends to the footprint tab at `path`.
pub(crate) fn step_model_msg(path: &Path, msg: StepModelMsg) -> LibraryMessage {
    LibraryMessage::PrimitiveEditorEvent {
        path: path.to_path_buf(),
        msg: PrimitiveEdit::Footprint(FootprintEditorMsg::StepModel(msg)),
    }
}

/// The STEP model card of the Body 3D pane for the footprint `fp` of the tab
/// at `path`: Attach STEP… without a model, its file name, hash and Remove
/// with one.
pub fn view<'a>(
    fp: &'a Footprint,
    path: &Path,
    tokens: &'a ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let ts = TypeScale::default();
    let sp = Spacing::default();
    let muted = theme_ext::text_secondary(tokens);
    let text_c = theme_ext::text_primary(tokens);
    let title = || text(t!(i18n, ids::LIBRARY_STEP_TITLE)).size(ts.title).color(text_c);

    let body: Element<'a, LibraryMessage> = match fp.step_attachment.as_ref() {
        Some(att) => {
            let remove_btn = button(
                container(
                    text(t!(i18n, ids::LIBRARY_STEP_REMOVE))
                        .size(ts.caption)
                        .color(text_c),
                )
                .padding([sp.xs, sp.m]),
            )
            .on_press(step_model_msg(path, StepModelMsg::RemoveRequested))
            .style(crate::styles::outline_button(tokens));
            let hash: String = att.content_hash.chars().take(SHOWN_HASH_DIGITS).collect();
            column![
                row![title(), Space::new().width(Length::Fill), remove_btn]
                    .align_y(iced::Alignment::Center),
                Space::new().height(sp.s),
                text(t!(i18n, ids::LIBRARY_STEP_FILE, "file" => att.filename.clone()))
                    .size(ts.body)
                    .color(text_c),
                text(t!(i18n, ids::LIBRARY_STEP_HASH, "hash" => hash))
                    .size(ts.caption)
                    .color(muted),
            ]
            .spacing(0)
            .boxed()
        }
        None => {
            let attach_btn = button(
                container(
                    text(t!(i18n, ids::LIBRARY_STEP_ATTACH))
                        .size(ts.body)
                        .color(crate::styles::tokens::on_accent(tokens)),
                )
                .padding([sp.s, sp.l]),
            )
            .on_press(step_model_msg(path, StepModelMsg::AttachRequested))
            .style(crate::styles::accent_button(tokens));
            column![
                row![title(), Space::new().width(Length::Fill), attach_btn]
                    .align_y(iced::Alignment::Center),
                Space::new().height(sp.s),
                text(t!(i18n, ids::LIBRARY_STEP_HELP))
                    .size(ts.caption)
                    .color(muted),
            ]
            .spacing(0)
            .boxed()
        }
    };

    container(body)
        .padding(sp.l)
        .style(crate::styles::modal_card(tokens))
        .width(Length::Fill)
        .boxed()
}

/// Embed a freshly picked STEP file in `file` and attach it to the
/// footprint `footprint`, at no offset or turn. `None`, with nothing
/// embedded, when the file holds no such footprint. Pure: the caller saves
/// the file as for any other edit.
pub fn attach_step(
    file: &mut FootprintFile,
    footprint: Uuid,
    bytes: &[u8],
    filename: &str,
) -> Option<StepAttachment> {
    file.attach_step_model(footprint, filename, bytes)
}

/// [`attach_step`] on the tab's file as one undo step; the tab is dirty and
/// a Save writes the model. `None`, with no step, when the footprint is no
/// longer in the file.
pub(crate) fn attach_to_editor(
    editor: &mut FootprintDocument,
    footprint: Uuid,
    bytes: &[u8],
    filename: &str,
) -> Option<StepAttachment> {
    if !editor.file.footprints.iter().any(|f| f.uuid == footprint) {
        return None;
    }
    editor.push_history();
    let attached = attach_step(&mut editor.file, footprint, bytes, filename);
    editor.canvas_cache.clear();
    editor.mark_dirty();
    attached
}

/// Drop the attachment of the footprint being edited as one undo step;
/// `false`, with no step, when it has none. The model leaves the file on the
/// next Save unless another footprint of the file attaches it.
pub(crate) fn remove_from_editor(editor: &mut FootprintDocument) -> bool {
    if editor.primitive().step_attachment.is_none() {
        return false;
    }
    editor.push_history();
    editor.primitive_mut().step_attachment = None;
    editor.canvas_cache.clear();
    editor.mark_dirty();
    true
}

#[cfg(test)]
#[path = "step_attach_tests.rs"]
mod tests;
