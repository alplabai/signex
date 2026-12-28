//! The board 3D view (#2390, mockup row 175): enter and leave it, turn, slide and
//! zoom it, look from a preset, flip, explode and light it, frame it, pick
//! a part, and read the parts' models off the update thread. Screenshots
//! are in `board_3d_screenshot`. View state only: no board command, no undo
//! step, no dirty mark. See `docs/RENDERING_RULES.md`, "board-3d".

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use iced::{Subscription, Task};
use pcb_geom::ItemRef;
use signex_i18n::{ids, t};
use signex_library::footprint_model::{
    FootprintModel, LibraryRoot, ModelsRead, read_footprint_models,
};
use signex_renderer::board3d::{AttachedModel, BodyExtrusion, ComponentModel, ModelMesh};
use signex_types::part::FootprintSourceRef;
use uuid::Uuid;

use crate::app::state::{Board3dSession, BuiltScene};
use crate::app::{Board3dGesture, Board3dModelsRead, Board3dMsg, Message, PcbMsg, Signex};
use crate::pcb_canvas::layer_style::board_3d_colors;

/// How long the lighting toast stays up.
const LIGHTING_TOAST: Duration = Duration::from_secs(2);

/// `event` as the app message that carries it.
pub(crate) fn board_3d_message(event: Board3dMsg) -> Message {
    Message::Pcb(PcbMsg::Board3d(event))
}

impl Signex {
    pub(crate) fn handle_board_3d(&mut self, event: Board3dMsg) -> Task<Message> {
        handle_board_3d(self, event)
    }

    /// Frames for the 3D view while its flip turns or a screenshot waits
    /// for a frame drawn without the toolbar; none otherwise.
    pub(crate) fn board_3d_subscription(&self) -> Subscription<Message> {
        board_3d_subscription(self)
    }

    /// Esc closes the 3D view's open Explode popover or screenshot menu
    /// before it reaches the tool reset behind the view.
    pub(crate) fn board_3d_popover_escape(&self) -> Option<Message> {
        board_3d_popover_escape(self)
    }

    /// Change the 3D view in view with `edit`.
    fn edit_board_3d(&mut self, edit: impl FnOnce(&mut Board3dSession)) {
        edit_board_3d(self, edit)
    }

    /// Change the 3D view in view with `edit`, which reads its scene.
    fn with_board_3d_scene(
        &mut self,
        edit: impl FnOnce(&mut Board3dSession, &signex_renderer::board3d::BoardScene3d),
    ) {
        with_board_3d_scene(self, edit)
    }

    /// The next lighting preset, and a toast that hides after
    /// [`LIGHTING_TOAST`] unless a newer one replaced it.
    fn cycle_board_3d_lighting(&mut self) -> Task<Message> {
        cycle_board_3d_lighting(self)
    }

    /// A frame was drawn: the flip moves on, and a screenshot waiting for a
    /// frame without the toolbar is taken.
    fn tick_board_3d(&mut self, now: std::time::Instant) -> Task<Message> {
        tick_board_3d(self, now)
    }

    /// The 3D view of the board the main window shows, if it is on.
    pub(crate) fn board_3d_in_view(&self) -> Option<&Board3dSession> {
        board_3d_in_view(self)
    }

    /// Whether a key or command from `window` meets the 3D view (mockup row
    /// 175): only the main window draws it, so the `board_3d` shortcut
    /// context and the 3D view's command gate read this one answer.
    pub(crate) fn board_3d_shown_in(&self, window: Option<iced::window::Id>) -> bool {
        board_3d_shown_in(self, window)
    }

    /// [`Self::board_3d_in_view`], mutable.
    pub(crate) fn board_3d_in_view_mut(&mut self) -> Option<&mut Board3dSession> {
        board_3d_in_view_mut(self)
    }

    /// The board's file moved from `from` to `to` (a rename): its 3D view
    /// follows it, as its sketch mode does.
    pub(crate) fn rekey_board_3d(&mut self, from: &Path, to: &Path) {
        rekey_board_3d(self, from, to)
    }

    /// The board at `path` closed: its 3D view ends with the tab, so the
    /// file opens flat again.
    pub(crate) fn end_board_3d_of(&mut self, path: &Path) {
        end_board_3d_of(self, path)
    }

