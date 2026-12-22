//! #1116 (mockup row 204): an image's fields on the headless path
//! (`set_image`) and the GUI path (Properties ▸ Image, the resize handles),
//! each one edit and one undo step, and Show in folder.

use signex_i18n::{MessageId, Translatable, ids};
use signex_types::schematic::{
    DrawingPlacement, Point, SchDrawing, SchImage, SelectedItem, SelectedKind,
};

use super::ImagesMsg;
use super::tests::{
    answered, app_in, empty_sheet, images, place, png, refusal, run_id, undo, write,
};
use crate::app::{EditMsg, Message, Signex};
use crate::canvas::GripMove;
use crate::panels::{AnnotationPanelMsg, ImagePanelField, PanelMsg};

/// An app with one 200 × 100 px image placed 50.8 mm wide; its id.
fn app_with_image(dir: &std::path::Path) -> (Signex, String) {
    let file = write(&dir.join("assets/images/plot.png"), &png(200, 100));
    let (mut app, _sheet) = app_in(dir, empty_sheet());
    let answer = answered(place(&mut app, &file, &["width=50.8"]));
    (app, answer["id"].as_str().expect("an id").to_string())
}

fn set(
    app: &mut Signex,
    id: &str,
    field: &str,
    value: &str,
) -> crate::app::command::CommandOutcome {
    let id = format!("id={id}");
    let field = format!("field={field}");
    let value = format!("value={value}");
    run_id(app, "set_image", &[&id, &field, &value])
}

fn select_image(app: &mut Signex) {
    let id = images(app)[0].uuid;
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(id, SelectedKind::Drawing)];
    app.update_selection_info();
    app.refresh_panel_ctx();
}

fn panel(app: &mut Signex, msg: super::ImagePanelMsg) {
    let _ = app.update(Message::Dock(crate::dock::DockMessage::Panel(
        PanelMsg::Annotation(AnnotationPanelMsg::Image(msg)),
    )));
}

#[test]
fn set_image_sets_one_field_as_one_undo_step_and_answers_the_image() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_image(dir.path());

    let answer = answered(set(&mut app, &id, "width", "25.4"));
    assert_eq!(answer["size"][0], 25.4);
    let height = answer["size"][1].as_f64().unwrap();
    assert!((height - 12.7).abs() < 1e-9, "the height follows: {height}");
    undo(&mut app);
    assert!((images(&app)[0].width - 50.8).abs() < 1e-9, "one undo step");

    let answer = answered(set(&mut app, &id, "scale", "file"));
    // 200 px at 96 dpi is 52.916… mm: Reset to file size.
    assert!((answer["scale"].as_f64().unwrap() - 100.0).abs() < 1e-9);

    answered(set(&mut app, &id, "keep_aspect", "false"));
    let answer = answered(set(&mut app, &id, "height", "40"));
    assert_eq!(answer["size"][1], 40.0);
    assert!((answer["size"][0].as_f64().unwrap() - 52.916_666).abs() < 1e-3);

    let answer = answered(set(&mut app, &id, "opacity", "40"));
    assert_eq!(answer["opacity"], 40);
    let answer = answered(set(&mut app, &id, "border", "true"));
    assert_eq!(answer["border"], true);
    let answer = answered(set(&mut app, &id, "placement", "above"));
    assert_eq!(answer["placement"], "above");
    let sheet = app.document_state.active_engine().unwrap().document();
    assert_eq!(
        sheet.drawing_placement(images(&app)[0].uuid),
        DrawingPlacement::Above
    );
    let answer = answered(set(&mut app, &id, "bounds", "10.16,20.32,30,15"));
    assert_eq!(answer["position"][0], 10.16);
    assert_eq!(answer["size"][0], 30.0);
}

#[test]
fn set_image_refuses_a_bad_field_value_or_id() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_image(dir.path());
    assert!(refusal(set(&mut app, &id, "colour", "red")).contains("`field` is one of"));
    assert!(refusal(set(&mut app, &id, "width", "0")).contains("from 0.1 mm"));
    assert!(refusal(set(&mut app, &id, "opacity", "120")).contains("0 to 100"));
    assert!(refusal(set(&mut app, &id, "placement", "middle")).contains("behind or above"));
    let other = uuid::Uuid::now_v7().to_string();
    assert!(refusal(set(&mut app, &other, "width", "10")).contains("no image"));
    assert!(
        (images(&app)[0].width - 50.8).abs() < 1e-9,
        "nothing changed"
    );
}

