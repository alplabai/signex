//! Running the application: the body of the Community `main`, and the entry
//! point a binary built on this crate calls with its extensions (#2495,
//! `docs/EXTENSION_API.md`).

use std::cell::Cell;

use iced::Task;

use crate::app::{Message, Signex};
pub use crate::branding::Branding;
use crate::extension::{Extension, ExtensionHost};
use crate::fonts::bundled;
use crate::startup_args::StartupAction;
use crate::{diagnostics, fonts, gpu_backend, pan_zoom_bench, startup_args};

/// How the input bench was asked for (#3946). A build without the
/// `input-bench` feature has none: no value of this type exists there.
#[cfg(feature = "input-bench")]
use crate::input_bench::InputBenchConfig as InputBenchSetup;
#[cfg(not(feature = "input-bench"))]
#[derive(Debug, Clone)]
enum InputBenchSetup {}

/// The app as iced holds it: in its box. iced keeps its state in frames on
/// the main stack (its `Instance`, then its main future), and the app is
/// about 75 KB, so a by-value app overflowed Windows' 1 MB main stack before
/// the first window (#3797).
#[doc(hidden)]
pub struct WindowApp(Box<Signex>);

impl WindowApp {
    fn update(&mut self, message: Message) -> Task<Message> {
        self.0.update(message)
    }

    fn view(&self, window: iced::window::Id) -> iced::Element<'_, Message> {
        self.0.view(window)
    }

    fn title(&self, window: iced::window::Id) -> String {
        self.0.title(window)
    }

    fn theme(&self, window: iced::window::Id) -> Option<iced::Theme> {
        self.0.theme(window)
    }

    fn subscription(&self) -> iced::Subscription<Message> {
        self.0.subscription()
    }

    fn scale_factor(&self, window: iced::window::Id) -> f32 {
        self.0.scale_factor(window)
    }

    fn native_menu(&self) -> iced::menu::Menu<Message> {
        self.0.native_menu()
    }
}

/// The window's boot, which iced runs once on the main thread: the app with
/// the command-line documents (or the pan/zoom bench's board) opening, and
/// `branding` and `extensions` installed. The app stays in the box it is
/// built in (#3797). Public for the stack test.
#[doc(hidden)]
pub fn boot_window(
    bench: Option<&pan_zoom_bench::BenchConfig>,
    startup_paths: Vec<std::path::PathBuf>,
    branding: Branding,
    extensions: ExtensionHost,
    schematic_gpu_switch: bool,
) -> (WindowApp, Task<Message>) {
    boot_window_with(
        bench,
        None,
        startup_paths,
        branding,
        extensions,
        schematic_gpu_switch,
    )
}

/// [`boot_window`] with the input bench a launch may have asked for (#3946).
fn boot_window_with(
    bench: Option<&pan_zoom_bench::BenchConfig>,
    input_bench: Option<&InputBenchSetup>,
    startup_paths: Vec<std::path::PathBuf>,
    branding: Branding,
    extensions: ExtensionHost,
    schematic_gpu_switch: bool,
) -> (WindowApp, Task<Message>) {
    let (mut app, task) = match (bench, input_bench) {
        (Some(config), _) => Signex::boot_pan_zoom_bench(config.clone()),
        #[cfg(feature = "input-bench")]
        (None, Some(config)) => Signex::boot_input_bench(config.clone(), startup_paths),
        #[cfg(not(feature = "input-bench"))]
        (None, Some(never)) => match *never {},
        (None, None) => Signex::boot_boxed(startup_paths),
    };
    app.set_branding(branding);
    app.install_extensions(extensions);
    app.set_schematic_gpu_switch(schematic_gpu_switch);
    // Logs and written files name this launch's product too.
    signex_i18n::I18n::install_off_screen(app.off_screen_i18n());
    (WindowApp(app), task)
}

/// Run the application with `extensions` installed. The Community binary
/// passes none. Returns when the last window closes; exits the process
/// (status 2) on a refused launch, an invalid extension set included.
pub fn run(extensions: Vec<Box<dyn Extension>>) -> iced::Result {
    run_with(Branding::default(), extensions)
}

