//! The TrueType glyphs of the open boards' strings and footprint
//! designators and comments (#4383), worked out at the end of every update
//! that changed a board or the project fonts; the owed project font reads
//! start there too. The faces come from the project fonts the project's
//! own font read kept
//! (`state/board_faces.rs`), so nothing here reads a file. A family the
//! project does not carry draws in the stroke font, said once per board
//! in Messages. A pass whose point budget ran out asks for another update,
//! which draws the rest. Rules: `docs/PCB_TOOLS.md`, "Fonts and inverted
//! strings".

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use iced::Task;
use pcb_geom::{FaceLookup, FaceWanted, GlyphFault, glyph_work};
use signex_i18n::{MessageId, ids, t};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_text_face::{GlyphSource, named_characters};

use crate::app::state::board_faces::board_font_dir;
use crate::app::{Message, Signex};

impl Signex {
    /// Work out the glyphs every open board owes; a task when some are
    /// owed to the next update.
    pub(crate) fn sync_board_glyphs(&mut self) -> Task<Message> {
        sync_board_glyphs(self)
    }
}

fn sync_board_glyphs(app: &mut Signex) -> Task<Message> {
    // The font reads an undo, a redo or a folder rename owes (#4383).
    let owed_reads = app.document_state.take_owed_font_reads();
    let mut tasks: Vec<Task<Message>> = (owed_reads.into_iter())
        .map(|id| app.load_project_fonts_task(id))
        .collect();
    // A font list that moved since its last read waits for the next (#4408).
    app.document_state.note_board_font_lists();
    let paths: Vec<PathBuf> = app.document_state.boards.keys().cloned().collect();
    let mut owed = false;
    for path in paths {
        owed |= sync_board(app, &path);
    }
    // The next update runs the next pass: the budget bounds one update's
    // work, not the board's.
    if owed {
        tasks.push(Task::done(Message::noop()));
    }
    if tasks.is_empty() {
        return Task::none();
    }
    Task::batch(tasks)
}

/// One board's glyph pass; whether glyphs are still owed after it.
fn sync_board(app: &mut Signex, path: &Path) -> bool {
    let docs = &app.document_state;
    let Some(engine) = docs.board_engine(path) else {
        return false;
    };
    let revision = engine.revision();
    if !docs.board_faces.is_due(path, revision) {
        return false;
    }
    let project = docs.board_project(path, None);
    let project_dir = project.and_then(board_font_dir);
    let faces = &docs.board_faces;
    let work = glyph_work(engine.board(), |wanted| -> FaceLookup<'_> {
        faces.lookup(project_dir.as_deref(), wanted)
    });
    let board = engine.board();
    let families: Vec<String> = (board.texts.iter().map(|text| &text.face))
        .chain(
            board
                .footprints
                .iter()
                .flat_map(|fp| fp.properties.iter().map(|p| &p.face)),
        )
        .filter_map(|face| face.family().map(str::to_string))
        .collect();
    let faults: Vec<(String, String, GlyphFault)> = (work.faults.iter())
        .map(|(target, fault)| {
            let family = target.family(board).unwrap_or_default();
            (target.label(board), family.to_string(), fault.clone())
        })
        .collect();
    app.document_state.set_board_glyphs(path, work.updates);
    if !work.deferred {
        let revision = (app.document_state.board_engine(path)).map_or(revision, |e| e.revision());
        app.document_state.note_board_glyphs_synced(path, revision);
    }
    for wanted in &work.missing {
        // Said in the family's own spelling, as the string names it.
        let family = (families.iter())
            .find(|f| f.trim().to_lowercase() == wanted.family)
            .cloned()
            .unwrap_or_else(|| wanted.family.clone());
        say_missing(app, path, &family);
    }
    for (id, family, fault) in faults {
        say_failed(app, path, &id, &family, &fault);
    }
    say_refused_ink(app, path);
    say_nearest_faces(app, path);
    work.deferred
}