#[test]
fn the_properties_rows_edit_the_selected_image_on_enter() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _id) = app_with_image(dir.path());
    select_image(&mut app);

    panel(
        &mut app,
        super::ImagePanelMsg::FieldTyped(ImagePanelField::Width, "30".into()),
    );
    assert!(
        (images(&app)[0].width - 50.8).abs() < 1e-9,
        "a keystroke is a draft"
    );
    panel(
        &mut app,
        super::ImagePanelMsg::FieldSubmitted(ImagePanelField::Width),
    );
    let image = &images(&app)[0];
    assert!((image.width - 30.0).abs() < 1e-9);
    assert!((image.height - 15.0).abs() < 1e-9);

    panel(&mut app, super::ImagePanelMsg::KeepAspectToggled(false));
    assert!(!images(&app)[0].keep_aspect);
    panel(&mut app, super::ImagePanelMsg::BorderPicked(true));
    assert!(images(&app)[0].border);
    panel(&mut app, super::ImagePanelMsg::ResetToFileSizePressed);
    assert!((images(&app)[0].scale_percent().unwrap() - 100.0).abs() < 1e-9);
    panel(
        &mut app,
        super::ImagePanelMsg::FieldTyped(ImagePanelField::Opacity, "25".into()),
    );
    panel(
        &mut app,
        super::ImagePanelMsg::FieldSubmitted(ImagePanelField::Opacity),
    );
    assert_eq!(images(&app)[0].opacity, 25);

    panel(&mut app, super::ImagePanelMsg::RemovePressed);
    assert!(images(&app).is_empty(), "Remove image deletes it");
    undo(&mut app);
    assert_eq!(images(&app).len(), 1, "as one undo step");
}

/// An image's box as its handles drag it: top-left and size.
type ImageBox = (Point, (f64, f64));

/// The first image's box.
fn image_box(app: &Signex) -> ImageBox {
    let image = &images(app)[0];
    (image.position, (image.width, image.height))
}

/// A handle drop of the first image from the box `from` to `now`.
fn handle_dropped(app: &mut Signex, from: ImageBox, now: ImageBox) {
    let id = images(app)[0].uuid;
    let moved = GripMove { from, now };
    let _ = app.update(Message::Edit(EditMsg::Images(ImagesMsg::HandleDropped {
        id,
        moved,
    })));
}

/// Where the active sheet's edit history stands.
fn steps(app: &Signex) -> usize {
    let engine = app.document_state.active_engine().expect("engine");
    engine.undo_position()
}

/// Another edit of the first image while a handle is held: one undo step.
fn edit_meanwhile(app: &mut Signex, edit: impl FnOnce(&mut SchImage)) {
    let mut image = images(app)[0].clone();
    edit(&mut image);
    let drawing = SchDrawing::Image(image);
    let command = signex_engine::Command::UpdateSchDrawing { drawing };
    assert!(app.apply_engine_command(command, true, true), "edited");
}

/// The newest notice says `why`.
fn assert_notice(app: &Signex, why: MessageId) {
    let notice = app.ui_state.toasts.shown().last().map(|t| t.text.clone());
    assert_eq!(notice, Some(Translatable::from(why)), "the notice says why");
}

#[test]
fn a_handle_drop_is_one_edit_of_the_box() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _id) = app_with_image(dir.path());

    let from = image_box(&app);
    handle_dropped(&mut app, from, (Point::new(12.7, 12.7), (60.96, 30.48)));

    let image = &images(&app)[0];
    assert_eq!(image.position, Point::new(12.7, 12.7));
    assert_eq!((image.width, image.height), (60.96, 30.48));
    undo(&mut app);
    assert!((images(&app)[0].width - 50.8).abs() < 1e-9);
}

