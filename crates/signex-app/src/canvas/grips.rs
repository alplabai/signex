//! Resize grips of selected objects (#4142). A kind with grips implements
//! [`Grippable`]: where its grips sit, what a drag of one makes of it and the
//! [`GripDrop`] its release sends (`EditMsg::GripDropped`: one engine command
//! and one undo step, `app/handlers/canvas/grip_drop.rs`). The press, follow,
//! release and drawing are shared, and a held grip previews the object
//! through its own drawing code (`draw/object_preview.rs`). The timing grip
//! shares the hit test and the grip square.

use super::*;
use signex_types::schematic::{
    Aabb, ChildSheet, HarnessConnector, HarnessGrip, Point as SheetPoint, SchDirective, SchDrawing,
    SchematicSheet, SelectedItem, SelectedKind, ShapeGrip,
};

mod keepout;
mod merge;
use keepout::PlacedKeepout;
pub use merge::{DropCancelled, GripMove};

/// How near (screen px) a press must land to a grip to take it.
const GRIP_HIT_PX: f32 = 7.0;
/// How far (screen px) the pointer must leave the press before a held grip
/// follows it, so a click on a grip resizes nothing.
const GRIP_DRAG_PX: f32 = 3.0;
/// Half the side of the grip square, screen px.
const GRIP_HALF_PX: f32 = 6.0;

/// What a grip drag commits: the object when the drag began and as the drag
/// left it, applied to the object as it is at the release
/// ([`GripMove::onto`]). Each move is boxed: it holds two copies of its
/// object, and the edit message carries it.
#[derive(Debug, Clone, PartialEq)]
pub enum GripDrop {
    HarnessConnector(Box<GripMove<HarnessConnector>>),
    /// A graphic shape: rectangle, round rectangle, circle, ellipse, arc or
    /// polygon.
    Drawing(Box<GripMove<SchDrawing>>),
    /// A sheet symbol: its top-left corner and size, committed as its new
    /// bounds.
    ChildSheet(Box<GripMove<ChildSheet>>),
    /// A Net Blanket or Compile Mask region.
    Directive(Box<GripMove<SchDirective>>),
    /// The picked sheet keepout: its area on the sheet, sheet mm.
    Keepout(Aabb),
}

/// An object kind with grips.
pub(in crate::canvas) trait Grippable:
    Clone + PartialEq + std::fmt::Debug
{
    type Grip: Copy + PartialEq + std::fmt::Debug;
    /// The object's id, to find the one a held grip holds.
    fn id(&self) -> uuid::Uuid;
    /// Each grip and where it sits, world mm.
    fn grips(&self) -> Vec<(Self::Grip, SheetPoint)>;
    /// The object with `grip` dragged to `to` (world mm), on a grid of
    /// `grid_mm` (none at zero).
    fn dragged(&self, grip: Self::Grip, to: SheetPoint, grid_mm: f64) -> Self;
    /// A sheet holding only the object, drawn as the drag's preview.
    fn preview(&self) -> SchematicSheet;
    /// What a release of `moved` sends.
    fn dropped(moved: GripMove<Self>) -> GripDrop;
    /// The held grip of `drag`, when it holds this kind.
    fn held(drag: &GripDrag) -> Option<&Held<Self>>;
}

impl Grippable for HarnessConnector {
    type Grip = HarnessGrip;

    fn id(&self) -> uuid::Uuid {
        self.uuid
    }

    fn grips(&self) -> Vec<(HarnessGrip, SheetPoint)> {
        [HarnessGrip::Tip, HarnessGrip::Flat]
            .into_iter()
            .map(|grip| (grip, self.grip_point(grip)))
            .collect()
    }

    fn dragged(&self, grip: HarnessGrip, to: SheetPoint, grid_mm: f64) -> Self {
        self.resized_by_grip(grip, to, grid_mm)
    }

    fn preview(&self) -> SchematicSheet {
        super::draw::one_connector_sheet(self.clone())
    }

    fn dropped(moved: GripMove<Self>) -> GripDrop {
        GripDrop::HarnessConnector(Box::new(moved))
    }

    fn held(drag: &GripDrag) -> Option<&Held<Self>> {
        match drag {
            GripDrag::HarnessConnector(held) => Some(held),
            _ => None,
        }
    }
}

impl Grippable for SchDrawing {
    type Grip = ShapeGrip;

    fn id(&self) -> uuid::Uuid {
        self.uuid()
    }

    fn grips(&self) -> Vec<(ShapeGrip, SheetPoint)> {
        SchDrawing::grips(self)
    }