    /// The scene of the board in the 3D view, built when the board, its
    /// layer view or its models changed since it was last built.
    pub(crate) fn board_3d_scene(&self) -> Option<BuiltScene> {
        board_3d_scene(self)
    }

    /// Frame the board in the 3D view. Whether a 3D view was in view.
    pub(crate) fn fit_board_3d(&mut self) -> bool {
        fit_board_3d(self)
    }

    /// Show the board in view in 3D, framed from Iso, and read its parts'
    /// models. Sketch mode of that board is left first (its changes
    /// applied); a refused apply keeps the board flat.
    fn enter_board_3d(&mut self) -> Task<Message> {
        enter_board_3d(self)
    }

    /// Read, off the update thread, the models of the library footprints
    /// the parts of the board at `path` came from that were not asked for.
    fn read_board_3d_models(&mut self, path: PathBuf) -> Task<Message> {
        read_board_3d_models(self, path)
    }

    fn take_board_3d_models(&mut self, board: &Path, read: &Board3dModelsRead) {
        take_board_3d_models(self, board, read)
    }

    /// The view reported its size; the first report frames it again for its
    /// real shape.
    fn size_board_3d(&mut self, viewport: [f32; 2]) {
        size_board_3d(self, viewport)
    }

    fn board_3d_pointer(&mut self, viewport: [f32; 2], gesture: Board3dGesture) {
        board_3d_pointer(self, viewport, gesture)
    }

    /// A click in 3D selects the footprint of the part it hit, in the flat
    /// view too; a click on the board or on nothing clears the selection.
    fn select_from_board_3d(&mut self, hit: Option<Uuid>) {
        select_from_board_3d(self, hit)
    }
}

fn handle_board_3d(app: &mut Signex, event: Board3dMsg) -> Task<Message> {
    match event {
        Board3dMsg::Toggled if app.board_3d_in_view().is_some() => {
            app.interaction_state.board_3d = None;
        }
        Board3dMsg::Toggled => {
            let entered = app.enter_board_3d();
            // The 3D view asks what draws the windows if no one has yet:
            // without shaders it cannot draw its scene (#3711).
            return Task::batch([entered, app.probe_graphics()]);
        }
        Board3dMsg::LeaveRequested => {
            if app.board_3d_in_view().is_some() {
                app.interaction_state.board_3d = None;
            }
        }
        // Its keys and the pointer still reach the view while a
        // screenshot hides the toolbar; a flip, a new lighting or a turn,
        // slide, zoom or pick between the two passes of a transparent
        // save would spoil the matte.
        Board3dMsg::FlipRequested | Board3dMsg::LightingCycled | Board3dMsg::Pointer { .. }
            if app.board_3d_is_capturing() => {}
        Board3dMsg::PresetPicked(preset) => {
            app.with_board_3d_scene(|session, scene| session.set_preset(preset, scene));
        }
        Board3dMsg::ResetRequested => {
            app.with_board_3d_scene(|session, scene| session.reset(scene));
        }
        Board3dMsg::FitRequested => {
            app.fit_board_3d();
        }
        Board3dMsg::FlipRequested => app.edit_board_3d(Board3dSession::flip),
        Board3dMsg::AnimationTicked(now) => return app.tick_board_3d(now),
        Board3dMsg::ExplodePopoverToggled => app.edit_board_3d(|session| {
            session.explode_open = !session.explode_open;
            session.shot_menu_open = false;
        }),
        Board3dMsg::ExplodeAmountChanged(percent) => app.edit_board_3d(|session| {
            session.explode.amount = f32::from(percent.min(100)) / 100.0;
        }),
        Board3dMsg::ExplodeLayersToggled(on) => app.edit_board_3d(|session| {
            session.explode.separate_copper_and_mask = on;
        }),
        Board3dMsg::ExplodePartsToggled(on) => app.edit_board_3d(|session| {
            session.explode.lift_components = on;
        }),
        Board3dMsg::LightingCycled => return app.cycle_board_3d_lighting(),
        Board3dMsg::LightingToastExpired(generation) => {
            if let Some(session) = app.interaction_state.board_3d.as_mut() {
                session.expire_lighting_toast(generation);
            }
        }
        Board3dMsg::ScreenshotMenuToggled => app.edit_board_3d(|session| {
            session.shot_menu_open = !session.shot_menu_open;
            session.explode_open = false;
        }),
        Board3dMsg::PopoverDismissed => app.edit_board_3d(|session| {
            session.explode_open = false;
            session.shot_menu_open = false;
        }),
        Board3dMsg::ScreenshotCopyRequested => app.start_board_3d_capture(None),
        Board3dMsg::ScreenshotSaveRequested => return app.ask_board_3d_png(),
        Board3dMsg::ScreenshotSavePicked(path) => {
            if let Some(path) = path {
                app.start_board_3d_capture(Some(path));
            }
        }
        Board3dMsg::ScreenshotTransparentToggled(on) => app.edit_board_3d(|session| {
            session.shot_transparent = on;
        }),
        Board3dMsg::ScreenshotTaken { save_to, shot } => {
            return app.take_board_3d_shot(save_to, shot);
        }
        Board3dMsg::ScreenshotCopied(copied) => app.report_board_3d_copy(copied.as_ref()),
        Board3dMsg::ScreenshotSaved { path, error } => {
            app.report_board_3d_save(&path, error.as_deref());
        }
        Board3dMsg::UnreadNoticeDismissed => {
            if let Some(session) = app.interaction_state.board_3d.as_mut() {
                session.unread.clear();
            }
        }
        Board3dMsg::ViewportPlaced(origin) => {
            app.edit_board_3d(|session| session.note_origin(origin));
        }
        Board3dMsg::ViewportSized(viewport) => app.size_board_3d(viewport),
        Board3dMsg::Pointer { viewport, gesture } => app.board_3d_pointer(viewport, gesture),
        Board3dMsg::ModelsRead { board, read } => app.take_board_3d_models(&board, &read),
    }
    Task::none()
}

