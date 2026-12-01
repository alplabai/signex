//! #2931, mockup row 179: a board sketch counts its conflicts as a
//! footprint sketch does, from the one source (`panels::conflict_count`):
//! the canvas badge, the DOF card and the board's section title say the
//! same number after a conflicting constraint is added, after Undo, and
//! after one of the conflicting constraints is deleted.

use std::path::PathBuf;

use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::constraint::{Constraint, ConstraintKind, DimTarget};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::{ConstraintId, SketchEntityId};
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::sketch::SketchHost;

use super::{THEMES, conflicts, texts};
use crate::app::{BoardSketchSession, FootprintDocument, Signex, TabInfo, TabKind};
use crate::library::editor::footprint::EditorMode;
use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit;
use crate::library::editor::footprint::sketch_mode::SketchEdit;
use crate::panels::SketchDof;

const FOOTPRINT: &str = "conflict-steps.snxfpt";

/// P1 fixed at the origin and P2 free 5 mm away, with no distance yet.
fn two_points() -> (SketchData, SketchEntityId, SketchEntityId) {
    let plane = PlaneId::new();
    let (p1, p2) = (SketchEntityId::new(), SketchEntityId::new());
    let sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![
            Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }),
            Entity::new(p2, plane, EntityKind::Point { x: 5.0, y: 0.0 }),
        ],
        constraints: vec![Constraint {
            id: ConstraintId::new(),
            kind: ConstraintKind::Fixed { point: p1 },
            suppressed: false,
        }],
        ..SketchData::default()
    };
    (sketch, p1, p2)
}

fn distance(p1: SketchEntityId, p2: SketchEntityId, mm: f64) -> Constraint {
    Constraint {
        id: ConstraintId::new(),
        kind: ConstraintKind::DistancePtPt {
            p1,
            p2,
            target: DimTarget::Literal(mm),
        },
        suppressed: false,
    }
}

/// The pass after every update: the canvas badge, then the panel context.
fn settle(app: &mut Signex) {
    drop(app.finish_update());
    app.refresh_panel_ctx();
}

/// A footprint tab in sketch mode on `sketch`, solved.
fn footprint_app(sketch: SketchData) -> Signex {
    let path = PathBuf::from(FOOTPRINT);
    let mut fp = Footprint::empty("STEPS");
    fp.sketch = Some(sketch);
    let mut editor = FootprintDocument::new(path.clone(), FootprintFile::from_footprint(fp));
    editor.gui.state.mode = EditorMode::Sketch;
    editor.with_parts(|state, content, primitive| {
        apply_sketch_edit(state, content, primitive, SketchEdit::ForceRebuild).expect("solvable");
    });
    editor.set_dirty(false);
    let (mut app, _task) = Signex::new();
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "STEPS".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path),
    });
    app.document_state.active_tab = 0;
    settle(&mut app);
    app
}

fn empty_board() -> signex_types::pcb::PcbBoard {
    serde_json::from_value(serde_json::json!({ "uuid": uuid::Uuid::nil() })).expect("a board")
}

/// A board tab in sketch mode on `sketch`, solved, through the session the
/// Board Sketch command opens.
fn board_app(sketch: SketchData) -> Signex {
    let path = std::env::temp_dir().join("conflict-steps.snxpcb");
    let (mut app, _task) = Signex::new();
    app.open_pcb_tab(path.clone(), "board".into(), empty_board());
    let mut session = BoardSketchSession::open(&path, &empty_board());
    session.editor.primitive_mut().sketch = Some(sketch);
    session.editor.with_parts(|state, content, primitive| {
        apply_sketch_edit(state, content, primitive, SketchEdit::ForceRebuild).expect("solvable");
    });
    app.interaction_state.board_sketch = Some(session);
    settle(&mut app);
    app
}

/// Run `edit` on the sketch in view as one undo step, as the constraint
/// tools and menus do; whether the sketch took it (a refused edit records
/// nothing and keeps its conflict).
fn sketch_step(app: &mut Signex, edit: SketchEdit) -> bool {
    let editor = app.active_footprint_editor_mut().expect("a sketch in view");
    let taken = editor.record_edit(None, |editor| {
        let before = editor.primitive().sketch.clone();
        let refused = editor
            .with_parts(|state, content, primitive| {
                apply_sketch_edit(state, content, primitive, edit)
            })
            .is_err();
        !refused && editor.primitive().sketch != before
    });
    settle(app);
    taken
}

