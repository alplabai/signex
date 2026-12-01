//! The Renumber Pads form at the narrow Properties width (#3309, mockup row
//! 220): every Direction choice shows its full label inside the form's
//! margin, and the "One undo step" line starts where the form's rows do.

use std::path::PathBuf;

use iced::Size;
use signex_library::{Footprint, FootprintFile, Pad};
use signex_types::theme::{ThemeId, theme_tokens};

use super::view_renumber;
use crate::app::{FootprintDocument, Message, Signex, TabInfo, TabKind};
use crate::layout_probe::{LaidOutText, lay_out_texts};
use crate::library::editor::footprint::{
    EnumerateOrder, RenumberMode, RenumberPreview, StartCorner,
};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
use crate::panels::{FootprintEditorPanelContext, RenumberPanel};
use crate::styles::Spacing;

const PATH: &str = "renumber-form.snxfpt";

/// The narrow Properties width the capture `m220-reenumerate` uses.
const NARROW: f32 = 260.0;

const DIRECTION_LABELS: [&str; 4] = [
    "Row by row",
    "Column by column",
    "Counter-clockwise from pin 1 (QFP, QFN)",
    "Down then up (DIP)",
];

fn panel_ctx() -> FootprintEditorPanelContext {
    let path = PathBuf::from(PATH);
    let mut footprint = Footprint::empty("QFN-8");
    footprint.pads = vec![Pad {
        number: "1".into(),
        size: [1.0, 1.0],
        ..Pad::default()
    }];
    let editor = FootprintDocument::new(path.clone(), FootprintFile::from_footprint(footprint));
    let (mut app, _task) = Signex::new();
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "QFN-8".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.clone()),
    });
    app.document_state.active_tab = 0;
    let _ = app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
        path,
        msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SelectPad(Some(0))),
    }));
    app.document_view
        .panel_ctx
        .footprint_editor
        .as_deref()
        .cloned()
        .expect("the footprint editor panel context is built")
}

fn reenumerate_panel() -> RenumberPanel {
    RenumberPanel {
        mode: RenumberMode::Reenumerate,
        pad_count: 1,
        done_count: 0,
        selected_count: 0,
        start: "1".into(),
        step: "1".into(),
        prefix: String::new(),
        suffix: String::new(),
        is_start_valid: true,
        is_step_valid: true,
        next: None,
        next_is_taken: false,
        order: EnumerateOrder::CounterClockwise,
        corner: StartCorner::TopLeft,
        bga_rows: false,
        skip_letters: true,
        preview: RenumberPreview::default(),
        pins_note: None,
        left_out_numbers: Vec::new(),
    }
}

fn texts_in(theme: ThemeId) -> Vec<LaidOutText> {
    let ctx = panel_ctx();
    let panel = reenumerate_panel();
    let tokens = theme_tokens(theme);
    let i18n = signex_i18n::I18n::en_us();
    let form = view_renumber(&ctx, &panel, &tokens, &i18n);
    lay_out_texts(form, Size::new(NARROW, 4000.0))
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            bounds: t.bounds,
        })
        .collect()
}

fn find<'a>(texts: &'a [LaidOutText], label: &str) -> &'a LaidOutText {
    texts
        .iter()
        .find(|t| t.text == label)
        .unwrap_or_else(|| panic!("{label:?} is not shown: {texts:#?}"))
}

#[test]
fn every_direction_choice_shows_its_full_label_inside_the_form_margin() {
    let margin = Spacing::DEFAULT.m;
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let texts = texts_in(theme);
        let mut last_top = f32::MIN;
        for label in DIRECTION_LABELS {
            let at = find(&texts, label).bounds;
            assert!(
                at.x >= margin,
                "{label:?} starts outside the margin: {at:?}"
            );
            assert!(
                at.x + at.width <= NARROW - margin + 0.5,
                "{label:?} runs past the right margin: {at:?}"
            );
            assert!(at.y > last_top, "{label:?} is not on its own line: {at:?}");
            last_top = at.y;
        }
        // The long label wraps onto more lines than a short one, not cut.
        let short = find(&texts, "Row by row").bounds;
        let long = find(&texts, DIRECTION_LABELS[2]).bounds;
        assert!(long.height > short.height, "{long:?} is not wrapped");
    }
}

#[test]
fn the_one_undo_step_line_sits_inside_the_form_margin() {
    let margin = Spacing::DEFAULT.m;
    for theme in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let texts = texts_in(theme);
        let undo = find(&texts, "One undo step").bounds;
        let direction = find(&texts, "Direction").bounds;
        assert!(undo.x >= margin, "the line starts at the edge: {undo:?}");
        assert!(
            (undo.x - direction.x).abs() < 0.5,
            "the line is not aligned with the form rows: {undo:?} vs {direction:?}"
        );
    }
}