    fn dragged(&self, grip: ShapeGrip, to: SheetPoint, grid_mm: f64) -> Self {
        self.resized_by_grip(grip, to, grid_mm)
    }

    fn preview(&self) -> SchematicSheet {
        let mut sheet = SchematicSheet::default();
        sheet.drawings.push(self.clone());
        sheet
    }

    fn dropped(moved: GripMove<Self>) -> GripDrop {
        GripDrop::Drawing(Box::new(moved))
    }

    fn held(drag: &GripDrag) -> Option<&Held<Self>> {
        match drag {
            GripDrag::Drawing(held) => Some(held),
            _ => None,
        }
    }
}

impl Grippable for ChildSheet {
    type Grip = ShapeGrip;

    fn id(&self) -> uuid::Uuid {
        self.uuid
    }

    fn grips(&self) -> Vec<(ShapeGrip, SheetPoint)> {
        ChildSheet::grips(self)
    }

    fn dragged(&self, grip: ShapeGrip, to: SheetPoint, grid_mm: f64) -> Self {
        let min_edge = signex_engine::MIN_CHILD_SHEET_EDGE_MM;
        self.resized_by_grip(grip, to, grid_mm, min_edge)
    }

    fn preview(&self) -> SchematicSheet {
        let mut sheet = SchematicSheet::default();
        sheet.child_sheets.push(self.clone());
        sheet
    }

    fn dropped(moved: GripMove<Self>) -> GripDrop {
        GripDrop::ChildSheet(Box::new(moved))
    }

    fn held(drag: &GripDrag) -> Option<&Held<Self>> {
        match drag {
            GripDrag::ChildSheet(held) => Some(held),
            _ => None,
        }
    }
}

impl Grippable for SchDirective {
    type Grip = ShapeGrip;

    fn id(&self) -> uuid::Uuid {
        self.uuid()
    }

    fn grips(&self) -> Vec<(ShapeGrip, SheetPoint)> {
        SchDirective::grips(self)
    }

    fn dragged(&self, grip: ShapeGrip, to: SheetPoint, grid_mm: f64) -> Self {
        self.resized_by_grip(grip, to, grid_mm)
    }

    fn preview(&self) -> SchematicSheet {
        let mut sheet = SchematicSheet::default();
        sheet.directives.push(self.clone());
        sheet
    }

    fn dropped(moved: GripMove<Self>) -> GripDrop {
        GripDrop::Directive(Box::new(moved))
    }

    fn held(drag: &GripDrag) -> Option<&Held<Self>> {
        match drag {
            GripDrag::Directive(held) => Some(held),
            _ => None,
        }
    }
}

/// One grip held: the object when the drag began and as it is now.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::canvas) struct Held<K: Grippable> {
    grip: K::Grip,
    from: K,
    now: K,
}

impl<K: Grippable> Held<K> {
    fn new(grip: K::Grip, object: &K) -> Self {
        Self {
            grip,
            from: object.clone(),
            now: object.clone(),
        }
    }

    fn follow(&mut self, to: SheetPoint, grid_mm: f64) {
        self.now = self.from.dragged(self.grip, to, grid_mm);
    }

    /// One edit when the object changed, else nothing.
    fn dropped(self) -> canvas::Action<Message> {
        if self.now == self.from {
            return canvas::Action::capture();
        }
        let drop = K::dropped(GripMove {
            from: self.from,
            now: self.now,
        });
        canvas::Action::publish(Message::Edit(crate::app::EditMsg::GripDropped(drop)))
    }
}

/// The grip drag in flight, by kind.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::canvas) enum GripDrag {
    HarnessConnector(Held<HarnessConnector>),
    Drawing(Held<SchDrawing>),
    ChildSheet(Held<ChildSheet>),
    Directive(Held<SchDirective>),
    Keepout(Held<PlacedKeepout>),
}

impl GripDrag {
    fn follow(&mut self, to: SheetPoint, grid_mm: f64) {
        match self {
            Self::HarnessConnector(held) => held.follow(to, grid_mm),
            Self::Drawing(held) => held.follow(to, grid_mm),
            Self::ChildSheet(held) => held.follow(to, grid_mm),
            Self::Directive(held) => held.follow(to, grid_mm),
            Self::Keepout(held) => held.follow(to, grid_mm),
        }
    }

    /// What the release does.
    pub(in crate::canvas) fn dropped(self) -> canvas::Action<Message> {
        match self {
            Self::HarnessConnector(held) => held.dropped(),
            Self::Drawing(held) => held.dropped(),
            Self::ChildSheet(held) => held.dropped(),
            Self::Directive(held) => held.dropped(),
            Self::Keepout(held) => held.dropped(),
        }
    }
}

