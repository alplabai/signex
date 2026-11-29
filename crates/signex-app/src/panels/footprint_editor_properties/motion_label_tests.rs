//! #3242 (Caner 2026-11-28): each free-motion line names what moves, a
//! closed shape by its role or its Roles row name, else an entity by kind
//! and creation order, and says how it moves.

use std::path::PathBuf;

use signex_i18n::I18n;
use signex_library::{Footprint, FootprintFile};
use signex_sketch::id::SketchEntityId;
use signex_sketch::solver::free_motion::MotionKind;
use signex_types::sketch::{SketchHost, SketchRole};
use signex_types::theme::{ThemeId, theme_tokens};

use super::super::body::Ctx;
use super::{motion_label, object_name};
use crate::app::{FootprintDocument, Signex, TabInfo, TabKind};
use crate::library::editor::footprint::sketch_mode::roles::ProfileRoleRow;
use crate::panels::{
    EntityNameKind, EntityOrdinal, FootprintEditorPanelContext, FreeMotionSummary, MotionObject,
    PanelPalette,
};

const PATH: &str = "motion-label-tests.snxfpt";

fn panel_ctx() -> (Signex, FootprintEditorPanelContext) {
    let path = PathBuf::from(PATH);
    let file = FootprintFile::from_footprint(Footprint::empty("MOTIONS"));
    let (mut app, _task) = Signex::new();
    app.document_state
        .footprint_editors
        .insert(path.clone(), FootprintDocument::new(path.clone(), file));
    app.document_state.tabs.push(TabInfo {
        title: "MOTIONS".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path),
    });
    app.document_state.active_tab = 0;
    app.refresh_panel_ctx();
    let fp = app
        .document_view
        .panel_ctx
        .footprint_editor
        .as_deref()
        .cloned()
        .expect("the footprint editor panel context is built");
    (app, fp)
}

fn entity(kind: EntityNameKind, ordinal: usize) -> MotionObject {
    MotionObject::Entity(EntityOrdinal { kind, ordinal })
}

/// The line of `motion` in en-US, read with `fp`.
fn line_of(app: &Signex, fp: &FootprintEditorPanelContext, motion: FreeMotionSummary) -> String {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let i18n = I18n::en_us();
    let cx = Ctx {
        fp,
        palette: PanelPalette::from_tokens(&tokens),
        tokens: &tokens,
        collapsed: &app.document_view.panel_ctx.collapsed_sections,
        unit: signex_types::coord::Unit::Mm,
        i18n: &i18n,
    };
    motion_label(&motion, cx)
        .into_string()
        .replace(['\u{2068}', '\u{2069}'], "")
}

fn motion(
    object: MotionObject,
    kind: MotionKind,
    pivot: Option<MotionObject>,
) -> FreeMotionSummary {
    FreeMotionSummary {
        focus_entity_id: SketchEntityId::new(),
        object,
        kind,
        pivot,
    }
}

#[test]
fn each_class_names_the_object_and_how_it_moves() {
    let (app, fp) = panel_ctx();
    let point = entity(EntityNameKind::Point, 2);
    let line = entity(EntityNameKind::Line, 3);
    let diagonal = std::f64::consts::FRAC_1_SQRT_2;
    let cases = [
        (
            motion(point, MotionKind::SlideX, None),
            "Point 2: slides along X",
        ),
        (
            motion(point, MotionKind::SlideY, None),
            "Point 2: slides along Y",
        ),
        (
            motion(
                point,
                MotionKind::SlideAlongLine {
                    line: SketchEntityId::new(),
                },
                None,
            ),
            "Point 2: slides along its line",
        ),
        (
            motion(
                point,
                MotionKind::Slide {
                    dx: diagonal,
                    dy: diagonal,
                },
                None,
            ),
            "Point 2: slides at 45.0°",
        ),
        (
            motion(
                line,
                MotionKind::Rotate {
                    about: SketchEntityId::new(),
                },
                Some(entity(EntityNameKind::Point, 1)),
            ),
            "Line 3: rotates about Point 1",
        ),
        (
            motion(
                entity(EntityNameKind::Circle, 1),
                MotionKind::ChangeSize,
                None,
            ),
            "Circle 1: changes size",
        ),
    ];
    for (motion, expected) in cases {
        assert_eq!(line_of(&app, &fp, motion), expected);
    }
}

/// A closed shape reads its role, else its Roles row name; one the panel
/// does not list reads its entity.
#[test]
fn a_closed_shape_is_named_by_its_role_else_as_the_roles_rows_name_it() {
    let (app, mut fp) = panel_ctx();
    fp.sketch_host = SketchHost::Board;
    let (slot, plain, unlisted) = (
        SketchEntityId::new(),
        SketchEntityId::new(),
        SketchEntityId::new(),
    );
    let row = |seed, role| ProfileRoleRow {
        seed,
        edges: 4,
        role,
        pad_number: None,
        pad_name: None,
        bakes_as: None,
        options: Vec::new(),
        instances: None,
    };
    fp.profile_roles = vec![
        row(slot, SketchRole::Slot),
        row(plain, SketchRole::Unassigned),
    ];
    let shape = |seed| MotionObject::Profile {
        seed,
        entity: EntityOrdinal {
            kind: EntityNameKind::Line,
            ordinal: 5,
        },
    };
    let slide = |seed| motion(shape(seed), MotionKind::SlideX, None);
    assert_eq!(line_of(&app, &fp, slide(slot)), "Slot: slides along X");
    assert_eq!(
        line_of(&app, &fp, slide(plain)),
        "Profile 2 · 4 edges: slides along X"
    );
    assert_eq!(
        line_of(&app, &fp, slide(unlisted)),
        "Line 5: slides along X"
    );

    // The pivot goes through the same naming.
    let tokens = theme_tokens(ThemeId::GraphiteLight);
    let i18n = I18n::en_us();
    let cx = Ctx {
        fp: &fp,
        palette: PanelPalette::from_tokens(&tokens),
        tokens: &tokens,
        collapsed: &app.document_view.panel_ctx.collapsed_sections,
        unit: signex_types::coord::Unit::Mm,
        i18n: &i18n,
    };
    assert_eq!(object_name(&shape(slot), cx), "Slot");
}