/// Ctrl+Z in the main window, as the Edit menu runs it.
fn undo(app: &mut Signex) -> bool {
    let target = app.undo_target(None);
    let moved = app.step_undo_target(&target, true);
    settle(app);
    moved
}

/// Every place `app`'s sketch shows its conflicts says `expected`: the
/// canvas badge, the DOF state the chip and card read, the card and its
/// number and, on a board, the section title, in both Graphite themes.
fn assert_shown(app: &Signex, host: SketchHost, expected: usize, step: &str) {
    let editor = app.active_footprint_editor().expect("a sketch in view");
    let canvas = &editor.gui.state.canvas_text;
    assert_eq!(canvas.conflict_count, expected, "{host:?} {step}: badge");
    let fp = app
        .document_view
        .panel_ctx
        .footprint_editor
        .as_deref()
        .expect("the footprint editor panel context is built");
    assert_eq!(fp.sketch_host, host, "{step}");
    if host == SketchHost::Board {
        assert!(fp.board.is_some(), "{step}: the board's section");
    }
    let (badge, card, title) = conflicts(expected);
    if expected == 0 {
        assert!(canvas.conflict_badge.is_empty(), "{host:?} {step}");
        assert!(
            !matches!(fp.sketch_state.dof, Some(SketchDof::Over { .. })),
            "{host:?} {step}: {:?}",
            fp.sketch_state.dof
        );
    } else {
        assert_eq!(canvas.conflict_badge, badge, "{host:?} {step}");
        let over = SketchDof::Over {
            conflicts: expected,
        };
        assert_eq!(fp.sketch_state.dof, Some(over), "{host:?} {step}");
        // The canvas chip names the state the card counts.
        let chip = signex_i18n::ids::EDITORS_SKETCH_OVER_CONSTRAINED;
        assert_eq!(fp.sketch_state.label, chip, "{host:?} {step}");
    }
    for theme in THEMES {
        let shown = texts(app, fp, theme);
        if expected == 0 {
            let counted = shown
                .iter()
                .any(|t| t.text.starts_with("Over-constrained ·") || t.text.contains("CONFLICT"));
            assert!(!counted, "{host:?} {step} {theme:?}: {shown:#?}");
            continue;
        }
        let has = |label: &str| shown.iter().any(|t| t.text == label);
        assert!(has(&card), "{host:?} {step} {theme:?}: {shown:#?}");
        let number = format!("\u{2212}{expected}");
        assert!(has(&number), "{host:?} {step} {theme:?}: {shown:#?}");
        if host == SketchHost::Board {
            assert!(has(&title), "{step} {theme:?}: {shown:#?}");
        }
    }
}

/// The same edits on a footprint sketch and on a board sketch leave the
/// same count in every place: none, one for the refused 9 mm, none once
/// Undo restores a state the refusal never reached, one again, and none
/// once the 5 mm it fought is deleted.
#[test]
fn a_board_sketch_counts_conflicts_as_a_footprint_sketch_after_add_undo_and_delete() {
    for host in [SketchHost::Footprint, SketchHost::Board] {
        let (sketch, p1, p2) = two_points();
        let mut app = if host == SketchHost::Board {
            board_app(sketch)
        } else {
            footprint_app(sketch)
        };
        assert_shown(&app, host, 0, "opened");

        let first = distance(p1, p2, 5.0);
        assert!(sketch_step(&mut app, SketchEdit::AddConstraint(first)));
        assert_shown(&app, host, 0, "5 mm added");
        let clash = SketchEdit::AddConstraint(distance(p1, p2, 9.0));
        assert!(!sketch_step(&mut app, clash), "{host:?}: 9 mm is refused");
        assert_shown(&app, host, 1, "9 mm refused");

        assert!(undo(&mut app), "{host:?}: Undo takes the 5 mm back");
        assert_shown(&app, host, 0, "undone");

        let kept = distance(p1, p2, 5.0);
        let kept_id = kept.id;
        assert!(sketch_step(&mut app, SketchEdit::AddConstraint(kept)));
        let clash = SketchEdit::AddConstraint(distance(p1, p2, 9.0));
        assert!(!sketch_step(&mut app, clash), "{host:?}: 9 mm is refused");
        assert_shown(&app, host, 1, "9 mm refused again");

        let delete = SketchEdit::DeleteConstraint(kept_id);
        assert!(sketch_step(&mut app, delete), "{host:?}: the 5 mm goes");
        assert_shown(&app, host, 0, "the 5 mm deleted");
    }
}