/// Whether a held grip or handle follows the pointer at `at` (screen px):
/// once it has left the press point by [`GRIP_DRAG_PX`], and from then on.
/// Every grip and handle drag shares the one press point, so a click on any
/// of them changes nothing.
pub(in crate::canvas) fn left_the_press(press: &mut Option<iced::Point>, at: iced::Point) -> bool {
    let still_a_click =
        press.is_some_and(|press| (at.x - press.x).hypot(at.y - press.y) <= GRIP_DRAG_PX);
    if !still_a_click {
        *press = None;
    }
    !still_a_click
}

/// Of `candidates` (a grip's screen point and what a press there takes), the
/// nearest within `hit_px` of `at`; the first wins a tie.
pub(in crate::canvas) fn nearest_grip<T>(
    at: iced::Point,
    hit_px: f32,
    candidates: impl IntoIterator<Item = (iced::Point, T)>,
) -> Option<T> {
    let mut best: Option<(f32, T)> = None;
    for (grip, value) in candidates {
        let distance = (grip.x - at.x).hypot(grip.y - at.y);
        if distance <= hit_px && best.as_ref().is_none_or(|(d, _)| distance < *d) {
            best = Some((distance, value));
        }
    }
    best.map(|(_, value)| value)
}

/// The selected, unlocked harness connectors of `sheet`.
fn selected_connectors<'s>(
    sheet: &'s SchematicSheet,
    selected: &'s [SelectedItem],
) -> impl Iterator<Item = &'s HarnessConnector> {
    selected
        .iter()
        .filter(|item| item.kind == SelectedKind::HarnessConnector)
        .filter_map(|item| sheet.harness.connector(item.uuid))
        .filter(|c| !c.locked)
}

/// The selected, unlocked drawings of `sheet` that have grips.
fn selected_drawings<'s>(
    sheet: &'s SchematicSheet,
    selected: &'s [SelectedItem],
) -> impl Iterator<Item = &'s SchDrawing> {
    selected
        .iter()
        .filter(|item| item.kind == SelectedKind::Drawing)
        .filter_map(|item| sheet.drawings.iter().find(|d| d.uuid() == item.uuid))
        .filter(|d| !d.is_locked() && !SchDrawing::grips(d).is_empty())
}

/// The selected sheet symbols of `sheet`.
fn selected_child_sheets<'s>(
    sheet: &'s SchematicSheet,
    selected: &'s [SelectedItem],
) -> impl Iterator<Item = &'s ChildSheet> {
    selected
        .iter()
        .filter(|item| item.kind == SelectedKind::ChildSheet)
        .filter_map(|item| sheet.child_sheets.iter().find(|c| c.uuid == item.uuid))
}

/// The selected region directives of `sheet`: Net Blankets and Compile
/// Masks.
fn selected_regions<'s>(
    sheet: &'s SchematicSheet,
    selected: &'s [SelectedItem],
) -> impl Iterator<Item = &'s SchDirective> {
    selected
        .iter()
        .filter(|item| item.kind == SelectedKind::Directive)
        .filter_map(|item| sheet.directives.iter().find(|d| d.uuid() == item.uuid))
        .filter(|d| d.region().is_some())
}

