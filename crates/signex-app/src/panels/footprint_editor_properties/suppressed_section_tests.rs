//! The Suppressed constraints section (#2687) and the conflict row's Show
//! conflicts button (#3015), Caner 2026-11-28: listed and cleared in both
//! Graphite themes, absent with nothing suppressed or on a board, and the
//! button selects and frames the conflict.

use std::path::PathBuf;

use iced::Widget as _;
use iced::widget::Column;
use signex_i18n::I18n;
use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::constraint::{Constraint, ConstraintKind, DimTarget};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::{ConstraintId, SketchEntityId};
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::sketch::SketchHost;
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};

use super::super::conflicts::{ConflictRowView, conflict_row, show_conflicts_button};
use super::*;
use crate::app::{FootprintDocument, Signex, TabInfo, TabKind};
use crate::layout_probe::{lay_out_texts, messages_on_click, probe_points};
use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit;
use crate::library::editor::footprint::sketch_mode::{SketchCanvasMsg, SketchEdit};
use crate::library::editor::footprint::state::sketch_overlay::ValueTarget;
use crate::library::editor::footprint::updates::apply_footprint_primitive_edit;
use crate::library::messages::FootprintEditorMsg;
use crate::panels::{FootprintEditorPanelContext, PanelPalette, SketchFixMsg};

const PATH: &str = "suppressed-section-tests.snxfpt";
const DOCK: iced::Size = iced::Size::new(300.0, 2000.0);
const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

/// P1 fixed, P2 5 mm away held by `first`, and `second`, a second 5 mm
/// distance between them; `second` suppressed when `suppressed`.
fn editor(suppressed: bool) -> (FootprintDocument, ConstraintId, ConstraintId) {
    let plane = PlaneId::new();
    let (p1, p2) = (SketchEntityId::new(), SketchEntityId::new());
    let (first, second) = (ConstraintId::new(), ConstraintId::new());
    let distance = |id, suppressed| Constraint {
        id,
        kind: ConstraintKind::DistancePtPt {
            p1,
            p2,
            target: DimTarget::Literal(5.0),
        },
        suppressed,
    };
    let mut fp = Footprint::empty("SUPPRESSED");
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
            distance(first, false),
            distance(second, suppressed),
        ],
        ..SketchData::default()
    });
    let mut editor = FootprintDocument::new(PathBuf::from(PATH), FootprintFile::from_footprint(fp));
    editor.with_parts(|state, primitive| {
        apply_sketch_edit(state, primitive, SketchEdit::ForceRebuild).expect("solvable");
    });
    editor.set_dirty(false);
    (editor, first, second)
}

fn app_with(editor: FootprintDocument) -> Signex {
    let path = PathBuf::from(PATH);
    let (mut app, _task) = Signex::new();
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "SUPPRESSED".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path),
    });
    app.document_state.active_tab = 0;
    app.refresh_panel_ctx();
    app
}

fn panel_ctx(app: &Signex) -> FootprintEditorPanelContext {
    app.document_view
        .panel_ctx
        .footprint_editor
        .as_deref()
        .cloned()
        .expect("the footprint editor panel context is built")
}

fn the_editor(app: &mut Signex) -> &mut FootprintDocument {
    app.document_state
        .footprint_editors
        .get_mut(&PathBuf::from(PATH))
        .expect("the tab's editor")
}

/// The section alone, for `fp` drawn with `tokens`.
fn section_of<'a>(
    app: &'a Signex,
    fp: &'a FootprintEditorPanelContext,
    tokens: &'a ThemeTokens,
    i18n: &'a I18n,
) -> Element<'a, PanelMsg> {
    let cx = Ctx {
        fp,
        palette: PanelPalette::from_tokens(tokens),
        tokens,
        collapsed: &app.document_view.panel_ctx.collapsed_sections,
        unit: signex_types::coord::Unit::Mm,
        i18n,
    };
    view(Column::new(), cx).boxed()
}

fn texts(element: Element<'_, PanelMsg>) -> Vec<String> {
    lay_out_texts(element, DOCK)
        .into_iter()
        .map(|t| t.text.replace(['\u{2068}', '\u{2069}'], ""))
        .collect()
}

/// The sketch fixes among `messages`.
fn fixes(messages: Vec<PanelMsg>) -> Vec<SketchFixMsg> {
    messages
        .into_iter()
        .filter_map(|msg| match msg {
            PanelMsg::SketchFix(fix) => Some(fix),
            _ => None,
        })
        .collect()
}

fn send(app: &mut Signex, fix: SketchFixMsg) {
    drop(
        app.update(crate::app::Message::Dock(crate::dock::DockMessage::Panel(
            PanelMsg::SketchFix(fix),
        ))),
    );
}

