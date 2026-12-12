//! Preferences ▸ Appearance ▸ Hardware acceleration (mockup row 144, #199):
//! where the row shows, and its status line.

use iced::system::{Graphics, GraphicsDevice};

use crate::app::{Message, PreferencesMsg, Signex, WindowMsg};
use crate::layout_probe::{LaidOutText, find, lay_out_texts};
use crate::preferences::PrefMsg;
use crate::schematic_gpu::tests::{fallen_back, on_opengl, report};

const LABEL: &str = "Hardware acceleration";

/// Tall enough to lay the whole Appearance page out.
const WINDOW: iced::Size = iced::Size::new(900.0, 2400.0);

/// The app on Preferences ▸ Appearance, launched with the tester switch on or off.
fn appearance(is_switch_on: bool) -> Signex {
    let (app, _boot) =
        Signex::new_boxed_from(None, signex_commands::admission::ConfineRule::desktop());
    let mut app = app.with_schematic_gpu_switch(is_switch_on);
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    app
}

fn send(app: &mut Signex, msg: PrefMsg) {
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(msg)));
}

fn reported(app: &mut Signex, report: Graphics) {
    let _ = app.update(Message::Window(WindowMsg::GraphicsReported(report)));
}

/// The card built the GPU path's pipelines (`crate::gpu_check`).
fn built(app: &mut Signex) {
    let built = WindowMsg::PipelinesChecked(crate::gpu_check::Verdict::Built);
    let _ = app.update(Message::Window(built));
}

fn texts(app: &Signex) -> Vec<LaidOutText> {
    lay_out_texts(app.view_preferences_body(), WINDOW)
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            bounds: t.bounds,
        })
        .collect()
}

fn shows(app: &Signex, what: &str) -> bool {
    texts(app).iter().any(|t| t.text == what)
}

#[test]
fn the_row_is_hidden_while_the_build_and_the_switch_are_off() {
    let mut app = appearance(false);
    assert!(!shows(&app, LABEL));
    assert!(shows(&app, "GPU Render"), "its neighbour is drawn");

    reported(&mut app, report(GraphicsDevice::Discrete));
    assert!(!shows(&app, LABEL));
}

#[test]
fn the_row_sits_between_the_layer_switcher_and_gpu_render() {
    let app = appearance(true);
    let texts = texts(&app);
    let y = |label: &str| find(&texts, label).bounds.y;
    assert!(y("Layer switcher") < y(LABEL));
    assert!(y(LABEL) < y("Checking the graphics card…"));
    assert!(y("Checking the graphics card…") < y("GPU Render"));
}

#[test]
fn the_status_line_names_the_card_or_why_it_is_not_in_use() {
    let llvmpipe = Graphics {
        adapter: "llvmpipe".to_owned(),
        ..report(GraphicsDevice::Software)
    };
    for (graphics, line) in [
        (
            report(GraphicsDevice::Discrete),
            "Using NVIDIA GeForce RTX 4060 (DirectX 12)",
        ),
        (
            fallen_back(),
            "Not in use: no compatible graphics card was found.",
        ),
        (
            llvmpipe,
            "Not in use: llvmpipe is a software graphics driver.",
        ),
        (
            on_opengl(GraphicsDevice::Integrated),
            "Not in use: drawing through OpenGL is not supported.",
        ),
    ] {
        let mut app = appearance(true);
        assert!(shows(&app, "Checking the graphics card…"));
        reported(&mut app, graphics);
        built(&mut app);
        assert!(shows(&app, line), "{line}");
        assert!(!shows(&app, "Checking the graphics card…"));
        assert!(
            app.ui_state.schematic_gpu.draft,
            "the switch keeps the user's choice"
        );

        send(&mut app, PrefMsg::DraftHardwareAcceleration(false));
        assert!(shows(&app, "Off"));
        assert!(!shows(&app, line), "{line}");
    }
}

/// The Preferences search finds the page by the row only where it shows.
#[test]
fn the_search_finds_the_row_only_where_it_shows() {
    for is_switch_on in [false, true] {
        let mut app = appearance(is_switch_on);
        // Off the page, so only the page list can name Appearance.
        send(
            &mut app,
            PrefMsg::Nav(crate::preferences::PrefNav::Annotation),
        );
        send(
            &mut app,
            PrefMsg::NavSearchChanged("hardware accel".to_owned()),
        );
        assert_eq!(shows(&app, "Appearance"), is_switch_on);
    }
}
