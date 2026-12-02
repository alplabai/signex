//! #3242, mockup rows 179 and 187: the canvas badge, the DOF chip and card
//! and the board's section title show one conflict count, and the
//! Properties conflict list names each constraint of the conflict once, on
//! the footprint and the board sketch, in both Graphite themes; and the
//! footprint sketch's solve section, with Remove and Convert to reference,
//! sits above Snap Options and on screen at the default panel height.

use std::path::PathBuf;

use iced::Widget as _;
use signex_i18n::I18n;
use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::constraint::{Constraint, ConstraintKind, DimTarget};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::{ConstraintId, SketchEntityId};
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::sketch::SketchHost;
use signex_types::theme::{ThemeId, theme_tokens};

use super::body::view_body;
use super::conflicts::conflict_rows;
use crate::app::{FootprintDocument, Signex, TabInfo, TabKind};
use crate::layout_probe::{LaidOutText, lay_out_texts};
use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit;
use crate::library::editor::footprint::sketch_mode::value_edit::conflicting_constraints;
use crate::library::editor::footprint::sketch_mode::{SketchCanvasMsg, SketchEdit};
use crate::library::editor::footprint::{ValueTarget, apply_footprint_primitive_edit};
use crate::library::messages::FootprintEditorMsg;
use crate::panels::{
    BoardSketchProps, FootprintEditorPanelContext, FootprintModeKind, PanelPalette, SketchDof,
};

const PATH: &str = "conflict-count-tests.snxfpt";
const DOCK: iced::Size = iced::Size::new(300.0, 4000.0);
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
/// The Properties body at the 1400 × 900 default window, less the menu
/// bar, the document tabs, the dock's title and tabs and the status bar,
/// rounded down.
const DEFAULT_PANEL_HEIGHT: f32 = 600.0;

/// P1 fixed and P2 held 5 mm away by two distances, `first` and `second`;
/// then `second` edited to 9 mm, which the solver refuses: the rejected
/// edit names the constraints it clashed with. With `solve_too`, the kept
/// solve also reports both distances over-constrained, so the two lists
/// overlap.
fn conflicted_editor(solve_too: bool) -> FootprintDocument {
    let plane = PlaneId::new();
    let (p1, p2) = (SketchEntityId::new(), SketchEntityId::new());
    let (first, second) = (ConstraintId::new(), ConstraintId::new());
    let distance = |id| Constraint {
        id,
        kind: ConstraintKind::DistancePtPt {
            p1,
            p2,
            target: DimTarget::Literal(5.0),
        },
        suppressed: false,
    };
    let mut fp = Footprint::empty("CONFLICTS");
    fp.sketch = Some(SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![
            Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }),
            Entity::new(p2, plane, EntityKind::Point { x: 5.0, y: 0.0 }),
        ],
        constraints: vec![
            Constraint {
                id: ConstraintId::new(),
                kind: ConstraintKind::Fixed { point: p1 },
                suppressed: false,
            },
            distance(first),
            distance(second),
        ],
        ..SketchData::default()
    });
    let mut editor = FootprintDocument::new(PathBuf::from(PATH), FootprintFile::from_footprint(fp));
    editor.with_parts(|state, content, primitive| {
        apply_sketch_edit(state, content, primitive, SketchEdit::ForceRebuild).expect("solvable");
    });
    let mut canvas = |msg| {
        apply_footprint_primitive_edit(&mut editor, FootprintEditorMsg::SketchCanvas(msg));
    };
    canvas(SketchCanvasMsg::ValueEditOpened(ValueTarget::Constraint(
        second,
    )));
    canvas(SketchCanvasMsg::ValueTyped('9'));
    canvas(SketchCanvasMsg::ValueCommitted);
    assert!(!editor.gui.state.conflict.is_empty(), "the 9 mm clashed");
    if solve_too {
        editor
            .draft
            .content
            .last_solve
            .as_mut()
            .expect("the last good solve is kept")
            .over_constraints = vec![first, second];
    }
    editor.set_dirty(false);
    editor
}

fn app_with(editor: FootprintDocument) -> Signex {
    let path = PathBuf::from(PATH);
    let (mut app, _task) = Signex::new();
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "CONFLICTS".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path),
    });
    app.document_state.active_tab = 0;
    // The pass after every update renders the canvas badge.
    drop(app.finish_update());
    app.refresh_panel_ctx();
    app
}

fn the_editor(app: &Signex) -> &FootprintDocument {
    &app.document_state.footprint_editors[&PathBuf::from(PATH)]
}

/// The panel context in Sketch mode, as the footprint or the board host.
fn sketch_ctx(app: &Signex, host: SketchHost) -> FootprintEditorPanelContext {
    let mut fp = app
        .document_view
        .panel_ctx
        .footprint_editor
        .as_deref()
        .cloned()
        .expect("the footprint editor panel context is built");
    fp.mode_kind = FootprintModeKind::Sketch;
    fp.sketch_host = host;
    if host == SketchHost::Board {
        fp.board = Some(BoardSketchProps::default());
    }
    fp
}