#[test]
fn the_section_lists_a_suppressed_constraint_and_unticking_clears_it() {
    let (editor, _, second) = editor(true);
    let mut app = app_with(editor);
    let i18n = I18n::en_us();
    let fp = panel_ctx(&app);
    assert_eq!(fp.suppressed_constraints.len(), 1);
    assert_eq!(fp.suppressed_constraints[0].constraint_id, second);
    let untick = SketchFixMsg::ConstraintSuppressToggled {
        constraint: second,
        suppressed: false,
    };
    for theme in THEMES {
        let tokens = theme_tokens(theme);
        let shown = texts(section_of(&app, &fp, &tokens, &i18n));
        assert!(
            shown
                .iter()
                .any(|t| t.eq_ignore_ascii_case("Suppressed constraints")),
            "{theme:?}: {shown:?}"
        );
        assert!(
            shown.iter().any(|t| t.starts_with("Distance — 5.00")),
            "{theme:?}: {shown:?}"
        );
        // #3242: the catalog name, never the solver's.
        assert!(
            !shown.iter().any(|t| t.contains("DistancePtPt")),
            "{theme:?}: {shown:?}"
        );
        let pressed = messages_on_click(section_of(&app, &fp, &tokens, &i18n), DOCK, "Suppressed");
        assert_eq!(fixes(pressed), std::slice::from_ref(&untick), "{theme:?}");
    }

    send(&mut app, untick);
    let is_suppressed = |app: &mut Signex| {
        the_editor(app)
            .primitive()
            .sketch
            .as_ref()
            .is_some_and(|s| s.is_suppressed(second))
    };
    assert!(!is_suppressed(&mut app), "unticking switches it on");
    app.refresh_panel_ctx();
    assert!(panel_ctx(&app).suppressed_constraints.is_empty());

    assert!(the_editor(&mut app).undo(), "one undo step");
    assert!(is_suppressed(&mut app), "undo suppresses it again");
}

#[test]
fn the_section_is_absent_with_none_suppressed_or_on_a_board() {
    let i18n = I18n::en_us();
    let (plain, ..) = editor(false);
    let app = app_with(plain);
    let fp = panel_ctx(&app);
    for theme in THEMES {
        let tokens = theme_tokens(theme);
        assert!(texts(section_of(&app, &fp, &tokens, &i18n)).is_empty());
    }

    let (suppressed, ..) = editor(true);
    let app = app_with(suppressed);
    let mut fp = panel_ctx(&app);
    fp.sketch_host = SketchHost::Board;
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    assert!(texts(section_of(&app, &fp, &tokens, &i18n)).is_empty());
}

/// Every point of a `width` x `height` box, 4 px apart.
fn grid(width: f32, height: f32) -> Vec<iced::Point> {
    let mut points = Vec::new();
    let mut y = 2.0;
    while y < height {
        let mut x = 2.0;
        while x < width {
            points.push(iced::Point::new(x, y));
            x += 4.0;
        }
        y += 4.0;
    }
    points
}

/// The sketch fixes a hover-and-click sweep over `element` publishes, and
/// the tooltips it shows.
fn sweep(element: Element<'_, PanelMsg>) -> (Vec<SketchFixMsg>, Vec<String>) {
    let size = iced::Size::new(300.0, 40.0);
    let mut clicked = Vec::new();
    let mut tips = Vec::new();
    for point in probe_points(element, size, &grid(size.width, size.height)) {
        clicked.extend(fixes(point.clicked));
        tips.extend(point.tips);
    }
    (clicked, tips)
}

#[test]
fn a_conflict_row_offers_show_conflicts_and_greys_it_without_one() {
    let i18n = I18n::en_us();
    let constraint = ConstraintId::new();
    let row = ConflictRowView {
        constraint,
        label: "Distance".into(),
        focus: None,
        dimension: false,
    };
    let (clicked, tips) = sweep(conflict_row(&row, None, &i18n));
    assert!(
        clicked.contains(&SketchFixMsg::ConflictsShowClicked(constraint)),
        "{clicked:?}"
    );
    assert!(tips.iter().any(|t| t == "Show conflicts"), "{tips:?}");

    let (clicked, tips) = sweep(show_conflicts_button(constraint, false, &i18n));
    assert!(clicked.is_empty(), "greyed: {clicked:?}");
    assert!(tips.iter().any(|t| t == "No conflicts"), "{tips:?}");
}

/// The row button does what the menu row does: it selects the entities of
/// the conflict and frames them.
#[test]
fn the_row_button_selects_and_frames_the_conflict() {
    let (mut editor, _, second) = editor(false);
    let canvas = |editor: &mut FootprintDocument, msg| {
        apply_footprint_primitive_edit(editor, FootprintEditorMsg::SketchCanvas(msg));
    };
    canvas(
        &mut editor,
        SketchCanvasMsg::ValueEditOpened(ValueTarget::Constraint(second)),
    );
    canvas(&mut editor, SketchCanvasMsg::ValueTyped('9'));
    canvas(&mut editor, SketchCanvasMsg::ValueCommitted);
    assert!(!editor.state.conflict.is_empty(), "the 9 mm clashed");
    editor.state.fit_pending = false;
    let mut app = app_with(editor);

    send(&mut app, SketchFixMsg::ConflictsShowClicked(second));
    let editor = the_editor(&mut app);
    assert!(
        editor.state.selected_sketch.is_some(),
        "the conflict is selected"
    );
    assert!(editor.state.selected_sketch_secondary.is_some());
    assert!(editor.state.fit_pending, "a fit is asked for");
    assert!(editor.state.sketch_overlay.frame_mm.is_some(), "framed");
}