/// What each board string and each shown footprint designator and comment
/// of `board` asks its glyphs from, and whether they are drawn.
fn asked_sources(board: &PcbBoard) -> impl Iterator<Item = (GlyphSource, bool)> + '_ {
    let strings = (board.texts.iter())
        .filter_map(|text| Some((GlyphSource::of(text)?, text.glyphs().is_some())));
    let properties = (board.footprints.iter())
        .flat_map(|footprint| (footprint.properties.iter()).filter(|p| !p.hidden))
        .filter_map(|p| Some((GlyphSource::of_property(p)?, p.glyphs().is_some())));
    strings.chain(properties)
}

/// Per family (as listed) and style a text asks for: the family in the
/// text's spelling, whether a drawn text lacks the style, and whether one
/// is drawn in a face that has it.
type StyleAsks = BTreeMap<(String, &'static str), (String, bool, bool)>;

/// The styles the texts of the board at `path` ask for; None when no board
/// is open there.
fn style_asks(app: &Signex, path: &Path) -> Option<StyleAsks> {
    let docs = &app.document_state;
    let engine = docs.board_engine(path)?;
    let project_dir = docs.board_project(path, None).and_then(board_font_dir);
    let mut asked = StyleAsks::new();
    for (source, drawn) in asked_sources(engine.board()) {
        let wanted = FaceWanted::of(&source);
        let face = match docs.board_faces.lookup(project_dir.as_deref(), &wanted) {
            FaceLookup::Ready(face) if drawn => Some(face),
            _ => None,
        };
        let styles = [
            (
                "bold",
                wanted.bold,
                face.is_some_and(|face| !face.is_bold()),
            ),
            (
                "italic",
                wanted.italic,
                face.is_some_and(|face| !face.is_italic()),
            ),
        ];
        for (style, _, lacks) in styles.into_iter().filter(|(_, wants, _)| *wants) {
            let entry = (asked.entry((wanted.family.clone(), style)))
                .or_insert_with(|| (source.family.clone(), false, false));
            entry.1 |= lacks;
            entry.2 |= face.is_some() && !lacks;
        }
    }
    Some(asked)
}

/// A drawn text asking for bold or italic where its family has no such
/// face is drawn in the nearest face it has (#4408): said once per board,
/// family and style. The fab notes do not say it (maintainer decision).
fn say_nearest_faces(app: &mut Signex, path: &Path) {
    let Some(asked) = style_asks(app, path) else {
        return;
    };
    for ((family, style), (spelled, lacks, has_style)) in asked {
        let key = format!("style:{family}:{style}");
        // Said again once a face with the style went and one without came
        // back; a wait for the fonts forgets nothing.
        if !lacks {
            if has_style {
                app.document_state.forget_board_font_note(path, &key);
            }
            continue;
        }
        if !app.document_state.first_board_font_note(path, &key) {
            continue;
        }
        let i18n = &app.ui_state.i18n;
        let line = t!(
            i18n,
            ids::PCB_BOARD_TEXT_FONT_NEAREST,
            "family" => spelled,
            "style" => style.to_string()
        );
        crate::diagnostics::log_warning(line.into_string());
    }
}

/// A text the cheap checks looked at: its note key, the name Messages
/// gives it, the line it is said with, and why it is refused, if it is.
struct InkCheck {
    key: String,
    id: String,
    line: MessageId,
    refused: Option<pcb_geom::GeomError>,
}

/// Board strings and footprint texts whose ink the geometry refuses draw
/// nothing anywhere: each is said once, so it does not vanish from the
/// board with no word, and said again if it is refused again after it
/// drew. Only the cheap checks run here; no ink is built in `update`.
fn say_refused_ink(app: &mut Signex, path: &Path) {
    let Some(engine) = app.document_state.board_engine(path) else {
        return;
    };
    let checked = ink_checks(engine.board());
    for check in checked {
        let Some(err) = check.refused else {
            app.document_state.forget_board_font_note(path, &check.key);
            continue;
        };
        if !(app.document_state).first_board_font_note(path, &check.key) {
            continue;
        }
        let cause = match &err {
            pcb_geom::GeomError::Unrepresentable("text.inverted_margin") => "margin",
            pcb_geom::GeomError::Unrepresentable("text.extent") => "extent",
            _ => "geometry",
        };
        let i18n = &app.ui_state.i18n;
        let line = t!(
            i18n,
            check.line,
            "id" => check.id,
            "cause" => cause.to_string(),
            "why" => err.to_string()
        );
        crate::diagnostics::log_warning(line.into_string());
    }
}

/// The cheap refusal checks of every board string, every shown footprint
/// designator and comment, and every footprint free text (#4582) of
/// `board`.
fn ink_checks(board: &signex_types::pcb::PcbBoard) -> Vec<InkCheck> {
    let strings = (board.texts.iter()).map(|text| InkCheck {
        key: format!("ink:{}", text.uuid),
        id: text.uuid.to_string(),
        line: ids::PCB_BOARD_TEXT_INK_REFUSED,
        refused: pcb_geom::board_text_refusal(text),
    });
    let footprints = (board.footprints.iter()).flat_map(|footprint| {
        (pcb_geom::footprint_texts(footprint).into_iter()).map(move |text| InkCheck {
            key: format!("ink:{}:{}", footprint.uuid, text.field.id()),
            id: format!("{} {}", footprint.reference, text.field.id()),
            line: ids::PCB_BOARD_FOOTPRINT_TEXT_INK_REFUSED,
            refused: text.refusal(),
        })
    });
    strings
        .chain(footprints)
        .chain(free_text_checks(board))
        .collect()
}

/// The refusal check of each footprint free text, named as its glyph
/// notes name it (`J5 text 3`).
fn free_text_checks(board: &signex_types::pcb::PcbBoard) -> impl Iterator<Item = InkCheck> + '_ {
    (board.footprints.iter()).flat_map(|footprint| {
        let graphics = footprint.graphics.iter().enumerate();
        graphics.filter_map(move |(index, graphic)| {
            // A text the placement refuses is refused ink too.
            let refused = match pcb_geom::footprint_free_text(footprint, graphic) {
                Ok(Some(text)) => pcb_geom::board_text_refusal(&text),
                Ok(None) => return None,
                Err(err) => Some(err),
            };
            Some(InkCheck {
                key: format!("ink:{}:text{index}", footprint.uuid),
                id: format!("{} text {}", footprint.reference, index + 1),
                line: ids::PCB_BOARD_FOOTPRINT_TEXT_INK_REFUSED,
                refused,
            })
        })
    })
}