fn board_3d_subscription(app: &Signex) -> Subscription<Message> {
    let animating = app
        .interaction_state
        .board_3d
        .as_ref()
        .is_some_and(Board3dSession::needs_frames);
    if animating {
        iced::window::frames().map(|at| board_3d_message(Board3dMsg::AnimationTicked(at)))
    } else {
        Subscription::none()
    }
}

fn board_3d_popover_escape(app: &Signex) -> Option<Message> {
    app.board_3d_in_view()
        .is_some_and(Board3dSession::is_popover_open)
        .then(|| board_3d_message(Board3dMsg::PopoverDismissed))
}

fn edit_board_3d(app: &mut Signex, edit: impl FnOnce(&mut Board3dSession)) {
    if let Some(session) = app.board_3d_in_view_mut() {
        edit(session);
    }
}

fn with_board_3d_scene(
    app: &mut Signex,
    edit: impl FnOnce(&mut Board3dSession, &signex_renderer::board3d::BoardScene3d),
) {
    if let Some(built) = app.board_3d_scene()
        && let Some(session) = app.board_3d_in_view_mut()
    {
        edit(session, built.scene.as_ref());
    }
}

fn cycle_board_3d_lighting(app: &mut Signex) -> Task<Message> {
    let Some(session) = app.board_3d_in_view_mut() else {
        return Task::none();
    };
    let generation = session.cycle_lighting();
    Task::perform(crate::io_ports::sleep(LIGHTING_TOAST), move |()| {
        board_3d_message(Board3dMsg::LightingToastExpired(generation))
    })
}

fn tick_board_3d(app: &mut Signex, now: std::time::Instant) -> Task<Message> {
    if let Some(session) = app.interaction_state.board_3d.as_mut() {
        session.tick(now);
    }
    app.capture_board_3d()
}

fn board_3d_in_view(app: &Signex) -> Option<&Board3dSession> {
    let session = app.interaction_state.board_3d.as_ref()?;
    let shown = app.active_tab_path()?;
    (shown == session.board_path && app.has_active_pcb()).then_some(session)
}

fn board_3d_shown_in(app: &Signex, window: Option<iced::window::Id>) -> bool {
    matches!(
        app.input_target(window),
        crate::app::dispatch::input::InputTarget::Main
    ) && app.board_3d_in_view().is_some()
}

