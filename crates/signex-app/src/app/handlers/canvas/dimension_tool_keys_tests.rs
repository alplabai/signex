//! Esc and Enter in the paused dimension form (mockup row 157), through the
//! real view: Tab's task really runs, keys go to the widgets first, and what
//! no widget captured goes to `update` as the keyboard subscription sends it.

use iced::Rectangle;
use iced::Task;
use iced::advanced::shell::{Bus, Waker};
use iced::advanced::widget::Id;
use iced::advanced::widget::operation::focusable::{self, Focusable};
use iced::advanced::widget::operation::{Operation, Outcome, TextInput};
use iced::futures::{FutureExt as _, StreamExt as _};
use iced::keyboard::{self, Key, key::Named};
use iced_runtime::user_interface::Cache;
use iced_runtime::{Action, UserInterface};
use signex_types::schematic::{SchDimension, SchDrawing};

use super::ends_held_resume_esc;
use super::placement_tests::{app_with_tool, click, doc};
use crate::app::sch_tables::Axis;
use crate::app::state::WindowKind;
use crate::app::{InputMsg, Message, Signex, Tool, ToolMessage};
use crate::panels::{
    AnnotationField, AnnotationPanelMsg, DIMENSION_OVERRIDE_INPUT, PanelKind, PanelMsg,
};

const SIZE: iced::Size = iced::Size::new(1600.0, 1000.0);

/// Puts the From X box's right edge on a whole pixel whatever the UI font, so
/// its 1 px border has whole pixels in the exact colour. Built on the default
/// width so it rounds to the stored default and the dock does not read as
/// changed (a changed dock starts the save debounce).
const PIXEL_ALIGNED_RIGHT_DOCK: f32 = crate::dock::DEFAULT_RIGHT_DOCK_WIDTH + 4.0 / 11.0;

/// One window of a running app: its widget state survives between keys.
struct Session {
    app: Signex,
    window: iced::window::Id,
    renderer: iced::Renderer,
    cache: Cache,
    pending: Vec<Task<Message>>,
}

/// Moves the focus to the first text box that is not Override.
#[derive(Default)]
struct FocusAnotherBox {
    is_at_box: bool,
    is_done: bool,
}

impl Operation for FocusAnotherBox {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn text_input(&mut self, id: Option<&Id>, _bounds: Rectangle, _state: &mut dyn TextInput) {
        self.is_at_box = !self.is_done && id != Some(&Id::new(DIMENSION_OVERRIDE_INPUT));
    }

    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        if std::mem::take(&mut self.is_at_box) {
            state.focus();
            self.is_done = true;
        } else {
            state.unfocus();
        }
    }
}

/// Run one widget operation to its end, following its chain as the runtime
/// does.
fn run_operation(
    mut operation: Box<dyn Operation>,
    ui: &mut UserInterface<'_, Message, iced::Theme, iced::Renderer>,
    renderer: &iced::Renderer,
) {
    loop {
        ui.operate(renderer, operation.as_mut());
        match operation.finish() {
            Outcome::Chain(next) => operation = next,
            _ => return,
        }
    }
}

/// Run the widget operations `task` asks for. It is polled inside a runtime,
/// as the app polls it, so a worker or timer in the batch starts instead of
/// panicking for want of a reactor under plain `cargo test` (#3992).
fn run_operations(
    task: Task<Message>,
    ui: &mut UserInterface<'_, Message, iced::Theme, iced::Renderer>,
    renderer: &iced::Renderer,
) {
    let Some(mut stream) = iced_runtime::task::into_stream(task) else {
        return;
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    {
        let _inside = runtime.enter();
        while let Some(Some(action)) = stream.next().now_or_never() {
            if let Action::Widget(operation) = action {
                run_operation(operation, ui, renderer);
            }
        }
        drop(stream);
    }
    runtime.shutdown_background();
}

fn key_event(key: Key, text: Option<&str>) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyJ),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: text.map(Into::into),
        repeat: false,
    }
}

