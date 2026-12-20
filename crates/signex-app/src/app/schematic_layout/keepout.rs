//! Sheet keepouts on the canvas (#3666, mockup row m233): the Draw Keepout
//! tool, whose rectangle becomes a keepout of the sheet's template (or
//! size) rule through the commands' path, and the dashed overlay of View ▸
//! Show Sheet Keepouts. A keepout is stored in mm from the top-left corner
//! of the frame's inner border (Caner 2026-12-08), the corner ERC measures
//! it from (`signex_output::erc_layout::sheet_inner_border`).

use std::path::Path;

use iced::Task;
use signex_i18n::{ids, t};
use signex_types::project::{Keepout, SheetRule, SheetRuleScope};
use signex_types::schematic::{Aabb, Point};

use super::keepout_pick::PICKED_KEEPOUT_TONE;
use super::sheet_cells::next_keepout_name;
use crate::app::{Message, Signex, Tool, ToolMessage};
use crate::canvas::ShapePreviewKind;
use crate::canvas_marks::{MarkInput, MarkKind};
use crate::extension::points::{MarkAnchor, MarkTone};

/// Keepouts are stored to 0.01 mm.
fn hundredths(mm: f64) -> f64 {
    (mm * 100.0).round() / 100.0
}

/// The place and size of a rectangle drawn from `a` to `b` (paper mm, y
/// down) as a keepout of a sheet whose inner border is `border`: from the
/// border's top-left corner, whichever corner the drag started at.
pub(crate) fn keepout_place(border: &Aabb, a: Point, b: Point) -> [f64; 4] {
    [
        hundredths(a.x.min(b.x) - border.min_x),
        hundredths(a.y.min(b.y) - border.min_y),
        hundredths((a.x - b.x).abs()),
        hundredths((a.y - b.y).abs()),
    ]
}

impl Signex {
    /// The inner border of the sheet at `path` on the template it draws
    /// with; `None` when it draws none or is not open.
    pub(crate) fn sheet_inner_border(&self, path: &Path) -> Option<Aabb> {
        let sheet = self.document_state.engines.get(path)?.document();
        let template = self.ui_state.sheet_templates.for_sheet(sheet);
        signex_output::erc_layout::sheet_inner_border(sheet, &template)
    }

    /// Draw Keepout: the rectangle tool on the sheet in view, which must be
    /// a sheet of a project.
    pub(crate) fn start_keepout_tool(&mut self) -> Task<Message> {
        let on_project_sheet = self
            .document_state
            .active_path
            .as_deref()
            .filter(|path| self.document_state.engines.contains_key(*path))
            .and_then(|path| self.document_state.document_project(path))
            .is_some();
        if !on_project_sheet {
            let line = t!(self.ui_state.i18n, ids::DIALOG_ERC_LAYOUT_DRAW_NO_SHEET);
            crate::diagnostics::log_info(line.into_string());
            return Task::none();
        }
        self.update(Message::Tool(ToolMessage::SelectTool(Tool::SheetKeepout)))
    }

    /// The status-bar prompt while the keepout tool is on, as the Measure
    /// tool's: the first corner, then the opposite one.
    pub(crate) fn keepout_status(&self, window_id: iced::window::Id) -> Option<String> {
        if self.interaction_state.current_tool != Tool::SheetKeepout {
            return None;
        }
        let canvas = self.interaction_state.canvas_for_window(window_id);
        let id = match canvas.shape_anchor {
            Some(_) => ids::PANELS_STATUS_BAR_KEEPOUT_SECOND,
            None => ids::PANELS_STATUS_BAR_KEEPOUT_FIRST,
        };
        Some(self.ui_state.i18n.message_plain(id, &[]))
    }

    /// One snapped click of the keepout tool: the first anchors a corner,
    /// the second the opposite one, and the keepout is added.
    pub(crate) fn keepout_tool_click(&mut self, world_x: f64, world_y: f64) {
        let point = Point::new(world_x, world_y);
        let Some(a) = self.interaction_state.shape_anchor.take() else {
            self.set_shape_anchor(Some((point, ShapePreviewKind::Keepout)));
            return;
        };
        self.set_shape_anchor(None);
        self.add_drawn_keepout(a, point);
        self.interaction_state.current_tool = Tool::Select;
        self.interaction_state.active_canvas_mut().tool_preview = None;
    }