/// The body's texts in `theme`, without Fluent's isolation marks.
fn texts(app: &Signex, fp: &FootprintEditorPanelContext, theme: ThemeId) -> Vec<LaidOutText> {
    let tokens = theme_tokens(theme);
    let i18n = I18n::en_us();
    let body = view_body(
        fp,
        PanelPalette::from_tokens(&tokens),
        &tokens,
        &app.document_view.panel_ctx.collapsed_sections,
        signex_types::coord::Unit::Mm,
        &i18n,
    );
    lay_out_texts(body.boxed(), DOCK)
        .into_iter()
        .map(|mut t| {
            t.text = t.text.replace(['\u{2068}', '\u{2069}'], "");
            t
        })
        .collect()
}

fn bottom_of(texts: &[LaidOutText], label: &str) -> f32 {
    let t = texts
        .iter()
        .find(|t| t.text == label)
        .unwrap_or_else(|| panic!("{label:?} missing: {texts:#?}"));
    t.bounds.y + t.bounds.height
}

fn top_of(texts: &[LaidOutText], label: &str) -> f32 {
    texts
        .iter()
        .find(|t| t.text == label)
        .unwrap_or_else(|| panic!("{label:?} missing: {texts:#?}"))
        .bounds
        .y
}

/// `count` conflicts in en-US, as the badge, the card and the title say it.
fn conflicts(count: usize) -> (String, String, String) {
    let noun = if count == 1 { "conflict" } else { "conflicts" };
    (
        format!("{count} {noun} · see Properties"),
        format!("Over-constrained · {count} {noun}"),
        format!("SKETCH DOF: {count} {}", noun.to_uppercase()),
    )
}

/// A rejected edit is one conflict (Caner 2026-11-25), however many
/// constraints it names; a solve's conflicts are its over-constrained
/// constraints. The badge said "3 conflicts" where the card said one.
#[test]
fn the_badge_the_card_and_the_title_show_one_count_and_the_list_names_each_constraint_once() {
    for (solve_too, expected) in [(false, 1), (true, 2)] {
        let editor = conflicted_editor(solve_too);
        let named = conflicting_constraints(&editor.gui.state, &editor.draft.content).len();
        assert!(named >= 2, "the 9 mm and the 5 mm it fights: {named}");
        let app = app_with(editor);
        let (badge, card, title) = conflicts(expected);

        let canvas_text = &the_editor(&app).gui.state.canvas_text;
        assert_eq!(canvas_text.conflict_count, expected, "{solve_too}");
        assert_eq!(canvas_text.conflict_badge, badge, "{solve_too}");

        let i18n = I18n::en_us();
        for host in [SketchHost::Footprint, SketchHost::Board] {
            let fp = sketch_ctx(&app, host);
            let over = SketchDof::Over {
                conflicts: expected,
            };
            assert_eq!(fp.sketch_state.dof, Some(over), "{solve_too} {host:?}");
            // The list names every constraint of the conflict, once.
            let solved = fp.last_solve.as_ref().expect("a kept solve");
            let rows = conflict_rows(&solved.over_constraints, &fp.rejected_conflicts, &i18n);
            assert_eq!(rows.len(), named, "{solve_too} {host:?}: {rows:?}");
            for theme in THEMES {
                let shown = texts(&app, &fp, theme);
                let has = |label: &str| shown.iter().any(|t| t.text == label);
                assert!(has(&card), "{solve_too} {host:?} {theme:?}: {shown:#?}");
                let number = format!("\u{2212}{expected}");
                assert!(has(&number), "{solve_too} {host:?} {theme:?}");
                let listed = shown
                    .iter()
                    .filter(|t| rows.iter().any(|row| row.label == t.text))
                    .count();
                assert_eq!(listed, named, "{solve_too} {host:?} {theme:?}: {shown:#?}");
                if host == SketchHost::Board {
                    assert!(has(&title), "{solve_too} {theme:?}: {shown:#?}");
                }
            }
        }
    }
}

/// Mockup row 187: in the footprint sketch the solve section leads, under
/// the header and above Snap Options, so the suggestion's Remove and
/// Convert to reference show at the default panel height.
#[test]
fn the_footprint_solve_section_and_its_fixes_show_without_scrolling() {
    let editor = conflicted_editor(false);
    let app = app_with(editor);
    let fp = sketch_ctx(&app, SketchHost::Footprint);
    assert!(fp.conflict_suggestion.is_some(), "a conflict to suggest");
    for theme in THEMES {
        let shown = texts(&app, &fp, theme);
        let solve = top_of(&shown, "SKETCH SOLVE");
        assert!(top_of(&shown, "Footprint") < solve, "{theme:?}: {shown:#?}");
        // The Sketch page opens first in Sketch mode and shows alone.
        assert!(
            !shown.iter().any(|t| t.text == "SNAP OPTIONS"),
            "{theme:?}: {shown:#?}"
        );
        for fix in ["Remove conflicting constraint", "Convert to reference"] {
            let bottom = bottom_of(&shown, fix);
            assert!(
                bottom <= DEFAULT_PANEL_HEIGHT,
                "{theme:?}: {fix:?} ends at {bottom}: {shown:#?}"
            );
        }
        let solves = shown.iter().filter(|t| t.text == "SKETCH SOLVE").count();
        assert_eq!(solves, 1, "{theme:?}: {shown:#?}");
    }
}

#[path = "conflict_count_steps_tests.rs"]
mod steps;
