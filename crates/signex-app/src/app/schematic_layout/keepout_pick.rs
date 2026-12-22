//! A sheet keepout picked on the canvas (#4142). A keepout is a rule of the
//! project, not an object of the sheet, so it is picked apart from the
//! sheet's selection: a Select-tool click inside a shown keepout that selects
//! nothing on the sheet picks it; any other click, Esc and a box select drop
//! it. The picked keepout's mark takes [`PICKED_KEEPOUT_TONE`], by which
//! the canvas finds it and gives it the shared resize grips
//! (`canvas/grips/keepout.rs`). Delete removes it and a grip drop places it
//! anew (`resize_sheet_keepout` makes the same edit), each one step of the
//! project's rule history. Rules: `docs/DECISIONS.md`, 2026-12-20.

use std::path::{Path, PathBuf};

use signex_types::project::{Keepout, LayoutEditProblem, LayoutRules, SheetRuleScope};
use signex_types::schematic::{Aabb, Point};

use super::keepout::{keepout_place, shown_rule};
use crate::app::{Signex, Tool};
use crate::extension::points::MarkTone;

/// The tone of the picked keepout's mark: the accent the canvas highlights
/// in. Only the host draws keepout marks, so it names the picked one.
pub(crate) const PICKED_KEEPOUT_TONE: MarkTone = MarkTone::Accent;

/// The keepout picked on the canvas: the sheet it shows on, the rule that
/// holds it and its name there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeepoutPick {
    pub path: PathBuf,
    pub scope: SheetRuleScope,
    pub name: String,
}

impl Signex {
    /// Whether a canvas click may pick a keepout: the Select tool is on and
    /// nothing waits on the cursor.
    pub(crate) fn keepout_pick_armed(&self) -> bool {
        keepout_pick_armed(self)
    }

    /// After a canvas click at `at`: pick the topmost shown keepout under
    /// it when `armed` (read before the click) and the click left nothing
    /// selected on the sheet; else drop the pick.
    pub(crate) fn keepout_clicked(&mut self, at: Point, armed: bool) {
        keepout_clicked(self, at, armed)
    }

    /// The topmost keepout shown on the sheet in view whose area holds
    /// `at` (sheet mm), edges included.
    pub(crate) fn keepout_at(&self, at: Point) -> Option<KeepoutPick> {
        keepout_at(self, at)
    }

    /// Whether the keepout `name` of the `scope` rule is the one picked on
    /// the sheet at `path`.
    pub(crate) fn is_picked_keepout(
        &self,
        path: &Path,
        scope: &SheetRuleScope,
        name: &str,
    ) -> bool {
        is_picked_keepout(self, path, scope, name)
    }

    /// Esc with a keepout picked: the pick is dropped. Whether Esc was
    /// taken, which it is only when the pick was shown on the sheet in view.
    pub(crate) fn escape_keepout_pick(&mut self) -> bool {
        escape_keepout_pick(self)
    }

    /// A box select drops the keepout pick: one kind of selection at a time.
    pub(crate) fn drop_keepout_pick(&mut self) {
        drop_keepout_pick(self)
    }

    /// Delete with a keepout picked on the sheet in view and nothing
    /// selected on it: the keepout leaves its rule, one step of the
    /// project's rule history. Whether Delete was taken.
    pub(crate) fn delete_picked_keepout(&mut self) -> bool {
        delete_picked_keepout(self)
    }

    /// A grip drag left the picked keepout at `area` (sheet mm): its new
    /// place in its rule, measured from the inner border as Draw Keepout
    /// measures, one step of the project's rule history. Whether the rules
    /// changed.
    pub(crate) fn keepout_grip_dropped(&mut self, area: Aabb) -> bool {
        keepout_grip_dropped(self, area)
    }
}

fn keepout_pick_armed(app: &Signex) -> bool {
    let state = &app.interaction_state;
    let lasso_open = app.ui_state.lasso_polygon.is_some();
    state.current_tool == Tool::Select && state.placement.is_none() && !lasso_open
}

fn keepout_clicked(app: &mut Signex, at: Point, armed: bool) {
    let selected_nothing = app.interaction_state.active_canvas().selected.is_empty();
    let pick = if armed && selected_nothing {
        app.keepout_at(at)
    } else {
        None
    };
    app.ui_state.schematic_layout.picked_keepout = pick;
}

