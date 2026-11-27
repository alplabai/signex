//! The footprint's STEP model: the embed, its undo step and the Body 3D
//! pane's card (#3132).

use std::path::PathBuf;

use signex_types::theme::{ThemeId, theme_tokens};

use super::*;
use crate::layout_probe::{lay_out_texts, messages_on_click};

const WINDOW: iced::Size = iced::Size::new(420.0, 400.0);

fn tab_path() -> PathBuf {
    std::env::temp_dir().join("R0603.snxfpt")
}

fn editor() -> FootprintDocument {
    FootprintDocument::new(
        tab_path(),
        FootprintFile::from_footprint(Footprint::empty("R0603")),
    )
}

#[test]
fn the_attachment_hash_is_lowercase_sha256_hex() {
    let mut file = FootprintFile::from_footprint(Footprint::empty("F"));
    let uuid = file.footprints[0].uuid;
    let att = attach_step(&mut file, uuid, b"abc", "X.step").expect("attached");
    assert_eq!(
        att.content_hash,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn attach_step_embeds_once_and_writes_no_step_file() {
    let mut file = FootprintFile::from_footprint(Footprint::empty("F"));
    let uuid = file.footprints[0].uuid;
    let att = attach_step(&mut file, uuid, b"hello", "X.step").expect("first attach");
    // The same bytes again keep the one entry and its first name.
    attach_step(&mut file, uuid, b"hello", "Y.step").expect("dup attach");
    assert_eq!(file.models.len(), 1);
    let model = file.models.get(&att.content_hash).expect("embedded");
    assert_eq!(model.filename, "X.step");
    let bytes = file.step_model(&file.footprints[0]).expect("decodes");
    assert_eq!(bytes.as_deref(), Some(&b"hello"[..]));
    assert!(attach_step(&mut file, Uuid::nil(), b"x", "Z.step").is_none());
    assert_eq!(file.models.len(), 1);
}

/// One undo step takes the model and its attachment away again.
#[test]
fn attaching_on_the_tab_is_one_undo_step_and_dirties_it() {
    let mut editor = editor();
    let uuid = editor.primitive().uuid;
    let att = attach_to_editor(&mut editor, uuid, b"ISO-10303-21;", "R0603.step")
        .expect("attached");
    assert!(editor.is_dirty());
    assert_eq!(editor.primitive().step_attachment.as_ref(), Some(&att));
    let model = editor.file.models.get(&att.content_hash).expect("embedded");
    assert_eq!(model.filename, "R0603.step");

    assert!(editor.undo());
    assert_eq!(editor.primitive().step_attachment, None);
    assert!(editor.file.models.is_empty());
    assert!(!editor.is_dirty(), "back at the opened file");
    assert!(editor.redo());
    assert_eq!(editor.primitive().step_attachment.as_ref(), Some(&att));
}

#[test]
fn a_footprint_no_longer_in_the_file_takes_nothing_and_records_no_step() {
    let mut editor = editor();
    assert!(attach_to_editor(&mut editor, Uuid::nil(), b"x", "X.step").is_none());
    assert!(editor.file.models.is_empty());
    assert!(!editor.is_dirty());
    assert!(!editor.history.can_undo());
}

#[test]
fn remove_is_one_undo_step_and_nothing_without_a_model() {
    let mut editor = editor();
    assert!(!remove_from_editor(&mut editor), "no model, no step");
    assert!(!editor.history.can_undo());

    let uuid = editor.primitive().uuid;
    attach_to_editor(&mut editor, uuid, b"x", "X.step").expect("attached");
    assert!(remove_from_editor(&mut editor));
    assert_eq!(editor.primitive().step_attachment, None);
    assert!(editor.undo());
    assert!(editor.primitive().step_attachment.is_some());
}

fn texts(element: Element<'_, LibraryMessage>) -> Vec<String> {
    lay_out_texts(element, WINDOW)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

fn step_msgs(element: Element<'_, LibraryMessage>, label: &str) -> Vec<StepModelMsg> {
    messages_on_click(element, WINDOW, label)
        .into_iter()
        .filter_map(|msg| match msg {
            LibraryMessage::PrimitiveEditorEvent {
                path,
                msg: PrimitiveEdit::Footprint(FootprintEditorMsg::StepModel(msg)),
            } if path == tab_path() => Some(msg),
            _ => None,
        })
        .collect()
}

/// The card without a model offers Attach STEP…, which asks the tab to pick
/// a file, in both Graphite themes.
#[test]
fn the_card_without_a_model_offers_attach() {
    let i18n = I18n::en_us();
    let fp = Footprint::empty("R0603");
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(theme);
        let shown = texts(view(&fp, &tab_path(), &tokens, &i18n));
        assert!(shown.iter().any(|t| t == "STEP model"), "{shown:?}");
        assert!(shown.iter().any(|t| t == "Attach STEP…"), "{shown:?}");
        let pressed = step_msgs(view(&fp, &tab_path(), &tokens, &i18n), "Attach STEP…");
        assert!(
            matches!(pressed[..], [StepModelMsg::AttachRequested]),
            "{pressed:?}"
        );
    }
}

/// With a model the card names its file and hash and offers Remove.
#[test]
fn the_card_with_a_model_names_it_and_offers_remove() {
    let i18n = I18n::en_us();
    let mut file = FootprintFile::from_footprint(Footprint::empty("R0603"));
    let uuid = file.footprints[0].uuid;
    let att = attach_step(&mut file, uuid, b"abc", "R0603.step").expect("attached");
    let fp = &file.footprints[0];
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(theme);
        let shown = texts(view(fp, &tab_path(), &tokens, &i18n));
        assert!(shown.iter().any(|t| t == "File: R0603.step"), "{shown:?}");
        let hash = format!("SHA-256: {}", &att.content_hash[..16]);
        assert!(shown.iter().any(|t| *t == hash), "{shown:?}");
        assert!(!shown.iter().any(|t| t == "Attach STEP…"), "{shown:?}");
        let pressed = step_msgs(view(fp, &tab_path(), &tokens, &i18n), "Remove");
        assert!(
            matches!(pressed[..], [StepModelMsg::RemoveRequested]),
            "{pressed:?}"
        );
    }
}