fn board_3d_in_view_mut(app: &mut Signex) -> Option<&mut Board3dSession> {
    let shown = app.active_tab_path()?;
    if !app.has_active_pcb() {
        return None;
    }
    app.interaction_state
        .board_3d
        .as_mut()
        .filter(|session| session.board_path == shown)
}

fn rekey_board_3d(app: &mut Signex, from: &Path, to: &Path) {
    if let Some(session) = app
        .interaction_state
        .board_3d
        .as_mut()
        .filter(|session| session.board_path == from)
    {
        session.board_path = to.to_path_buf();
    }
}

fn end_board_3d_of(app: &mut Signex, path: &Path) {
    if app
        .interaction_state
        .board_3d
        .as_ref()
        .is_some_and(|session| session.board_path == path)
    {
        app.interaction_state.board_3d = None;
    }
}

fn board_3d_scene(app: &Signex) -> Option<BuiltScene> {
    let session = app.board_3d_in_view()?;
    let path = session.board_path.as_path();
    let engine = app.document_state.board_engine(path)?;
    let view = app.pcb_layer_view(path);
    // The pours keep the edge gaps update worked out (#4382): a frame
    // compiles no rules.
    Some(session.scene(engine.board(), engine.revision(), &view, board_3d_colors()))
}

impl Signex {
    /// Work out again the pour edge gaps the 3D view fills with (#4382),
    /// when the board's revision, its project's DRC rules, this machine's
    /// rules or the project's net classes changed since they were worked out,
    /// or the view has none yet. Run from `update` after each message: the
    /// inputs are compared in place, and the rules compiled only on a change.
    pub(crate) fn sync_board_3d_edge_gaps(&mut self) {
        let Some(session) = self.interaction_state.board_3d.as_ref() else {
            return;
        };
        let path = session.board_path.clone();
        let Some(engine) = self.document_state.board_engine(&path) else {
            return;
        };
        let revision = engine.revision();
        let project = self.document_state.board_project(&path, None);
        let stored = project.and_then(|p| p.data.rules.as_ref()).map(|r| &r.drc);
        let classes = project.map_or(&[][..], |p| p.data.net_classes.as_slice());
        let machine = &self.document_state.machine_rules.drc;
        if !session.edge_gaps_stale(revision, stored, machine, classes) {
            return;
        }
        let inputs = crate::app::state::GapInputs {
            revision,
            project: stored.cloned(),
            machine: machine.clone(),
            net_classes: classes.to_vec(),
        };
        let gaps = self.board_pour_edge_gaps(&path, engine.board());
        if let Some(session) = self.interaction_state.board_3d.as_mut() {
            session.keep_edge_gaps(gaps, inputs);
        }
    }
}

fn fit_board_3d(app: &mut Signex) -> bool {
    let Some(built) = app.board_3d_scene() else {
        return false;
    };
    if let Some(session) = app.board_3d_in_view_mut() {
        session.fit(&built.scene);
    }
    true
}

fn enter_board_3d(app: &mut Signex) -> Task<Message> {
    let Some(path) = app.active_tab_path().filter(|_| app.has_active_pcb()) else {
        return Task::none();
    };
    if !app.leave_board_sketch_of(&path) {
        return Task::none();
    }
    app.interaction_state.board_3d = Some(Board3dSession::open(&path));
    // The first fit frames the scene with its edge gaps (#4382).
    app.sync_board_3d_edge_gaps();
    app.fit_board_3d();
    app.read_board_3d_models(path)
}

fn read_board_3d_models(app: &mut Signex, path: PathBuf) -> Task<Message> {
    let Some(board) = app.document_state.pcb_board(&path) else {
        return Task::none();
    };
    let Some(session) = app.interaction_state.board_3d.as_mut() else {
        return Task::none();
    };
    let sources = session.take_unrequested(board);
    if sources.is_empty() {
        return Task::none();
    }
    let open_libraries: Vec<(Uuid, PathBuf)> = app
        .library
        .open_libraries
        .iter()
        .map(|l| (l.library_id, l.root.clone()))
        .collect();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || read_models(&sources, &open_libraries))
                .await
                .unwrap_or_else(|e| Board3dModelsRead {
                    models: Vec::new(),
                    failures: vec![("-".to_string(), format!("the model read failed: {e}"))],
                })
        },
        move |read| {
            Message::Pcb(PcbMsg::Board3d(Board3dMsg::ModelsRead {
                board: path.clone(),
                read: Arc::new(read),
            }))
        },
    )
}