/// The image is moved while its bottom-right handle is held: the drop
/// writes the new size and keeps the move, as one more undo step.
#[test]
fn a_handle_drop_keeps_a_move_made_while_the_handle_was_held() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _id) = app_with_image(dir.path());
    let from = image_box(&app);
    let moved_to = Point::new(from.0.x + 12.7, from.0.y + 25.4);
    edit_meanwhile(&mut app, |image| image.position = moved_to);
    let step = steps(&app);

    handle_dropped(&mut app, from, (from.0, (60.96, 30.48)));

    assert_eq!(image_box(&app), (moved_to, (60.96, 30.48)));
    assert_eq!(steps(&app), step + 1, "one undo step");
}

/// The image is resized by another edit while a handle is held (a typed
/// width, an undo): the drop is cancelled with a notice and no undo step.
#[test]
fn a_handle_drop_on_a_box_resized_meanwhile_is_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _id) = app_with_image(dir.path());
    let from = image_box(&app);
    edit_meanwhile(&mut app, |image| {
        image.width = 40.64;
        image.height = 20.32;
    });
    let (before, step) = (image_box(&app), steps(&app));

    handle_dropped(&mut app, from, (from.0, (60.96, 30.48)));

    assert_eq!(image_box(&app), before, "the drop changed nothing");
    assert_eq!(steps(&app), step, "the drop added no undo step");
    assert_notice(&app, ids::OVERLAY_GRIP_DROP_CHANGED);
}

#[test]
fn a_handle_drop_on_an_image_deleted_meanwhile_is_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _id) = app_with_image(dir.path());
    let from = image_box(&app);
    let id = images(&app)[0].uuid;
    let items = vec![SelectedItem::new(id, SelectedKind::Drawing)];
    let command = signex_engine::Command::DeleteSelection { items };
    assert!(app.apply_engine_command(command, true, true), "deleted");
    let step = steps(&app);

    let moved = GripMove {
        from,
        now: (from.0, (60.96, 30.48)),
    };
    let _ = app.update(Message::Edit(EditMsg::Images(ImagesMsg::HandleDropped {
        id,
        moved,
    })));

    assert!(images(&app).is_empty(), "still deleted");
    assert_eq!(steps(&app), step, "the drop added no undo step");
    assert_notice(&app, ids::OVERLAY_GRIP_DROP_GONE);
}

#[test]
fn show_image_in_folder_answers_the_paths_and_a_headless_run_launches_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_image(dir.path());
    app.ui_state.io.opener = crate::io_ports::Opener::Refuse;
    let operand = format!("id={id}");

    let answer = answered(run_id(&mut app, "show_image_in_folder", &[&operand]));

    assert_eq!(
        answer["path"],
        dir.path()
            .join("assets/images/plot.png")
            .display()
            .to_string()
    );
    assert_eq!(
        answer["folder"],
        dir.path().join("assets/images").display().to_string()
    );
    assert_eq!(answer["shown"], false);
}

/// At the window the answer says the file manager shows the folder. Only
/// the answer is read: the command's launch is never started.
#[test]
fn show_image_in_folder_at_the_window_answers_that_the_folder_is_shown() {
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = app_with_image(dir.path());

    let answer = app
        .image_folder_answer(id.parse().expect("a uuid"))
        .expect("an answer");

    assert_eq!(answer["shown"], true);
}

/// The same image in an app the headless configurator booted: nothing is
/// shown. That configurator's config-root override is process-wide, so it
/// runs in a child process ([`probe`]).
#[test]
fn show_image_in_folder_in_a_headless_run_answers_that_nothing_is_shown() {
    crate::app::headless_run_tests::run_probe(module_path!(), "images_shown");
}

#[test]
fn probe() {
    use crate::app::headless_run_tests as run;
    let Some(scenario) = run::probe_scenario() else {
        return;
    };
    let _root = run::isolate_config_root();
    assert_eq!(scenario, "images_shown", "unknown scenario");
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = app_with_image(dir.path());
    let mut app = run::into_headless_run(app);
    let operand = format!("id={id}");
    let answer = answered(run_id(&mut app, "show_image_in_folder", &[&operand]));
    assert_eq!(answer["shown"], false);
    run::say_probe_ran(&scenario);
}
