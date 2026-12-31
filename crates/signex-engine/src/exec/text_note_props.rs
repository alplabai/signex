//! `Command::UpdateTextNoteProps`: a text note's justification, turn, text
//! size and format (plain or rich, #1114), as its Properties rows set them.

use crate::*;

impl Engine {
    /// Set what `props` names on the note `note_id`: one history entry, none
    /// when the note is missing or nothing changes.
    pub(crate) fn update_text_note_props(
        &mut self,
        before: SchematicSheet,
        note_id: uuid::Uuid,
        props: TextNoteProps,
    ) -> CommandResult {
        let Some(note) = (self.document.text_notes.iter_mut()).find(|n| n.uuid == note_id) else {
            return CommandResult::unchanged();
        };
        let mut changed = false;
        if let Some(h) = props.justify_h
            && note.justify_h != h
        {
            note.justify_h = h;
            changed = true;
        }
        if let Some(v) = props.justify_v
            && note.justify_v != v
        {
            note.justify_v = v;
            changed = true;
        }
        if let Some(degrees) = props.rotation_degrees.filter(|d| d.is_finite()) {
            let degrees = degrees.rem_euclid(360.0);
            if (note.rotation - degrees).abs() > 1e-6 {
                note.rotation = degrees;
                changed = true;
            }
        }
        if let Some(size) = props.font_size_mm.filter(|s| s.is_finite() && *s > 0.0)
            && (note.font_size - size).abs() > 1e-6
        {
            note.font_size = size;
            changed = true;
        }
        let mut made_rich = false;
        if let Some(format) = props.format
            && note.format != format
        {
            note.format = format;
            made_rich = !format.is_plain();
            changed = true;
        }
        if let Some(rich) = props.rich.filter(lengths_are_valid)
            && note.rich != rich
        {
            note.rich = rich;
            changed = true;
        }
        for (set, own) in [
            (props.fill, &mut note.fill),
            (props.border_color, &mut note.border_color),
            (props.text_color, &mut note.text_color),
        ] {
            if let Some(color) = set
                && *own != color
            {
                *own = color;
                changed = true;
            }
        }
        if let Some(author) = props.author {
            let author = author
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty());
            // A loaded blank author is the same as none: replacing it would
            // be an undo step nobody can see.
            let shown = note
                .author
                .as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty());
            if shown != author.as_deref() {
                note.author = author;
                changed = true;
            }
        }
        let is_rich = !note.format.is_plain();
        // A note made rich is written for this build's Typst; Re-render
        // records it for a rich note's sheet (#3029).
        if made_rich || (props.record_typst_release && is_rich) {
            changed |= self.document.record_typst_release();
        }
        if !changed {
            return CommandResult::unchanged();
        }
        let patch_pair = PatchPair {
            semantic: SemanticPatch::TextUpdated,
            document: DocumentPatch::TEXT_NOTES,
        };
        self.record_history(before, patch_pair);
        CommandResult::changed(patch_pair)
    }
}

/// Every length of `rich` is a finite number at or above zero.
fn lengths_are_valid(rich: &signex_types::schematic::RichNoteLayout) -> bool {
    let length = |mm: f64| mm.is_finite() && mm >= 0.0;
    rich.border_mm.is_none_or(length)
        && length(rich.padding_mm)
        && length(rich.width_mm)
        && length(rich.height_mm)
}

#[cfg(test)]
mod tests {
    use crate::{Command, Engine, TextNoteProps};
    use signex_types::schematic::{HAlign, Point, SchematicSheet, TextNote, VAlign};

    fn engine_with_note() -> (Engine, uuid::Uuid) {
        let note = TextNote {
            uuid: uuid::Uuid::now_v7(),
            text: "n".into(),
            position: Point::new(1.0, 1.0),
            rotation: 0.0,
            font_size: 1.27,
            font_family: None,
            style: Default::default(),
            justify_h: HAlign::Left,
            justify_v: VAlign::Top,
            locked: false,
            format: Default::default(),
            rich: Default::default(),
            fill: None,
            border_color: None,
            text_color: None,
            author: None,
        };
        let id = note.uuid;
        let sheet = SchematicSheet {
            text_notes: vec![note],
            ..Default::default()
        };
        (Engine::new(sheet).expect("engine"), id)
    }

    #[test]
    fn each_prop_is_one_undo_step_and_none_keeps_the_rest() {
        let (mut engine, id) = engine_with_note();
        let props = TextNoteProps {
            justify_h: Some(HAlign::Right),
            rotation_degrees: Some(-90.0),
            ..Default::default()
        };
        let done = engine
            .execute(Command::UpdateTextNoteProps {
                note_id: id,
                props: Box::new(props),
            })
            .expect("applied");
        assert!(done.changed);
        let note = &engine.document().text_notes[0];
        assert_eq!(note.justify_h, HAlign::Right);
        assert_eq!(note.justify_v, VAlign::Top, "None keeps it");
        assert!((note.rotation - 270.0).abs() < 1e-9);
        assert!((note.font_size - 1.27).abs() < 1e-9);
        engine.undo().expect("one step back");
        let note = &engine.document().text_notes[0];
        assert_eq!(note.justify_h, HAlign::Left);
        assert!(note.rotation.abs() < 1e-9);
    }