impl Session {
    /// The tool armed with two points down and paused by Tab, in `window`.
    fn paused_in(mut app: Signex, window: iced::window::Id) -> Self {
        let _ = app.update(Message::Tool(ToolMessage::SelectTool(
            Tool::LinearDimension,
        )));
        click(&mut app, (0.0, 0.0));
        click(&mut app, (12.7, 0.0));
        let tab = app.update(Message::Tool(ToolMessage::PrePlacementTab));
        // The bare test sheet has no render snapshot to set this from.
        app.document_view.panel_ctx.has_schematic = true;
        Self {
            app,
            window,
            renderer: crate::layout_probe::headless_renderer(),
            cache: Cache::default(),
            pending: vec![tab],
        }
    }

    fn docked() -> Self {
        let mut app = app_with_tool(Tool::LinearDimension);
        let main = iced::window::Id::unique();
        app.ui_state.main_window_id = Some(main);
        // Every update refits the shown width from the preferred one.
        app.document_view
            .dock
            .set_preferred_width(crate::dock::PanelPosition::Right, PIXEL_ALIGNED_RIGHT_DOCK);
        app.ui_state.right_width = PIXEL_ALIGNED_RIGHT_DOCK;
        Self::paused_in(app, main)
    }

    fn in_detached_properties() -> Self {
        let mut app = app_with_tool(Tool::LinearDimension);
        app.ui_state.main_window_id = Some(iced::window::Id::unique());
        let window = iced::window::Id::unique();
        app.ui_state
            .windows
            .insert(window, WindowKind::DetachedPanel(PanelKind::Properties));
        Self::paused_in(app, window)
    }

    /// Press a key; returns whether a widget captured it.
    fn press(&mut self, key: Key, text: Option<&str>) -> bool {
        self.press_after(key, text, |_, _| {})
    }

    /// Press a key after `prepare` ran on the live widgets.
    fn press_after(
        &mut self,
        key: Key,
        text: Option<&str>,
        prepare: impl FnOnce(
            &mut UserInterface<'_, Message, iced::Theme, iced::Renderer>,
            &iced::Renderer,
        ),
    ) -> bool {
        self.send_after(key_event(key, text), prepare)
    }

    /// Send a key event after `prepare` ran on the live widgets.
    fn send_after(
        &mut self,
        event: keyboard::Event,
        prepare: impl FnOnce(
            &mut UserInterface<'_, Message, iced::Theme, iced::Renderer>,
            &iced::Renderer,
        ),
    ) -> bool {
        let mut published = Bus::new();
        let cache = std::mem::take(&mut self.cache);
        let tasks = std::mem::take(&mut self.pending);
        let view = self.app.view(self.window);
        let mut ui = UserInterface::build(view, SIZE, cache, &mut self.renderer);
        for task in tasks {
            run_operations(task, &mut ui, &self.renderer);
        }
        prepare(&mut ui, &self.renderer);
        let (_, statuses) = ui.update(
            &iced::window::Headless,
            &Waker::noop(),
            &[iced::Event::Keyboard(event.clone())],
            iced::mouse::Cursor::Unavailable,
            &mut self.renderer,
            &mut published,
        );
        let captured = statuses[0] == iced::event::Status::Captured;
        self.cache = ui.into_cache();
        for message in published {
            self.pending.push(self.app.update(message));
        }
        if !captured {
            let window = self.window;
            let routed = Message::Input(InputMsg::KeyInput { window, event });
            self.pending.push(self.app.update(routed));
        }
        captured
    }

    fn type_j(&mut self) -> bool {
        self.press(Key::Character("j".into()), Some("j"))
    }

    fn escape(&mut self) -> bool {
        self.press(Key::Named(Named::Escape), None)
    }

    fn enter(&mut self) -> bool {
        self.press(Key::Named(Named::Enter), None)
    }