/// The area of `keepout` on a sheet whose inner border is `border`.
fn placed_area(border: &Aabb, keepout: &Keepout) -> Aabb {
    let (x, y) = (border.min_x + keepout.x, border.min_y + keepout.y);
    Aabb::new(x, y, x + keepout.w, y + keepout.h)
}

fn holds(area: &Aabb, at: Point) -> bool {
    (area.min_x..=area.max_x).contains(&at.x) && (area.min_y..=area.max_y).contains(&at.y)
}

fn keepout_at(app: &Signex, at: Point) -> Option<KeepoutPick> {
    let path = app.document_state.active_path.as_deref()?;
    let (border, rule) = shown_rule(app, path)?;
    let hit = (rule.keepouts.iter().rev()).find(|k| holds(&placed_area(&border, k), at))?;
    Some(KeepoutPick {
        path: path.to_path_buf(),
        scope: rule.applies.clone(),
        name: hit.name.clone(),
    })
}

fn is_picked_keepout(app: &Signex, path: &Path, scope: &SheetRuleScope, name: &str) -> bool {
    let picked = app.ui_state.schematic_layout.picked_keepout.as_ref();
    picked.is_some_and(|p| p.path == path && p.scope == *scope && p.name == name)
}

/// Whether `pick` is on the sheet in view and still shown there: keepouts
/// are shown, the rule that applies to the sheet is the pick's and holds
/// its name.
fn is_shown_in_view(app: &Signex, pick: &KeepoutPick) -> bool {
    let in_view = app.document_state.active_path.as_deref() == Some(pick.path.as_path());
    in_view
        && shown_rule(app, &pick.path).is_some_and(|(_, rule)| {
            rule.applies == pick.scope && rule.keepouts.iter().any(|k| k.name == pick.name)
        })
}

/// The pick, when it is shown on the sheet in view; a pick that is not
/// (hidden, another rule applies, gone) is dropped.
fn live_pick(app: &mut Signex) -> Option<KeepoutPick> {
    let pick = app.ui_state.schematic_layout.picked_keepout.clone()?;
    if is_shown_in_view(app, &pick) {
        return Some(pick);
    }
    app.ui_state.schematic_layout.picked_keepout = None;
    None
}

fn escape_keepout_pick(app: &mut Signex) -> bool {
    let shown = live_pick(app).is_some();
    drop_keepout_pick(app);
    shown
}

fn drop_keepout_pick(app: &mut Signex) {
    app.ui_state.schematic_layout.picked_keepout = None;
}

fn delete_picked_keepout(app: &mut Signex) -> bool {
    if !app.interaction_state.active_canvas().selected.is_empty() {
        return false;
    }
    let Some(pick) = live_pick(app) else {
        return false;
    };
    app.ui_state.schematic_layout.picked_keepout = None;
    edit_picked_rule(app, &pick, |rules| {
        rules.remove_keepout(&pick.scope, &pick.name)
    });
    true
}

fn keepout_grip_dropped(app: &mut Signex, area: Aabb) -> bool {
    let Some(pick) = live_pick(app) else {
        return false;
    };
    let Some(border) = app.sheet_inner_border(&pick.path) else {
        return false;
    };
    let a = Point::new(area.min_x, area.min_y);
    let b = Point::new(area.max_x, area.max_y);
    let place = keepout_place(&border, a, b);
    edit_picked_rule(app, &pick, |rules| {
        rules.set_keepout_place(&pick.scope, &pick.name, place)
    })
}

/// `edit` on the rules of the project the picked keepout's sheet is in,
/// through the path the rule commands take; whether the rules changed. A
/// refusal is logged.
fn edit_picked_rule(
    app: &mut Signex,
    pick: &KeepoutPick,
    edit: impl FnOnce(&mut LayoutRules) -> Result<(), LayoutEditProblem>,
) -> bool {
    let Some(project) = app
        .document_state
        .document_project(&pick.path)
        .map(|p| p.id)
    else {
        return false;
    };
    match app.edit_layout_rules_from_ui(project, edit) {
        Ok(changed) => changed,
        Err(why) => {
            crate::diagnostics::log_warning(why);
            false
        }
    }
}