    /// #1114: Rich text is one undo step and keeps the text as it is; the
    /// format the note already has records nothing.
    #[test]
    fn the_format_is_one_undo_step_and_keeps_the_text() {
        use signex_types::schematic::TextNoteFormat;
        let (mut engine, id) = engine_with_note();
        let rich = TextNoteProps {
            format: Some(TextNoteFormat::Typst),
            ..Default::default()
        };
        let done = engine
            .execute(Command::UpdateTextNoteProps {
                note_id: id,
                props: Box::new(rich.clone()),
            })
            .expect("applied");
        assert!(done.changed);
        let note = &engine.document().text_notes[0];
        assert_eq!(note.format, TextNoteFormat::Typst);
        assert_eq!(note.text, "n");
        let again = engine
            .execute(Command::UpdateTextNoteProps {
                note_id: id,
                props: Box::new(rich),
            })
            .expect("ran");
        assert!(!again.changed);
        engine.undo().expect("one step back");
        assert_eq!(
            engine.document().text_notes[0].format,
            TextNoteFormat::Plain
        );
        assert!(!engine.can_undo(), "one step only");
    }

    /// #1114, mockup row 203: the Frame and Size sections are one undo step;
    /// a length that is not a finite length is refused whole.
    #[test]
    fn the_frame_and_size_are_one_undo_step_and_a_bad_length_is_refused() {
        use signex_types::schematic::{NoteFrame, NoteSize, RichNoteLayout};
        let (mut engine, id) = engine_with_note();
        let layout = RichNoteLayout {
            frame: NoteFrame::Border,
            size: NoteSize::FixedWidth,
            width_mm: 40.0,
            ..RichNoteLayout::default()
        };
        let props = TextNoteProps {
            rich: Some(layout),
            ..Default::default()
        };
        let done = engine
            .execute(Command::UpdateTextNoteProps {
                note_id: id,
                props: Box::new(props),
            })
            .expect("applied");
        assert!(done.changed);
        assert_eq!(engine.document().text_notes[0].rich, layout);
        assert_eq!(engine.document().text_notes[0].text, "n");
        let bad = TextNoteProps {
            rich: Some(RichNoteLayout {
                width_mm: f64::INFINITY,
                ..layout
            }),
            ..Default::default()
        };
        let refused = engine
            .execute(Command::UpdateTextNoteProps {
                note_id: id,
                props: Box::new(bad),
            })
            .expect("ran");
        assert!(!refused.changed);
        assert_eq!(engine.document().text_notes[0].rich, layout);
        engine.undo().expect("one step back");
        assert!(engine.document().text_notes[0].rich.is_default());
        assert!(!engine.can_undo(), "one step only");
    }

    #[test]
    fn an_unchanged_or_bad_value_records_nothing() {
        let (mut engine, id) = engine_with_note();
        for props in [
            TextNoteProps {
                justify_h: Some(HAlign::Left),
                ..Default::default()
            },
            TextNoteProps {
                font_size_mm: Some(0.0),
                ..Default::default()
            },
            TextNoteProps {
                rotation_degrees: Some(f64::NAN),
                ..Default::default()
            },
        ] {
            let done = engine
                .execute(Command::UpdateTextNoteProps {
                    note_id: id,
                    props: Box::new(props.clone()),
                })
                .expect("ran");
            assert!(!done.changed, "{props:?}");
        }
        assert!(!engine.can_undo());
    }

    fn set(engine: &mut Engine, id: uuid::Uuid, props: TextNoteProps) -> bool {
        let done = engine
            .execute(Command::UpdateTextNoteProps {
                note_id: id,
                props: Box::new(props),
            })
            .expect("ran");
        done.changed
    }

    fn edit_text(engine: &mut Engine, id: uuid::Uuid, text: &str) -> bool {
        let done = engine
            .execute(Command::UpdateText {
                target: crate::TextTarget::TextNote(id),
                value: text.to_string(),
            })
            .expect("ran");
        done.changed
    }

    /// #3029: a note made rich or a rich note's source edited records the
    /// Typst release in the same undo step; a plain note's edit does not.
    #[test]
    fn a_rich_note_made_or_edited_records_the_typst_release() {
        use signex_types::schematic::{RICH_NOTE_TYPST_RELEASE, TextNoteFormat};
        let (mut engine, id) = engine_with_note();
        assert!(edit_text(&mut engine, id, "plain edit"));
        assert_eq!(engine.document().typst_release, None, "a plain note");
        let rich = TextNoteProps {
            format: Some(TextNoteFormat::Typst),
            ..Default::default()
        };
        assert!(set(&mut engine, id, rich));
        let recorded = engine.document().typst_release.as_deref();
        assert_eq!(recorded, Some(RICH_NOTE_TYPST_RELEASE));
        engine.undo().expect("one step back");
        assert_eq!(engine.document().typst_release, None, "undone with it");
        engine.redo().expect("again");
        let mut sheet = engine.document().clone();
        sheet.typst_release = Some("0.13.0".into());
        let mut engine = Engine::new(sheet).expect("engine");
        assert!(edit_text(&mut engine, id, "= Edited"));
        let recorded = engine.document().typst_release.as_deref();
        assert_eq!(
            recorded,
            Some(RICH_NOTE_TYPST_RELEASE),
            "an edit records it"
        );
        engine.undo().expect("one step back");
        assert_eq!(engine.document().typst_release.as_deref(), Some("0.13.0"));
    }