    /// The key repeat of a held Esc, as the OS sends it.
    fn escape_repeat(&mut self) -> bool {
        let mut event = key_event(Key::Named(Named::Escape), None);
        if let keyboard::Event::KeyPressed { repeat, .. } = &mut event {
            *repeat = true;
        }
        self.send_after(event, |_, _| {})
    }

    fn escape_release(&mut self) -> bool {
        let key = Key::Named(Named::Escape);
        let event = keyboard::Event::KeyReleased {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
        };
        self.send_after(event, |_, _| {})
    }

    /// A window event, as the held-Esc listener hears it.
    fn window_event(&mut self, event: iced::window::Event) {
        if ends_held_resume_esc(&iced::Event::Window(event)) {
            let ended = Message::Input(InputMsg::HeldEscapeEnded);
            self.pending.push(self.app.update(ended));
        }
    }

    fn is_armed_with_points(&self) -> bool {
        let state = &self.app.interaction_state;
        state.current_tool == Tool::LinearDimension && state.annotation_tool.points.len() == 2
    }

    fn is_paused(&self) -> bool {
        self.app.interaction_state.active_canvas().placement_paused
    }

    fn override_text(&self) -> Option<&str> {
        let tool = &self.app.interaction_state.annotation_tool;
        tool.dimension.override_text.as_deref()
    }