impl SchematicCanvas<'_> {
    fn grip_screen(&self, p: SheetPoint, bounds: Rectangle) -> iced::Point {
        self.camera()
            .world_to_screen(iced::Point::new(p.x as f32, p.y as f32), bounds)
    }

    /// The grid a grip drag steps on; none with snapping off.
    fn grip_grid_mm(&self) -> f64 {
        if self.prefs.snap_enabled {
            self.prefs.snap_grid_mm
        } else {
            0.0
        }
    }

    /// The drag a press at the screen point `at` starts, if it lands on a
    /// grip of a selected object; the nearest grip wins.
    pub(in crate::canvas) fn grip_drag_at(
        &self,
        at: iced::Point,
        bounds: Rectangle,
    ) -> Option<GripDrag> {
        let sheet = self.active_snapshot()?;
        let connectors = selected_connectors(sheet, &self.selected);
        let drawings = selected_drawings(sheet, &self.selected);
        let child_sheets = selected_child_sheets(sheet, &self.selected);
        let regions = selected_regions(sheet, &self.selected);
        let keepout = self.picked_keepout();
        let candidates = (self.grip_candidates(connectors, bounds, GripDrag::HarnessConnector))
            .chain(self.grip_candidates(drawings, bounds, GripDrag::Drawing))
            .chain(self.grip_candidates(child_sheets, bounds, GripDrag::ChildSheet))
            .chain(self.grip_candidates(regions, bounds, GripDrag::Directive))
            .chain(self.grip_candidates(keepout.iter(), bounds, GripDrag::Keepout));
        nearest_grip(at, GRIP_HIT_PX, candidates)
    }

    /// Each grip of `objects` at its screen point, with the drag a press on
    /// it starts.
    fn grip_candidates<'a, K: Grippable + 'a>(
        &'a self,
        objects: impl Iterator<Item = &'a K> + 'a,
        bounds: Rectangle,
        wrap: fn(Held<K>) -> GripDrag,
    ) -> impl Iterator<Item = (iced::Point, GripDrag)> + 'a
    where
        K::Grip: 'a,
    {
        objects.flat_map(move |object| {
            let drag = move |grip| wrap(Held::new(grip, object));
            (object.grips().into_iter())
                .map(move |(grip, p)| (self.grip_screen(p, bounds), drag(grip)))
        })
    }

    /// Follow the cursor, snapped as a click snaps, while a grip is held,
    /// once it has left the press by [`GRIP_DRAG_PX`].
    pub(in crate::canvas) fn update_grip_drag(
        &self,
        state: &mut CanvasState,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let grid_mm = self.grip_grid_mm();
        let drag = state.grip_drag.as_mut()?;
        let at = cursor.position_in(bounds)?;
        let world = self.camera().screen_to_world(at, bounds);
        let (x, y) = super::placement_ghost::ghost_anchor(
            (f64::from(world.x), f64::from(world.y)),
            self.prefs.snap_enabled,
            self.prefs.snap_grid_mm,
        );
        if left_the_press(&mut state.grip_press, at) {
            drag.follow(SheetPoint::new(x, y), grid_mm);
        }
        let event = CanvasEvent::CursorAt {
            x: world.x,
            y: world.y,
            zoom_pct: self.camera().zoom_percent(),
        };
        Some(canvas::Action::publish(Message::CanvasEvent(event)).and_capture())
    }

    /// The grips of every selected object, and the object a held grip
    /// makes, drawn as placed.
    pub(in crate::canvas) fn draw_grips(
        &self,
        frame: &mut canvas::Frame,
        state: &CanvasState,
        sheet: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
        bounds: Rectangle,
    ) {
        let drag = state.grip_drag.as_ref();
        self.draw_keepout_grips(frame, drag, bounds);
        let Some(sheet) = sheet else {
            return;
        };
        let selected = &self.selected;
        self.draw_kind_grips(frame, selected_connectors(sheet, selected), drag, bounds);
        self.draw_kind_grips(frame, selected_drawings(sheet, selected), drag, bounds);
        self.draw_kind_grips(frame, selected_child_sheets(sheet, selected), drag, bounds);
        self.draw_kind_grips(frame, selected_regions(sheet, selected), drag, bounds);
    }

    /// The grips of `objects`; the one `drag` holds is drawn as the drag
    /// makes it, with its grips where they now sit.
    fn draw_kind_grips<'s, K: Grippable + 's>(
        &self,
        frame: &mut canvas::Frame,
        objects: impl Iterator<Item = &'s K>,
        drag: Option<&GripDrag>,
        bounds: Rectangle,
    ) {
        let held = drag.and_then(K::held);
        for object in objects {
            let shown = match held {
                Some(held) if held.from.id() == object.id() => {
                    self.draw_object_preview(frame, held.now.preview());
                    &held.now
                }
                _ => object,
            };
            for (_, p) in shown.grips() {
                self.draw_grip_square(frame, (p.x, p.y), bounds);
            }
        }
    }

    /// The accent square with the paper outline (#m231), centred on the
    /// world point `corner`.
    pub(in crate::canvas) fn draw_grip_square(
        &self,
        frame: &mut canvas::Frame,
        corner: (f64, f64),
        bounds: Rectangle,
    ) {
        let at = self.grip_screen(SheetPoint::new(corner.0, corner.1), bounds);
        let square = canvas::Path::rectangle(
            iced::Point::new(at.x - GRIP_HALF_PX, at.y - GRIP_HALF_PX),
            iced::Size::new(2.0 * GRIP_HALF_PX, 2.0 * GRIP_HALF_PX),
        );
        frame.fill(&square, self.handle_ink());
        let paper = crate::render_config::to_iced(&self.prefs.canvas_colors.paper);
        frame.stroke(
            &square,
            canvas::Stroke::default().with_color(paper).with_width(1.0),
        );
    }
}