    /// #3029: Re-render records the release once, one undo step; a plain
    /// note or a sheet already on it records nothing.
    #[test]
    fn re_render_records_the_release_once() {
        use signex_types::schematic::{RICH_NOTE_TYPST_RELEASE, TextNoteFormat};
        let rerender = TextNoteProps {
            record_typst_release: true,
            ..Default::default()
        };
        let (mut engine, id) = engine_with_note();
        assert!(!set(&mut engine, id, rerender.clone()), "a plain note");
        let mut sheet = engine.document().clone();
        sheet.text_notes[0].format = TextNoteFormat::Typst;
        sheet.typst_release = Some("0.13.0".into());
        let mut engine = Engine::new(sheet).expect("engine");
        assert_eq!(engine.document().other_typst_release(), Some("0.13.0"));
        assert!(set(&mut engine, id, rerender.clone()));
        let recorded = engine.document().typst_release.as_deref();
        assert_eq!(recorded, Some(RICH_NOTE_TYPST_RELEASE));
        assert_eq!(engine.document().other_typst_release(), None, "cleared");
        assert!(!set(&mut engine, id, rerender), "already recorded");
        engine.undo().expect("one step back");
        assert_eq!(engine.document().other_typst_release(), Some("0.13.0"));
        assert!(!engine.can_undo(), "one step only");
    }

    /// #4368: each own colour and the author is one undo step; `Some(None)`
    /// goes back to the theme's; the same value again, and a blank author,
    /// record nothing.
    #[test]
    fn the_own_colours_and_author_are_one_undo_step_each() {
        use signex_types::theme::Color;
        let (mut engine, id) = engine_with_note();
        let red = Color::new(255, 0, 0, 255);
        type Read = fn(&signex_types::schematic::TextNote) -> Option<Color>;
        let cases: [(TextNoteProps, Read); 3] = [
            (
                TextNoteProps {
                    fill: Some(Some(red)),
                    ..Default::default()
                },
                |n| n.fill,
            ),
            (
                TextNoteProps {
                    border_color: Some(Some(red)),
                    ..Default::default()
                },
                |n| n.border_color,
            ),
            (
                TextNoteProps {
                    text_color: Some(Some(red)),
                    ..Default::default()
                },
                |n| n.text_color,
            ),
        ];
        for (props, read) in cases {
            assert!(set(&mut engine, id, props.clone()));
            assert_eq!(read(&engine.document().text_notes[0]), Some(red));
            assert!(!set(&mut engine, id, props), "the same colour again");
            engine.undo().expect("one step back");
            assert_eq!(read(&engine.document().text_notes[0]), None);
        }
        let named = TextNoteProps {
            author: Some(Some("  A. Writer ".into())),
            ..Default::default()
        };
        assert!(set(&mut engine, id, named));
        let author = engine.document().text_notes[0].author.clone();
        assert_eq!(author.as_deref(), Some("A. Writer"), "trimmed");
        let blank = TextNoteProps {
            author: Some(Some("   ".into())),
            ..Default::default()
        };
        assert!(set(&mut engine, id, blank), "a blank author clears it");
        assert_eq!(engine.document().text_notes[0].author, None);
        engine.undo().expect("one step back");
        assert_eq!(
            engine.document().text_notes[0].author.as_deref(),
            Some("A. Writer")
        );
    }

    /// #4368: a blank author loaded from a file is the same as none, so
    /// committing a blank or no author over it records nothing and keeps
    /// it as loaded; a real author still replaces it.
    #[test]
    fn a_blank_author_over_a_loaded_blank_one_records_nothing() {
        let (engine, id) = engine_with_note();
        let mut sheet = engine.document().clone();
        sheet.text_notes[0].author = Some(String::new());
        let mut engine = Engine::new(sheet).expect("engine");
        for author in [Some("  ".to_string()), Some(String::new()), None] {
            let props = TextNoteProps {
                author: Some(author),
                ..Default::default()
            };
            assert!(!set(&mut engine, id, props), "nothing to see changed");
        }
        assert!(!engine.can_undo(), "no undo step");
        assert_eq!(engine.document().text_notes[0].author.as_deref(), Some(""));
        let named = TextNoteProps {
            author: Some(Some("A. Writer".into())),
            ..Default::default()
        };
        assert!(set(&mut engine, id, named));
        let author = engine.document().text_notes[0].author.clone();
        assert_eq!(author.as_deref(), Some("A. Writer"));
    }
}