    fn placed(&self) -> Vec<&SchDimension> {
        doc(&self.app)
            .drawings
            .iter()
            .filter_map(|d| match d {
                SchDrawing::Dimension(d) => Some(d),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn the_task_tab_returns_really_focuses_the_override_box() {
    let mut session = Session::docked();
    assert!(session.type_j(), "the box took the key");
    assert_eq!(session.override_text(), Some("j"));
}

#[test]
fn one_esc_in_the_override_box_drops_the_edits_and_resumes_placing() {
    let mut session = Session::docked();
    session.type_j();
    session.escape();
    assert!(!session.is_paused(), "one Esc resumes");
    assert_eq!(session.override_text(), None, "the edit is dropped");
    assert_eq!(
        session.app.interaction_state.current_tool,
        Tool::LinearDimension,
        "the one Esc does not also leave the tool"
    );
    click(&mut session.app, (5.08, 5.08));
    assert_eq!(session.placed()[0].override_text, None);
}

#[test]
fn one_esc_in_a_detached_properties_window_resumes_placing() {
    let mut session = Session::in_detached_properties();
    assert!(session.type_j(), "the detached box took the key");
    session.escape();
    assert!(!session.is_paused(), "one Esc resumes");
    assert_eq!(session.override_text(), None, "the edit is dropped");
    assert_eq!(
        session.app.interaction_state.current_tool,
        Tool::LinearDimension
    );
}

#[test]
fn esc_in_another_box_of_a_detached_form_keeps_the_pause() {
    let mut session = Session::in_detached_properties();
    // Tab's focus is replaced by the form's first box, a point coordinate.
    let j = Key::Character("j".into());
    let took_it = session.press_after(j, Some("j"), |ui, renderer| {
        run_operation(Box::new(FocusAnotherBox::default()), ui, renderer);
    });
    assert!(took_it, "another box holds the keys");
    assert_eq!(session.override_text(), None, "and it is not Override");
    assert!(!session.escape(), "that box leaves Esc alone");
    assert!(session.is_paused(), "only the Override box resumes");
}

#[test]
fn esc_with_the_override_box_not_focused_is_left_to_the_app() {
    let mut session = Session::docked();
    let captured = session.press_after(Key::Named(Named::Escape), None, |ui, renderer| {
        ui.operate(renderer, &mut focusable::unfocus::<()>());
    });
    assert!(!captured, "the box answers only while it has the keys");
    assert!(!session.is_paused(), "the usual Esc of a paused tool");
}

#[test]
fn enter_in_the_override_box_commits_once_and_resumes_placing() {
    let mut session = Session::docked();
    session.type_j();
    assert!(session.enter(), "the box took Enter");
    assert!(!session.is_paused(), "Enter resumes");
    assert_eq!(session.override_text(), Some("j"), "the value is kept");

    click(&mut session.app, (5.08, 5.08));
    click(&mut session.app, (0.0, 0.0));
    click(&mut session.app, (12.7, 2.54));
    click(&mut session.app, (5.08, 5.08));
    let placed = session.placed();
    assert_eq!(placed[0].override_text.as_deref(), Some("j"));
    assert_eq!(placed[1].override_text, None, "the override is one-shot");
}

#[test]
fn enter_on_a_point_that_does_not_read_keeps_the_pause() {
    let mut session = Session::docked();
    let field = AnnotationField::DimensionPoint(false, Axis::X);
    for msg in [
        AnnotationPanelMsg::FieldTyped(field, "abc".into()),
        AnnotationPanelMsg::FieldSubmitted(field),
    ] {
        let _ = session
            .app
            .update(Message::Dock(crate::dock::DockMessage::Panel(
                PanelMsg::Annotation(msg),
            )));
    }
    assert!(session.is_paused(), "nothing was committed");
}

fn submit(session: &mut Session, field: AnnotationField) {
    let submitted = AnnotationPanelMsg::FieldSubmitted(field);
    let _ = session
        .app
        .update(Message::Dock(crate::dock::DockMessage::Panel(
            PanelMsg::Annotation(submitted),
        )));
}

fn draft_text(session: &Session) -> Option<&str> {
    let draft = &session.app.document_view.panel_ctx.annotation.draft;
    draft.as_ref().map(|(_, _, text)| text.as_str())
}

/// A second Enter must not find the box emptied and resume on the old value.
#[test]
fn enter_on_text_that_does_not_read_keeps_it_refused_and_paused() {
    let mut session = Session::docked();
    let before = session.app.interaction_state.annotation_tool.points.clone();
    let field = type_in_from_x(&mut session, "abc");
    for _ in 0..2 {
        submit(&mut session, field);
        assert!(session.is_paused(), "Enter does not resume");
        assert_eq!(draft_text(&session), Some("abc"), "the text stays");
    }
    let panel = &session.app.document_view.panel_ctx.annotation;
    assert!(
        panel.paused_form_refuses(uuid::Uuid::nil(), field, "abc"),
        "the box is marked as refused"
    );
    let points = &session.app.interaction_state.annotation_tool.points;
    assert_eq!(*points, before, "no old or partial value was committed");
}

#[test]
fn readable_text_after_a_refused_enter_commits_and_resumes() {
    let mut session = Session::docked();
    let field = type_in_from_x(&mut session, "abc");
    submit(&mut session, field);
    type_in_from_x(&mut session, "2.54");
    let panel = &session.app.document_view.panel_ctx.annotation;
    assert!(!panel.paused_form_refuses(uuid::Uuid::nil(), field, "2.54"));
    submit(&mut session, field);
    assert!(!session.is_paused(), "readable text resumes");
    assert_eq!(draft_text(&session), None);
    let from = session.app.interaction_state.annotation_tool.points[0];
    assert!((from.x - 2.54).abs() < 1e-9, "the value stands: {from:?}");
}

#[test]
fn a_placed_dimensions_box_is_not_marked_by_the_paused_form() {
    let session = Session::docked();
    let field = AnnotationField::DimensionPoint(false, Axis::X);
    let panel = &session.app.document_view.panel_ctx.annotation;
    assert!(!panel.paused_form_refuses(uuid::Uuid::now_v7(), field, "abc"));
}

/// How many pixels of the drawn window carry the refused colour.
fn refused_pixels(session: &Session) -> usize {
    let error = crate::styles::ti(session.app.document_view.panel_ctx.tokens.error);
    let [r, g, b, _] = error.into_rgba8();
    let near = |have: u8, want: u8| have.abs_diff(want) <= 2;
    crate::layout_probe::draw_pixels(session.app.view(session.window), SIZE)
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| near(p[0], r) && near(p[1], g) && near(p[2], b))
        .count()
}

/// For a failed mark: a small closest distance is a border that missed whole
/// pixels, a large one a box not drawn in the refused colour.
fn refused_report(session: &Session, unmarked: usize) -> String {
    let error = crate::styles::ti(session.app.document_view.panel_ctx.tokens.error);
    let [r, g, b, _] = error.into_rgba8();
    let closest = crate::layout_probe::draw_pixels(session.app.view(session.window), SIZE)
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p[0].abs_diff(r).max(p[1].abs_diff(g)).max(p[2].abs_diff(b)))
        .min()
        .unwrap_or(u8::MAX);
    let marked = refused_pixels(session);
    format!("{marked} refused pixels, {unmarked} unmarked, closest channel distance {closest}")
}

#[test]
fn the_real_box_is_drawn_refused_only_while_its_text_does_not_read() {
    let mut session = Session::docked();
    let unmarked = refused_pixels(&session);
    let field = type_in_from_x(&mut session, "abc");
    submit(&mut session, field);
    assert!(
        refused_pixels(&session) > unmarked,
        "the box is marked: {}",
        refused_report(&session, unmarked)
    );
    type_in_from_x(&mut session, "2.54");
    assert_eq!(refused_pixels(&session), unmarked, "the mark is gone");
}

/// Refused text, then `leave` ending the pause: the text goes with it and
/// the next pause opens with nothing marked and Enter free to resume.
fn refused_text_ends_with_the_pause(leave: ToolMessage) {
    let mut session = Session::docked();
    let unmarked = refused_pixels(&session);
    let before = session.app.interaction_state.annotation_tool.points.clone();
    let field = type_in_from_x(&mut session, "abc");
    submit(&mut session, field);
    let _ = session.app.update(Message::Tool(leave));
    assert!(!session.is_paused(), "placing goes on");
    assert_eq!(draft_text(&session), None, "the refused text is gone");
    let points = &session.app.interaction_state.annotation_tool.points;
    assert_eq!(*points, before, "the old value is the one in use");

    let _ = session
        .app
        .update(Message::Tool(ToolMessage::PrePlacementTab));
    assert!(session.is_paused());
    assert_eq!(draft_text(&session), None);
    assert_eq!(refused_pixels(&session), unmarked, "the new pause is clean");
    submit(&mut session, field);
    assert!(!session.is_paused(), "no old text refuses this Enter");
}

fn press_tab(session: &mut Session) {
    session.press(Key::Named(Named::Tab), None);
}

/// The pause, the text and its drawn mark are all still there.
fn assert_tab_kept_the_refused_text(session: &Session, typed: &str, unmarked: usize) {
    assert!(session.is_paused(), "Tab does not resume");
    assert_eq!(draft_text(session), Some(typed), "the text stays");
    assert!(
        refused_pixels(session) > unmarked,
        "the box stays marked: {}",
        refused_report(session, unmarked)
    );
}

#[test]
fn a_second_tab_after_a_refused_enter_keeps_the_pause_and_the_text() {
    let mut session = Session::docked();
    let unmarked = refused_pixels(&session);
    let before = session.app.interaction_state.annotation_tool.points.clone();
    let field = type_in_from_x(&mut session, "abc");
    submit(&mut session, field);
    for _ in 0..2 {
        let _ = session
            .app
            .update(Message::Tool(ToolMessage::PrePlacementTab));
        assert_tab_kept_the_refused_text(&session, "abc", unmarked);
    }
    let points = &session.app.interaction_state.annotation_tool.points;
    assert_eq!(*points, before, "no old or partial value was committed");
}

#[test]
fn tab_on_text_never_submitted_keeps_the_pause_in_the_focused_box() {
    // The detached form's first text box is a point coordinate.
    let mut session = Session::in_detached_properties();
    let unmarked = refused_pixels(&session);
    let j = Key::Character("j".into());
    let took_it = session.press_after(j, Some("j"), |ui, renderer| {
        run_operation(Box::new(FocusAnotherBox::default()), ui, renderer);
    });
    assert!(took_it, "the point box holds the keys");
    assert_eq!(session.override_text(), None, "and it is not Override");
    press_tab(&mut session);
    // The key lands in front of the box's shown value.
    assert_tab_kept_the_refused_text(&session, "j0.00", unmarked);
}

#[test]
fn tab_with_the_refused_text_in_another_box_keeps_the_pause() {
    let mut session = Session::docked();
    let unmarked = refused_pixels(&session);
    type_in_from_x(&mut session, "abc");
    press_tab(&mut session);
    assert_tab_kept_the_refused_text(&session, "abc", unmarked);
    assert!(session.type_j(), "the Override box still has the keys");
}

#[test]
fn the_resume_button_drops_the_text_a_tab_kept() {
    let mut session = Session::docked();
    let before = session.app.interaction_state.annotation_tool.points.clone();
    type_in_from_x(&mut session, "abc");
    press_tab(&mut session);
    assert!(session.is_paused());
    let _ = session
        .app
        .update(Message::Tool(ToolMessage::ResumePlacement));
    assert!(!session.is_paused(), "Resume resumes");
    assert_eq!(draft_text(&session), None, "the text is gone");
    let points = &session.app.interaction_state.annotation_tool.points;
    assert_eq!(*points, before, "the old value is the one in use");
}

#[test]
fn tab_on_readable_text_goes_on_placing() {
    let mut session = Session::docked();
    type_in_from_x(&mut session, "2.54");
    press_tab(&mut session);
    assert!(
        !session.is_paused(),
        "readable text does not hold the pause"
    );
    let from = session.app.interaction_state.annotation_tool.points[0];
    assert!((from.x - 2.54).abs() < 1e-9, "the value stands: {from:?}");
}

#[test]
fn a_stale_form_draft_does_not_hold_another_tools_pause() {
    let mut session = Session::docked();
    type_in_from_x(&mut session, "abc");
    session.app.interaction_state.current_tool = Tool::Wire;
    let _ = session
        .app
        .update(Message::Tool(ToolMessage::PrePlacementTab));
    assert!(!session.is_paused(), "only the dimension form refuses");
}

#[test]
fn the_resume_button_after_a_refused_enter_drops_the_text() {
    refused_text_ends_with_the_pause(ToolMessage::ResumePlacement);
}

#[test]
fn holding_esc_in_the_override_box_resumes_once_and_stays_armed() {
    let mut session = Session::docked();
    session.type_j();
    assert!(session.escape(), "the box took the press");
    for _ in 0..4 {
        session.escape_repeat();
        assert!(session.is_armed_with_points(), "a repeat cancels nothing");
        assert!(!session.is_paused());
    }
}

#[test]
fn a_new_esc_press_after_a_hold_cancels_even_when_the_release_was_lost() {
    let mut session = Session::docked();
    session.escape();
    session.escape_repeat();
    assert!(session.is_armed_with_points());
    session.escape();
    assert!(!session.is_armed_with_points(), "a new press cancels");
    let tool = &session.app.interaction_state.annotation_tool;
    assert!(!tool.is_resume_esc_held, "the hold ended with that press");
}

#[test]
fn the_release_on_the_keyboard_path_ends_the_hold() {
    let mut session = Session::docked();
    session.escape();
    session.escape_repeat();
    assert!(session.is_armed_with_points());
    session.escape_release();
    let tool = &session.app.interaction_state.annotation_tool;
    assert!(!tool.is_resume_esc_held, "the press is over");
    session.escape_repeat();
    assert!(
        !session.is_armed_with_points(),
        "a later repeat is not that press's"
    );
}

#[test]
fn a_repeat_after_the_window_lost_focus_is_not_ignored() {
    let mut session = Session::docked();
    session.escape();
    session.window_event(iced::window::Event::Unfocused);
    session.escape_repeat();
    assert!(
        !session.is_armed_with_points(),
        "the hold ended with the focus, so this Esc is answered as usual"
    );
}

#[test]
fn a_repeat_of_esc_with_no_resume_behind_it_is_answered_as_usual() {
    let mut session = Session::docked();
    session.enter();
    assert!(!session.is_paused());
    session.escape_repeat();
    assert!(!session.is_armed_with_points(), "nothing swallows this one");
}

#[test]
fn a_repeat_reaching_the_focused_box_does_not_resume() {
    let mut session = Session::docked();
    session.type_j();
    assert!(session.escape_repeat(), "the box keeps the held key");
    assert!(session.is_paused(), "only a press resumes");
    assert_eq!(session.override_text(), Some("j"), "the edit stays");
}

fn type_in_from_x(session: &mut Session, typed: &str) -> AnnotationField {
    let field = AnnotationField::DimensionPoint(false, Axis::X);
    let typed = AnnotationPanelMsg::FieldTyped(field, typed.into());
    let _ = session
        .app
        .update(Message::Dock(crate::dock::DockMessage::Panel(
            PanelMsg::Annotation(typed),
        )));
    field
}

/// The box's Esc answers only the pause, so a main-window menu stays open.
#[test]
fn esc_in_the_override_box_leaves_an_open_main_window_menu_open() {
    use crate::active_bar::ActiveBarMenu;
    let mut session = Session::docked();
    session.app.interaction_state.active_bar_menu = Some(ActiveBarMenu::Align);
    assert!(session.type_j(), "the box took the key");
    assert!(session.escape(), "the box answered the Esc");
    assert_eq!(
        session.app.interaction_state.active_bar_menu,
        Some(ActiveBarMenu::Align),
        "the menu stays open"
    );
    assert!(!session.is_paused(), "the one Esc resumes");
    assert_eq!(session.override_text(), None, "the edit is dropped");
    assert_eq!(
        session.app.interaction_state.current_tool,
        Tool::LinearDimension
    );
}

/// A dialog open in the main window is not on screen in the detached one.
#[test]
fn esc_in_a_detached_override_box_leaves_a_main_window_dialog_open() {
    let mut session = Session::in_detached_properties();
    session.app.ui_state.preferences_open = true;
    assert!(session.type_j(), "the detached box took the key");
    assert!(session.escape(), "the box answered the Esc");
    assert!(session.app.ui_state.preferences_open, "the dialog stays");
    assert!(!session.is_paused(), "the one Esc resumes");
    assert_eq!(session.override_text(), None, "the edit is dropped");
    assert_eq!(
        session.app.interaction_state.current_tool,
        Tool::LinearDimension
    );
}

#[test]
fn enter_in_override_keeps_the_pause_while_another_box_does_not_read() {
    let mut session = Session::docked();
    let field = type_in_from_x(&mut session, "abc");
    assert!(session.enter(), "the Override box took Enter");
    assert!(session.is_paused(), "the refused point holds the pause");
    let draft = &session.app.document_view.panel_ctx.annotation.draft;
    assert!(
        matches!(draft, Some((id, f, text)) if id.is_nil() && *f == field && text == "abc"),
        "the refused text stays in its box: {draft:?}"
    );
}

#[test]
fn enter_in_override_resumes_when_another_box_reads() {
    let mut session = Session::docked();
    type_in_from_x(&mut session, "2.54");
    assert!(session.enter(), "the Override box took Enter");
    assert!(!session.is_paused(), "a readable point does not hold it");
}

#[test]
fn after_enter_the_override_box_lets_go_of_the_keys() {
    let mut session = Session::docked();
    session.type_j();
    session.enter();
    assert!(!session.type_j(), "the next key reaches the app");
}

#[test]
fn after_esc_the_override_box_lets_go_of_the_keys() {
    let mut session = Session::docked();
    session.type_j();
    session.escape();
    assert!(!session.type_j(), "the next key reaches the app");
}

#[test]
fn after_esc_in_a_detached_window_the_box_lets_go_of_the_keys() {
    let mut session = Session::in_detached_properties();
    session.type_j();
    session.escape();
    assert!(!session.type_j(), "the next key reaches the app");
}