    /// The rectangle from `a` to `b` on the sheet in view becomes a keepout
    /// of the sheet's rule, one step of the project's rule history.
    pub(crate) fn add_drawn_keepout(&mut self, a: Point, b: Point) {
        let i18n = self.ui_state.i18n.clone();
        let Some(path) = self.document_state.active_path.clone() else {
            return;
        };
        let Some(border) = self.sheet_inner_border(&path) else {
            let line = t!(i18n, ids::DIALOG_ERC_LAYOUT_DRAW_NO_BORDER);
            crate::diagnostics::log_warning(line.into_string());
            return;
        };
        let (Some(project), Some(engine)) = (
            self.document_state.document_project(&path).map(|p| p.id),
            self.document_state.engines.get(&path),
        ) else {
            return;
        };
        let scope = SheetRuleScope::of_sheet(engine.document());
        let [x, y, w, h] = keepout_place(&border, a, b);
        let stored = self
            .document_state
            .project_by_id(project)
            .and_then(|p| p.data.rules.as_ref())
            .and_then(|rules| rules.layout.clone())
            .unwrap_or_default();
        let name = next_keepout_name(&stored, &scope, |n| {
            i18n.message_plain(ids::DIALOG_ERC_LAYOUT_KEEPOUT_NAME, &[("n", n.into())])
        });
        let keepout = Keepout {
            name,
            x,
            y,
            w,
            h,
            unknown: Default::default(),
        };
        if let Err(why) =
            self.edit_layout_rules_from_ui(project, |rules| rules.add_keepout(&scope, keepout))
        {
            crate::diagnostics::log_warning(why);
        }
    }

    /// The dashed keepouts of the rule the sheet at `path` is checked with,
    /// while View ▸ Show Sheet Keepouts is on, and the keepout the Draw
    /// Keepout tool's second click adds with the cursor where it is (#4142).
    pub(crate) fn sheet_keepout_marks(&self, path: &Path) -> Vec<MarkInput> {
        let mut marks = shown_keepout_marks(self, path);
        marks.extend(drawn_keepout_mark(self, path));
        marks
    }
}

/// The inner border of the sheet at `path` and the rule whose keepouts show
/// on it, while View ▸ Show Sheet Keepouts is on.
pub(super) fn shown_rule<'a>(app: &'a Signex, path: &Path) -> Option<(Aabb, &'a SheetRule)> {
    if !app.ui_state.schematic_layout.keepouts_shown {
        return None;
    }
    let border = app.sheet_inner_border(path)?;
    let sheet = app.document_state.engines.get(path)?.document();
    let project = app.document_state.document_project(path)?;
    let size = SheetRuleScope::size_token(&sheet.paper_size);
    let rules = project.data.rules.as_ref()?.layout.as_ref()?;
    let rule = rules.sheet_rule_for(sheet.page_template.as_deref(), &size)?;
    Some((border, rule))
}

/// The dashed marks of the shown keepouts, the picked one in its tone.
fn shown_keepout_marks(app: &Signex, path: &Path) -> Vec<MarkInput> {
    let Some((border, rule)) = shown_rule(app, path) else {
        return Vec::new();
    };
    let mark = |k: &Keepout| {
        let mut mark = keepout_mark(&border, [k.x, k.y, k.w, k.h]);
        if app.is_picked_keepout(path, &rule.applies, &k.name) {
            mark.tone = PICKED_KEEPOUT_TONE;
        }
        mark
    };
    rule.keepouts.iter().map(mark).collect()
}

/// The mark of the keepout the Draw Keepout tool adds at the snapped cursor,
/// on the sheet in view while its first corner is down and placement runs.
fn drawn_keepout_mark(app: &Signex, path: &Path) -> Option<MarkInput> {
    let state = &app.interaction_state;
    let on_this_sheet = app.document_state.active_path.as_deref() == Some(path);
    if state.current_tool != Tool::SheetKeepout || !on_this_sheet {
        return None;
    }
    let canvas = state.active_canvas();
    let Some((a, ShapePreviewKind::Keepout)) = canvas.shape_anchor else {
        return None;
    };
    if canvas.placement_paused {
        return None;
    }
    let (x, y) = app.snap_to_grid(app.ui_state.cursor_x, app.ui_state.cursor_y);
    let border = app.sheet_inner_border(path)?;
    let place = keepout_place(&border, a, Point::new(x, y));
    Some(keepout_mark(&border, place))
}

/// The dashed mark of a keepout placed at `[x, y, w, h]` from `border`'s
/// top-left corner.
fn keepout_mark(border: &Aabb, [x, y, w, h]: [f64; 4]) -> MarkInput {
    MarkInput {
        anchor: MarkAnchor::Point {
            x_mm: border.min_x + x,
            y_mm: border.min_y + y,
        },
        kind: MarkKind::Area { w_mm: w, h_mm: h },
        tone: MarkTone::Warning,
    }
}