fn say_missing(app: &mut Signex, board: &Path, family: &str) {
    let key = family.trim().to_lowercase();
    if !app.document_state.first_board_font_note(board, &key) {
        return;
    }
    let i18n = &app.ui_state.i18n;
    let line = t!(i18n, ids::PCB_BOARD_TEXT_FONT_MISSING, "family" => family.to_string());
    crate::diagnostics::log_warning(line.into_string());
}

/// A string whose face is at hand but drew no glyphs, said once: past the
/// bounds a string may take, a font that lacks some of its characters
/// (said again when others are lacking), or one that cannot be drawn from.
fn say_failed(app: &mut Signex, board: &Path, id: &str, family: &str, fault: &GlyphFault) {
    let (cause, why) = match fault {
        GlyphFault::TooComplex => ("complex", fault.to_string()),
        GlyphFault::MissingCharacters(chars) => ("lacks", named_characters(chars)),
        _ => ("unreadable", fault.to_string()),
    };
    let key = match fault {
        GlyphFault::MissingCharacters(_) => format!("{id}:{why}"),
        _ => id.to_string(),
    };
    if !app.document_state.first_board_font_note(board, &key) {
        return;
    }
    let i18n = &app.ui_state.i18n;
    let line = t!(
        i18n,
        ids::PCB_BOARD_TEXT_FONT_FAILED,
        "id" => id.to_string(),
        "family" => family.to_string(),
        "cause" => cause.to_string(),
        "why" => why
    );
    crate::diagnostics::log_warning(line.into_string());
}

#[cfg(test)]
#[path = "board_glyphs_tests.rs"]
mod tests;