/// [`run`] for a binary with its own names (#2958): `branding` names the
/// product in every user-visible string and the binary in `--help`,
/// `--version` and the stderr prefix.
pub fn run_with(branding: Branding, extensions: Vec<Box<dyn Extension>>) -> iced::Result {
    let binary = branding.binary_name.clone();
    let refuse = |why: String| -> ! {
        eprintln!("[{binary}] {why}");
        std::process::exit(2);
    };
    // `--version` / `--help` must answer before logging, fonts, iced or
    // wgpu are touched, so they work on a machine with no display or GPU.
    let startup_paths = match startup_args::startup_action_from_env() {
        StartupAction::PrintVersion => {
            println!("{}", startup_args::version_text(&binary));
            return Ok(());
        }
        StartupAction::PrintHelp => {
            println!("{}", startup_args::help_text(&binary));
            return Ok(());
        }
        // File associations launch `signex <path>...` (#317). Read once;
        // the boot closure hands each path to the normal open flow.
        StartupAction::Launch(paths) => paths,
        // A relative path with no readable working directory (#2619).
        StartupAction::Refused(why) => {
            eprintln!("[{binary}] {why}");
            std::process::exit(2);
        }
    };

    let schematic_gpu_switch = gpu_backend::schematic_gpu_switch();

    // The pan/zoom frame bench, a dev/QA mode (#2472, docs/PERFORMANCE.md):
    // it opens its own board instead of the command-line documents.
    let bench = match pan_zoom_bench::BenchConfig::from_env() {
        None => None,
        Some(Ok(config)) if config.board.is_file() => Some(config),
        Some(Ok(config)) => {
            eprintln!(
                "[{binary}] {}: no such board file: {}",
                pan_zoom_bench::ENV_BOARD,
                config.board.display()
            );
            std::process::exit(2);
        }
        Some(Err(error)) => {
            eprintln!("[{binary}] {error}");
            std::process::exit(2);
        }
    };

    #[cfg(feature = "input-bench")]
    let mut startup_paths = startup_paths;
    // Gone with the end of this function, after the last window.
    #[cfg(feature = "input-bench")]
    let (input_bench, _bench_folder) = {
        // The input bench, a dev/QA mode (#3946, docs/PERFORMANCE.md). Its
        // script runs on settings of its own, so it comes before anything
        // reads one; after every other refusal, so no folder is left behind.
        let input_bench = crate::input_bench::InputBenchConfig::from_env()
            .map(|config| config.unwrap_or_else(|why| refuse(why)));
        if input_bench.is_some() && bench.is_some() {
            refuse(format!(
                "{} and the input bench cannot run together",
                pan_zoom_bench::ENV_BOARD
            ));
        }
        let folder = input_bench.as_ref().map(|config| {
            let folder = tempfile::Builder::new().prefix("signex-bench-").tempdir();
            let folder = folder.unwrap_or_else(|error| refuse(error.to_string()));
            match config.set_up(folder.path()) {
                // The second document opens first, so the first one's tab
                // is in front.
                Ok(Some(document)) => match config.set_up_also(folder.path()) {
                    Ok(also) => startup_paths = also.into_iter().chain([document]).collect(),
                    Err(why) => {
                        drop(folder);
                        refuse(why)
                    }
                },
                Ok(None) => {}
                Err(why) => {
                    drop(folder);
                    refuse(why)
                }
            }
            folder
        });
        (input_bench, folder)
    };
    #[cfg(not(feature = "input-bench"))]
    let input_bench: Option<InputBenchSetup> = {
        let asked = [
            "SIGNEX_BENCH_INPUT",
            "SIGNEX_BENCH_RECORD",
            "SIGNEX_BENCH_VIEW",
            "SIGNEX_BENCH_SELECTED",
            "SIGNEX_BENCH_ALSO",
            "SIGNEX_BENCH_EDGE_PAN",
        ]
        .into_iter()
        .find(|key| std::env::var_os(key).is_some_and(|value| !value.is_empty()));
        if let Some(key) = asked {
            refuse(format!(
                "{key}: this build has no input bench (--features input-bench)"
            ));
        }
        None
    };

    if let Err(error) = diagnostics::init_logging_as(&branding.product_name) {
        eprintln!("[{binary}] failed to initialize logging: {error:#}");
    }

    // After logging, so what wgpu reports while probing the adapters is kept.
    gpu_backend::prefer_dx12_on_windows();

    // Installed after logging (so a preference read logs) and before any
    // window, so a bad set refuses the launch the way a bad argument does.
    let extensions = match ExtensionHost::install(extensions) {
        Ok(mut host) => {
            // Read once, before any window, like the UI font below. The
            // Community binary installs none and reads nothing.
            if !host.is_empty() {
                host.load_preferences(&fonts::read_extension_prefs());
            }
            Cell::new(Some(host))
        }
        Err(error) => {
            eprintln!("[{binary}] {error}");
            std::process::exit(2);
        }
    };

    // Read the persisted UI font preference (defaults to "Inter").
    let ui_font = signex_widgets::ui_font::set_launch_family(&fonts::read_ui_font_pref());
    // `Font::MONOSPACE` draws the bundled mono face, not the platform's.
    signex_widgets::ui_font::map_generic_monospace_for_launch();

    iced::daemon(
        move || {
            // iced boots once; a second boot would run without the
            // extensions, so it stops here instead.
            let host = extensions
                .take()
                .expect("the extensions are installed into the first boot only");
            boot_window_with(
                bench.as_ref(),
                input_bench.as_ref(),
                startup_paths.clone(),
                branding.clone(),
                host,
                schematic_gpu_switch,
            )
        },
        WindowApp::update,
        WindowApp::view,
    )
    // macOS: the app installs its own menu bar (`.menu` below), so winit's
    // default one is off, and Command+Q / Dock Quit / logout reach
    // `system::quit_requests` for the unsaved-changes guard instead of
    // quitting at once. See docs/MENU_BAR.md, "Native macOS menu".
    .settings(iced::Settings {
        default_menu: false,
        exit_on_quit_request: false,
        ..iced::Settings::default()
    })
    .menu(WindowApp::native_menu)
    .title(WindowApp::title)
    .theme(WindowApp::theme)
    .subscription(WindowApp::subscription)
    .scale_factor(WindowApp::scale_factor)
    // 4x multisampling for canvas meshes (vector outlines of oversize text,
    // polygon fills). Only iced's mesh pass is multisampled, and it resolves
    // into the single-sample frame, so signex-gfx's own pipelines are unaffected.
    .antialiasing(fonts::read_antialiasing_pref())
    // Iosevka (canvas text), Roboto and Inter (UI chrome), JetBrains Mono
    // (chrome-only mono text) and iced_aw's icon font; the list is shared
    // with the test layout probe.
    .fonts(bundled::registered())
    // Default UI font resolves through the Preferences-panel pick. When
    // it matches a bundled family ("Inter" / "Roboto" / "Iosevka") iced uses the
    // embedded TTF directly; otherwise it falls back to a system font.
    .default_font(ui_font)
    .run()
}