fn take_board_3d_models(app: &mut Signex, board: &Path, read: &Board3dModelsRead) {
    for (source, why) in &read.failures {
        let line = t!(
            app.ui_state.i18n,
            ids::PCB_3D_MODEL_UNREAD,
            "source" => source.as_str(),
            "why" => why.as_str()
        );
        crate::diagnostics::log_warning(line.into_string());
    }
    if let Some(session) = app
        .interaction_state
        .board_3d
        .as_mut()
        .filter(|session| session.board_path == board)
    {
        session.add_models(read.models.iter().cloned());
        // The same lines also show as the view's warn toast (mockup row 109).
        session.unread.extend(read.failures.iter().cloned());
    }
}

fn size_board_3d(app: &mut Signex, viewport: [f32; 2]) {
    let Some(built) = app.board_3d_scene() else {
        return;
    };
    if let Some(session) = app.board_3d_in_view_mut()
        && session.note_viewport(viewport)
    {
        session.fit(&built.scene);
    }
}

fn board_3d_pointer(app: &mut Signex, viewport: [f32; 2], gesture: Board3dGesture) {
    let Some(built) = app.board_3d_scene() else {
        return;
    };
    let Some(session) = app.board_3d_in_view_mut() else {
        return;
    };
    session.resize(viewport);
    session.end_flip();
    session.shot_menu_open = false;
    let [width, height] = session.viewport;
    match gesture {
        Board3dGesture::Orbited { dx, dy } => {
            session.camera.orbit(dx, dy);
            session.active_preset = None;
        }
        Board3dGesture::Panned { dx, dy } => session.camera.pan(dx, dy, height),
        Board3dGesture::Zoomed(steps) => session.camera.zoom(steps),
        Board3dGesture::Clicked(at) => {
            let (origin, dir) = session.camera.ray(at, width, height);
            let hit = built.scene.pick(origin, dir);
            app.select_from_board_3d(hit);
        }
    }
}

fn select_from_board_3d(app: &mut Signex, hit: Option<Uuid>) {
    match hit {
        Some(footprint) => app.select_pcb_items(&[ItemRef::Footprint(footprint)]),
        None => {
            let cleared = app
                .with_pcb_selection(|selection, _| selection.clear_selection())
                .unwrap_or(false);
            if cleared {
                app.refresh_pcb_highlight();
            }
        }
    }
}

/// Read the model of each of `sources` from the open libraries, each
/// library opened once. Blocking IO.
pub(crate) fn read_models(
    sources: &[FootprintSourceRef],
    open_libraries: &[(Uuid, PathBuf)],
) -> Board3dModelsRead {
    let roots: Vec<LibraryRoot> = open_libraries
        .iter()
        .map(|(id, file)| LibraryRoot::known(*id, file.clone()))
        .collect();
    component_models(read_footprint_models(sources, &roots, None))
}

/// The library models `read`, as the 3D view draws them, and why the
/// others could not be read.
pub(crate) fn component_models(read: ModelsRead) -> Board3dModelsRead {
    Board3dModelsRead {
        models: read
            .models
            .into_iter()
            .map(|(source, model)| (source, component_model(model)))
            .collect(),
        failures: read.failures,
    }
}

/// A library model as the 3D view draws it.
fn component_model(model: FootprintModel) -> ComponentModel {
    match model {
        FootprintModel::Model(attached) => ComponentModel::Model(AttachedModel {
            meshes: attached
                .meshes
                .into_iter()
                .map(|mesh| ModelMesh {
                    positions: mesh.positions,
                    triangles: mesh.triangles,
                    color: mesh.color,
                })
                .collect(),
            offset_mm: attached.offset_mm,
            rotation_deg: attached.rotation_deg,
        }),
        FootprintModel::Body(body) => ComponentModel::Body(BodyExtrusion {
            outline: body.outline,
            height_mm: body.height_mm,
            offset_z_mm: body.offset_z_mm,
            colors: body.colors,
        }),
    }
}
