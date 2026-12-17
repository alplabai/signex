//! Renders the Graphite screens at 1440x900 in both Graphite themes, for a
//! visual check against the design mock-ups.
//!
//! Not part of the normal run: it needs a GPU adapter. Set `GRAPHITE_SHOTS_DIR`
//! to the output directory (and optionally `GRAPHITE_ONLY` to one screen name)
//! and run
//!
//! ```text
//! GRAPHITE_SHOTS_DIR=out cargo test -p signex-app --test screens -- --ignored graphite_screens::
//! ```
//!
//! `GRAPHITE_ONLY` also takes a comma-separated list. A screen name it lists
//! that the harness does not know fails the run and names the id.
//!
//! Files are `<screen>-<light|dark>.png`. A screen that cannot be set up is
//! reported and skipped.

#![expect(
    clippy::let_underscore_must_use,
    reason = "integration tests discard Results with `let _ = ...` routinely; see regression.rs"
)]

use crate::settle_support;

use iced::advanced::renderer::Style;
use iced::{Color, Font, Pixels, Size};
use iced_runtime::UserInterface;
use iced_runtime::user_interface::Cache;
use iced_wgpu::wgpu;
use signex_app::app::{
    AnnotateMsg, CommandPaletteMsg, ContextMenuMsg, FileMsg, Message, NotebookMsg, PreferencesMsg,
    ProjectTreeAction, RenameMsg, Signex,
};
use signex_app::canvas::CanvasEvent;
use signex_app::dock::{DockMessage, PanelPosition};
use signex_app::library::LibraryMessage;
use signex_app::library::messages::{FootprintEditorMsg, PrimitiveEdit};
use signex_app::panels::{FootprintPropsPage, FpGuideMsg, PageFormatMode, PanelKind, PanelMsg};
use signex_app::preferences::{KeymapDraftNotWritten, KeymapDraftWritten, PrefMsg, PrefNav};
use signex_app::start_screen::{StartPage, StartScreenMsg};
use signex_library::adapters::local_git::{LibraryInitOptions, LocalGitAdapter};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::{FootprintFile, PadKind};
use signex_types::theme::ThemeId;
use std::path::{Path, PathBuf};

const WIDTH: u32 = 1440;
const HEIGHT: u32 = 900;

fn gpu() -> Option<iced::Renderer> {
    let instance = wgpu::Instance::default();
    let adapter =
        futures::executor::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .ok()?;
    let (device, queue) =
        futures::executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("guide_screenshots_device"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .ok()?;
    let engine = iced_wgpu::Engine::new(
        &adapter,
        device,
        queue,
        wgpu::TextureFormat::Rgba8Unorm,
        None,
        iced::advanced::graphics::Shell::headless(),
    );
    let mut fonts = iced::advanced::graphics::text::font_system()
        .write()
        .expect("font system");
    for face in signex_app::fonts::bundled::BUNDLED_FONTS {
        fonts.load_font(std::borrow::Cow::Borrowed(face));
    }
    drop(fonts);
    Some(iced::Renderer::Primary(iced_wgpu::Renderer::new(
        engine,
        iced::advanced::renderer::Settings {
            font: Font::new("Roboto"),
            text_size: Pixels(16.0),
            ..Default::default()
        },
    )))
}

/// Draw the app's main window and return its RGBA pixels.
fn draw(renderer: &mut iced::Renderer, app: &Signex) -> Vec<u8> {
    let window = app.ui_state.main_window_id.expect("main window");
    draw_window(renderer, app, window, (WIDTH, HEIGHT))
}

/// Draw window `window` at `(w, h)` physical pixels.
fn draw_window(
    renderer: &mut iced::Renderer,
    app: &Signex,
    window: iced::window::Id,
    (w, h): (u32, u32),
) -> Vec<u8> {
    let theme = app.theme(window).expect("theme");
    let size = Size::new(w as f32, h as f32);
    let mut ui = UserInterface::build(app.view(window), size, Cache::default(), renderer);
    // The canvas applies a pending fit and learns its size on a redraw event.
    let mut ignored = iced::advanced::shell::Bus::new();
    let waker = iced::advanced::shell::Waker::noop();
    let _ = ui.update(
        &iced::window::Headless,
        &waker,
        &[iced::Event::Window(iced::window::Event::RedrawRequested(
            std::time::Instant::now(),
        ))],
        iced::mouse::Cursor::Unavailable,
        renderer,
        &mut ignored,
    );
    ui.draw(
        renderer,
        &theme,
        &Style {
            text_color: Color::WHITE,
        },
        iced::mouse::Cursor::Unavailable,
    );
    let viewport = iced::advanced::graphics::Viewport::with_physical_size(
        Size::new(w, h),
        iced::advanced::renderer::Scale::default(),
    );
    let iced::Renderer::Primary(wgpu_renderer) = renderer else {
        unreachable!("built as Primary")
    };
    wgpu_renderer.screenshot(&viewport, theme.palette().background.base.color)
}

fn save_png(rgba: &[u8], dir: &Path, name: &str, (w, h): (u32, u32)) {
    image::save_buffer(dir.join(name), rgba, w, h, image::ColorType::Rgba8).expect("write png");
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("read_dir") {
        let entry = entry.expect("entry");
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            std::fs::copy(entry.path(), &dest).expect("copy");
        }
    }
}

fn manifest(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel)
}

/// A fresh app in `theme`, picked the way Preferences does but never saved.
fn fresh(theme: ThemeId) -> Signex {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.window_size = (WIDTH as f32, HEIGHT as f32);
    // Applied without a Save, so the user's prefs file is never written; the
    // update after it refreshes the panel tokens.
    app.ui_state.theme_id = theme;
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
        PrefMsg::DraftTheme(theme),
    )));
    app
}

struct Fixture {
    tmp: tempfile::TempDir,
    sample: PathBuf,
    pcb: PathBuf,
    stock: PathBuf,
    footprint: PathBuf,
    /// A stock footprint with a through-hole pad, and that pad's index.
    tht_footprint: Result<(PathBuf, usize), String>,
    symbol: PathBuf,
}

/// The first footprint in `dir` (by file name) with a through-hole pad.
fn first_tht_footprint(dir: &Path) -> Result<(PathBuf, usize), String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    files.sort();
    files
        .into_iter()
        .find_map(|path| {
            let text = std::fs::read_to_string(&path).ok()?;
            let file = FootprintFile::from_toml_str(&text).ok()?;
            let pad = file
                .footprints
                .first()?
                .pads
                .iter()
                .position(|p| p.kind == PadKind::Tht)?;
            Some((path, pad))
        })
        .ok_or_else(|| "no stock footprint has a through-hole pad".to_string())
}

fn first_file(dir: &Path) -> PathBuf {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read_dir")
        .map(|e| e.expect("entry").path())
        .collect();
    files.sort();
    files.remove(0)
}

fn fixture() -> Fixture {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let sample = tmp.path().join("sample");
    copy_dir(&manifest("assets/sample-project"), &sample);
    // A realistic board with an outline, holes and a keepout.
    let pcb = tmp.path().join("mixed-tht-smd.snxpcb");
    std::fs::copy(
        manifest("../signex-types/tests/corpus/pcb/real/mixed-tht-smd.snxpcb"),
        &pcb,
    )
    .expect("copy pcb");
    let stock_dir = tmp.path().join("stock");
    copy_dir(&manifest("../../assets/stock-library"), &stock_dir);
    Fixture {
        footprint: first_file(&stock_dir.join("footprints")),
        tht_footprint: first_tht_footprint(&stock_dir.join("footprints")),
        symbol: first_file(&stock_dir.join("symbols")),
        stock: stock_dir.join("Stock.snxlib"),
        sample: sample.join("linear-regulator.snxprj"),
        pcb,
        tmp,
    }
}

fn mount_stock(app: &mut Signex, fx: &Fixture) {
    app.library.pending_mounts.clear();
    app.library.stock_library_root = Some(fx.stock.clone());
    app.library.stock_editable = true;
    app.library.open_library(fx.stock.clone()).expect("mount");
}

/// An empty user library `<dir>/<name>/<name>.snxlib` with no version
/// control; returns its `.snxlib` path.
fn new_library(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let file = dir.join(name).join(format!("{name}.snxlib"));
    let manifest = SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: uuid::Uuid::now_v7(),
        library: LibrarySection {
            name: name.into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    };
    let options = LibraryInitOptions {
        enable_git: false,
        use_lfs: false,
    };
    LocalGitAdapter::init(&file, manifest, options).map_err(|e| e.to_string())?;
    Ok(file)
}

/// A blank A4 sheet `name` with its own id, written next to the sample
/// project (outside its sheet list); returns its path.
fn new_sheet(fx: &Fixture, name: &str) -> Result<PathBuf, String> {
    let dir = fx
        .sample
        .parent()
        .ok_or("the sample project has no folder")?;
    let sheet = signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".into(),
        ..Default::default()
    };
    let text = signex_types::format::SnxSchematic::new(sheet)
        .write_string()
        .map_err(|e| e.to_string())?;
    let path = dir.join(name);
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

fn open_sample(app: &mut Signex, r: &mut iced::Renderer, fx: &Fixture) {
    settle_support::settle(app, Message::File(FileMsg::Opened(Some(fx.sample.clone()))));
    settle_support::settle(
        app,
        Message::File(FileMsg::Opened(Some(fx.sample.with_extension("snxsch")))),
    );
    let _ = draw(r, app);
    // Fit the whole sheet paper, so its frame and title block are in view.
    app.interaction_state.active_canvas().fit_to_sheet();
    let _ = draw(r, app);
}

fn select_panel(app: &mut Signex, kind: PanelKind) {
    for pos in [
        PanelPosition::Left,
        PanelPosition::Right,
        PanelPosition::Bottom,
    ] {
        if let Some(i) = app
            .document_view
            .dock
            .panel_kinds(pos)
            .iter()
            .position(|k| *k == kind)
        {
            let _ = app.update(Message::Dock(DockMessage::SelectTab(pos, i)));
            return;
        }
    }
    eprintln!("no {kind:?} tab in any dock");
}

/// The key path of the Projects tree row whose own key is `key`.
fn tree_key(app: &Signex, key: &str) -> Result<Vec<String>, String> {
    fn walk(nodes: &[signex_widgets::tree_view::TreeNode], key: &str) -> Option<Vec<String>> {
        nodes.iter().find_map(|node| {
            if node.key == key {
                return Some(vec![node.key.clone()]);
            }
            let mut path = walk(&node.children, key)?;
            path.insert(0, node.key.clone());
            Some(path)
        })
    }
    walk(app.document_view.panel_ctx.project_tree.as_slice(), key)
        .ok_or_else(|| format!("no {key} row in the Projects tree"))
}

/// The sample sheet open with nothing selected, Properties on Document
/// Options ▸ General and its General section folded, so Page Options is in
/// view down to Show Title Block (mockup row 40).
fn page_options(app: &mut Signex, r: &mut iced::Renderer, fx: &Fixture) {
    open_sample(app, r, fx);
    select_panel(app, PanelKind::Properties);
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PropertiesTab(
        0,
    ))));
    let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::ToggleSection(
        "prop_general".to_string(),
    ))));
}

/// Mockup row 199: three ripple readings of +3V3 (one failing, one stale)
/// and two scope-capture attachments, written as the sample project's
/// notebook with the capture files in `notebook/attachments/scope/`.
const MEASURED_NOTEBOOK: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
#import \"@signex/notebook:0.1.0\": *\n\
= Bring-up measurements\n\
== Ripple and efficiency\n\
#measurement(id: \"MEAS-002\", target: net(\"+3V3\"), quantity: \"ripple\", value: 41.0, unit: \"mV\", limit: (max: 30), timestamp: \"2026-10-02\", rev: \"A\")\n\
#measurement(id: \"MEAS-005\", target: net(\"+3V3\"), quantity: \"ripple\", value: 27.0, unit: \"mV\", limit: (max: 30), timestamp: \"2026-10-09\", rev: \"A rework\", taken-with: (\"L1\": \"3.3 µH\"))\n\
#measurement(id: \"MEAS-009\", target: net(\"+3V3\"), quantity: \"ripple\", value: 18.0, unit: \"mV\", limit: (max: 30), computed: 16.7, timestamp: \"2026-11-24T15:12\", rev: \"B\", board: \"SN 0007\", conditions: \"12.0 V · 2.0 A · 25 °C\", operator: \"j.berg\")\n\
#attachment(\"scope/start-up.csv\", caption: \"start-up capture\")\n\
#attachment(\"scope/ripple.csv\", caption: \"ripple capture\")\n";

/// The sample project's notebook with [`MEASURED_NOTEBOOK`] and its capture
/// files.
fn measured_notebook(fx: &Fixture) -> Result<(), String> {
    let project = fx
        .sample
        .parent()
        .ok_or("the sample project has no folder")?;
    let notebook = project.join("notebook");
    let scope = notebook.join("attachments").join("scope");
    std::fs::create_dir_all(&scope).map_err(|e| e.to_string())?;
    let capture = "t,v\n0,0\n1,9\n2,-9\n3,9\n4,-9\n5,0\n";
    for name in ["start-up.csv", "ripple.csv"] {
        std::fs::write(scope.join(name), capture).map_err(|e| e.to_string())?;
    }
    std::fs::write(notebook.join("design.snxnbk"), MEASURED_NOTEBOOK).map_err(|e| e.to_string())
}

fn tree_action(app: &mut Signex, action: ProjectTreeAction) {
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        action,
    )));
}

type Build = fn(&mut Signex, &mut iced::Renderer, &Fixture) -> Result<(), String>;

/// Screens whose setup logs an error to the in-app log (drawn last).
const LOGS_AN_ERROR: &[&str] = &["preferences-keymap-not-saved"];

fn screens() -> Vec<(&'static str, Build)> {
    vec![
        ("start", |app, _, fx| {
            // Libraries the app has loaded, as the start screen counts them.
            mount_stock(app, fx);
            Ok(())
        }),
        ("schematic", |app, r, fx| {
            open_sample(app, r, fx);
            // Two real log entries about U1, so the Messages tab shows rows,
            // its count, the sheet in Document and Show (mockup row 86).
            let sheet = app.document_state.active_path.clone();
            let u1 = app.document_state.active_engine().and_then(|engine| {
                let doc = engine.document();
                doc.symbols
                    .iter()
                    .find(|s| s.reference == "U1")
                    .map(|s| s.uuid)
            });
            for line in [
                "Unconnected input pin TS on U1 (BQ24072)",
                "Unconnected output pin PGOOD on U1 (BQ24072)",
            ] {
                match (&sheet, u1) {
                    (Some(sheet), Some(u1)) => {
                        signex_app::diagnostics::log_part_warning(line, sheet, u1);
                    }
                    _ => signex_app::diagnostics::log_warning(line),
                }
            }
            let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
                PrefMsg::DraftTheme(app.ui_state.theme_id),
            )));
            Ok(())
        }),
        ("schematic-selected", |app, r, fx| {
            open_sample(app, r, fx);
            // Click U1 (88.9, 101.6 mm) so Properties shows the component.
            let _ = app.update(Message::CanvasEvent(CanvasEvent::Clicked {
                world_x: 88.9,
                world_y: 101.6,
            }));
            let _ = draw(r, app);
            Ok(())
        }),
        ("components", |app, r, fx| {
            open_sample(app, r, fx);
            mount_stock(app, fx);
            select_panel(app, PanelKind::Components);
            Ok(())
        }),
        ("pcb", |app, r, fx| {
            settle_support::settle(app, Message::File(FileMsg::Opened(Some(fx.pcb.clone()))));
            let _ = draw(r, app);
            // The canvas knows its size after the first draw; fit the board to it.
            app.interaction_state.pcb_canvas.fit_to_board();
            let _ = draw(r, app);
            Ok(())
        }),
        ("library", |app, _, fx| {
            mount_stock(app, fx);
            settle_support::settle(
                app,
                Message::Library(LibraryMessage::OpenLibraryBrowser(fx.stock.clone())),
            );
            // Collapse the side docks, as the mock does for the browser, so the
            // grid has the width the design assumes.
            let _ = app.update(Message::Dock(DockMessage::ToggleCollapse(
                PanelPosition::Left,
            )));
            let _ = app.update(Message::Dock(DockMessage::ToggleCollapse(
                PanelPosition::Right,
            )));
            // Select the first row so the preview pane shows.
            let (_, row) = app
                .library
                .all_components()
                .into_iter()
                .next()
                .ok_or("stock lists no component")?;
            let table = app
                .library
                .table_of_row(&fx.stock, row.row_id)
                .ok_or("no table for the row")?;
            // Settled: the selection starts the preview read and the
            // Properties summary read; a dropped task leaves both on
            // "Loading…" (#3006).
            settle_support::settle(
                app,
                Message::Library(LibraryMessage::BrowserSelectRow {
                    library_path: fx.stock.clone(),
                    table,
                    row_id: signex_library::RowId(row.row_id),
                }),
            );
            Ok(())
        }),
        ("component", |app, _, fx| {
            mount_stock(app, fx);
            let (_, row) = app
                .library
                .all_components()
                .into_iter()
                .next()
                .ok_or("stock lists no component")?;
            let table = app
                .library
                .table_of_row(&fx.stock, row.row_id)
                .ok_or("no table for the row")?;
            settle_support::settle(
                app,
                Message::Library(LibraryMessage::OpenComponentRow {
                    library_path: fx.stock.clone(),
                    table,
                    row_id: signex_library::RowId(row.row_id),
                }),
            );
            Ok(())
        }),
        ("footprint", |app, r, fx| {
            mount_stock(app, fx);
            settle_support::settle(
                app,
                Message::File(FileMsg::Opened(Some(fx.footprint.clone()))),
            );
            let _ = draw(r, app);
            Ok(())
        }),
        ("footprint-pad", |app, r, fx| {
            mount_stock(app, fx);
            settle_support::settle(
                app,
                Message::File(FileMsg::Opened(Some(fx.footprint.clone()))),
            );
            let _ = app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
                path: fx.footprint.clone(),
                msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SelectPad(Some(0))),
            }));
            let _ = draw(r, app);
            Ok(())
        }),
        ("footprint-pad-stack", |app, r, fx| {
            // A through-hole pad selected, so Properties shows its Pad Stack.
            let (path, pad) = fx.tht_footprint.clone()?;
            mount_stock(app, fx);
            settle_support::settle(app, Message::File(FileMsg::Opened(Some(path.clone()))));
            let _ = app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
                path,
                msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SelectPad(Some(pad))),
            }));
            let _ = draw(r, app);
            Ok(())
        }),
        ("footprint-snap-grid", |app, r, fx| {
            // Nothing selected, Properties on its Snap & Grid page.
            mount_stock(app, fx);
            settle_support::settle(
                app,
                Message::File(FileMsg::Opened(Some(fx.footprint.clone()))),
            );
            let _ = app.update(Message::Dock(DockMessage::Panel(
                PanelMsg::FpEditorSetPropsPage(FootprintPropsPage::SnapGrid),
            )));
            let _ = draw(r, app);
            Ok(())
        }),
        ("footprint-snap-grid-guide-menu", |app, r, fx| {
            // The Guides header's + clicked: Vertical and Horizontal float
            // over a list of two guides that stays in place under them
            // (#2727, mockup row 236).
            mount_stock(app, fx);
            settle_support::settle(
                app,
                Message::File(FileMsg::Opened(Some(fx.footprint.clone()))),
            );
            let _ = app.update(Message::Dock(DockMessage::Panel(
                PanelMsg::FpEditorSetPropsPage(FootprintPropsPage::SnapGrid),
            )));
            for add in [
                PanelMsg::FpEditorGuideAddVertical,
                PanelMsg::FpEditorGuideAddHorizontal,
            ] {
                let _ = app.update(Message::Dock(DockMessage::Panel(add)));
            }
            // Snap Options folded, so the Guides header, its + and the menu
            // are in view without scrolling the panel.
            let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::ToggleSection(
                "fp_snap_options".to_string(),
            ))));
            let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::FpEditorGuide(
                FpGuideMsg::MenuToggled,
            ))));
            let _ = draw(r, app);
            Ok(())
        }),
        ("symbol", |app, r, fx| {
            mount_stock(app, fx);
            settle_support::settle(app, Message::File(FileMsg::Opened(Some(fx.symbol.clone()))));
            let _ = draw(r, app);
            Ok(())
        }),
        ("preferences", |app, _, _| {
            let _ = app.update(Message::Preferences(PreferencesMsg::Open));
            let _ = app.update(Message::Preferences(PreferencesMsg::Nav(
                PrefNav::Appearance,
            )));
            Ok(())
        }),
        ("preferences-keymap-not-saved", |app, _, _| {
            // An unsaved edit whose save found the file changed on disk: the
            // banner with its reason and Reload from disk (#3325). The write's
            // result is handed in as its task would; nothing is written.
            let _ = app.update(Message::Preferences(PreferencesMsg::Open));
            let _ = app.update(Message::Preferences(PreferencesMsg::Nav(PrefNav::Keyboard)));
            let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
                PrefMsg::KeymapCreateCustomProfile,
            )));
            let written = KeymapDraftWritten {
                base: app.ui_state.keymap_profiles.clone(),
                set: app.ui_state.preferences_keymap_editor.profile_set().clone(),
                backup: None,
                outcome: Err(KeymapDraftNotWritten::ChangedOnDisk),
            };
            let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
                PrefMsg::KeymapDraftWritten(Box::new(written)),
            )));
            Ok(())
        }),
        ("annotate", |app, r, fx| {
            open_sample(app, r, fx);
            settle_support::settle(app, Message::Annotate(AnnotateMsg::OpenDialog));
            Ok(())
        }),
        ("palette", |app, r, fx| {
            open_sample(app, r, fx);
            let _ = app.update(Message::CommandPalette(CommandPaletteMsg::Open));
            Ok(())
        }),
        ("m23-clash", |app, r, fx| {
            // Mockup row 23: the sheet renamed to another open sheet's name
            // in its folder, so the field (stem "power", suffix ".snxsch")
            // says the name is taken and Rename is withheld.
            let power = new_sheet(fx, "power.snxsch")?;
            open_sample(app, r, fx);
            settle_support::settle(app, Message::File(FileMsg::Opened(Some(power.clone()))));
            if !app.document_state.tabs.iter().any(|tab| tab.path == power) {
                return Err("power.snxsch did not open as a tab".into());
            }
            // Back to the sample sheet, so the canvas behind the dialog is it.
            settle_support::settle(
                app,
                Message::File(FileMsg::Opened(Some(fx.sample.with_extension("snxsch")))),
            );
            let _ = draw(r, app);
            let key = tree_key(app, "linear-regulator.snxsch")?;
            tree_action(app, ProjectTreeAction::OpenRenameDialog(key));
            if app.ui_state.rename_dialog.is_none() {
                return Err("the Rename dialog did not open".into());
            }
            let _ = app.update(Message::Rename(RenameMsg::BufferChanged(
                "power.snxsch".into(),
            )));
            if app
                .ui_state
                .rename_dialog
                .as_ref()
                .is_none_or(|dialog| dialog.name_clash.is_none())
            {
                return Err("the Rename dialog does not say power.snxsch is taken".into());
            }
            let _ = draw(r, app);
            Ok(())
        }),
        ("m23-project", |app, r, fx| {
            // Mockup row 23: Rename Project. The sample's folder ("sample") is
            // not named after the project, so the folder-kept callout shows.
            open_sample(app, r, fx);
            let project = app
                .document_state
                .projects
                .first()
                .ok_or("the sample project did not open")?
                .id;
            tree_action(
                app,
                ProjectTreeAction::OpenProjectRenameDialog(vec![project.to_string()]),
            );
            if app.ui_state.rename_dialog.is_none() {
                return Err("the Rename Project dialog did not open".into());
            }
            let _ = draw(r, app);
            Ok(())
        }),
        ("m26-scanning", |app, r, fx| {
            // Mockup row 26: Enable Version Control on a user library, from
            // the Start screen's Libraries page, while its folder is read.
            // Only the library scope scans (DECISIONS 2026-11-26, row 26).
            mount_stock(app, fx);
            let library = new_library(fx.tmp.path(), "MyParts")?;
            app.library
                .open_library(library.clone())
                .map_err(|e| e.to_string())?;
            // The page reads each library's version control; "off" needs it.
            settle_support::settle(
                app,
                signex_app::start_screen::message(StartScreenMsg::PageSelected(
                    StartPage::Libraries,
                )),
            );
            // Not settled: the folder read stays pending, so the dialog says
            // it is reading.
            let _ = app.update(signex_app::start_screen::message(
                StartScreenMsg::LibraryVcsEnableClicked(library),
            ));
            if !app
                .ui_state
                .enable_version_control
                .as_ref()
                .is_some_and(|vc| vc.scanning)
            {
                return Err("Enable Version Control is not reading the folder".into());
            }
            let _ = draw(r, app);
            Ok(())
        }),
        ("m40-page-lower", |app, r, fx| {
            // Mockup row 40: Size, Orientation, Origin, Show Border with its
            // zones and Show Title Block.
            page_options(app, r, fx);
            let _ = draw(r, app);
            Ok(())
        }),
        ("m40-custom", |app, r, fx| {
            // Mockup row 40: Format = Custom, the paper as typed W / H.
            page_options(app, r, fx);
            let _ = app.update(Message::Dock(DockMessage::Panel(
                PanelMsg::SetPageFormatMode(PageFormatMode::Custom),
            )));
            if app.document_view.panel_ctx.page_format_mode != PageFormatMode::Custom {
                return Err("the sheet's Format is not Custom".into());
            }
            let _ = draw(r, app);
            Ok(())
        }),
        ("m199-notebook", |app, r, fx| {
            // Mockup row 199: the Design Notebook tab with the Outline's
            // "Attachments · 2" over its "Files in notebook/attachments/"
            // foot, and the +3V3 ripple timeline in the margin lane (grid
            // lines at the axis values, each reading's value by its point).
            measured_notebook(fx)?;
            settle_support::settle(app, Message::File(FileMsg::Opened(Some(fx.sample.clone()))));
            let project = app
                .document_state
                .projects
                .first()
                .ok_or("the sample project did not open")?
                .id;
            settle_support::settle(
                app,
                NotebookMsg::OpenRequested {
                    project: Some(project),
                }
                .into(),
            );
            if !app.ui_state.notebook_tabs.contains_key(&project) {
                return Err("the notebook tab did not open".into());
            }
            settle_support::settle(
                app,
                NotebookMsg::TimelineOpened {
                    project_id: project,
                    reference: signex_notebook::Reference::Net("+3V3".into()),
                }
                .into(),
            );
            // The side docks folded, so the tab has room for the lane.
            for side in [PanelPosition::Left, PanelPosition::Right] {
                let _ = app.update(Message::Dock(DockMessage::ToggleCollapse(side)));
            }
            let _ = draw(r, app);
            Ok(())
        }),
    ]
}

/// The ids a comma-separated selection picks from `known`; no selection or an
/// empty one picks them all. An id `known` lacks is an error naming it, so a
/// typo or a missing state cannot pass as captured (#3016).
fn select_ids(
    selection: Option<&str>,
    known: &[&'static str],
) -> Result<Vec<&'static str>, String> {
    let picked: Vec<&str> = selection
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .collect();
    let unknown: Vec<&str> = picked
        .iter()
        .copied()
        .filter(|id| !known.contains(id))
        .collect();
    if !unknown.is_empty() {
        return Err(format!("unknown capture id(s): {}", unknown.join(", ")));
    }
    Ok(known
        .iter()
        .copied()
        .filter(|id| picked.is_empty() || picked.contains(id))
        .collect())
}

#[test]
fn unknown_capture_id_fails_the_selection() {
    let known = ["start", "schematic", "pcb"];
    assert_eq!(select_ids(None, &known), Ok(known.to_vec()));
    assert_eq!(select_ids(Some(""), &known), Ok(known.to_vec()));
    assert_eq!(select_ids(Some("pcb"), &known), Ok(vec!["pcb"]));
    assert_eq!(
        select_ids(Some("pcb, start"), &known),
        Ok(vec!["start", "pcb"])
    );
    assert_eq!(
        select_ids(Some("pcb,shematic,m23-clash"), &known),
        Err("unknown capture id(s): shematic, m23-clash".to_string())
    );
}

#[test]
fn every_screen_id_is_unique() {
    let names: Vec<&str> = screens().into_iter().map(|(name, _)| name).collect();
    for (i, name) in names.iter().enumerate() {
        assert!(
            !names[..i].contains(name),
            "screen id {name} is listed twice"
        );
    }
}

/// The mockup audit's capture ids (#3016) are screens, so a selection of them
/// draws them instead of failing as unknown.
#[test]
fn the_mockup_audit_ids_are_screens() {
    let names: Vec<&str> = screens().into_iter().map(|(name, _)| name).collect();
    for id in [
        "m23-clash",
        "m23-project",
        "m26-scanning",
        "m40-page-lower",
        "m40-custom",
        "m199-notebook",
    ] {
        assert!(names.contains(&id), "{id} is no screen id");
    }
}

/// A misspelt id here would draw its screen in the first pass and leak its
/// error into every shot after it.
#[test]
fn every_error_logging_screen_is_a_screen() {
    let names: Vec<&str> = screens().into_iter().map(|(name, _)| name).collect();
    for name in LOGS_AN_ERROR {
        assert!(names.contains(name), "{name} is no screen id");
    }
}

/// The Pad Stack shot needs a through-hole pad in the stock library; without
/// one it would only print a SKIP line.
#[test]
fn stock_library_has_a_through_hole_footprint() {
    let (path, pad) = first_tht_footprint(&manifest("../../assets/stock-library/footprints"))
        .expect("a through-hole stock footprint");
    let text = std::fs::read_to_string(&path).expect("read footprint");
    let file = FootprintFile::from_toml_str(&text).expect("parse footprint");
    assert_eq!(file.footprints[0].pads[pad].kind, PadKind::Tht);
}

#[test]
#[ignore = "needs a GPU adapter; writes PNGs into $GRAPHITE_SHOTS_DIR"]
fn render_graphite_screens() {
    // Check the selection first, so a typo fails even with no GPU adapter.
    // `GRAPHITE_ONLY=a,b` picks screens, `GRAPHITE_THEMES=light,dark` themes.
    let known: Vec<&'static str> = screens().into_iter().map(|(name, _)| name).collect();
    let only = select_ids(std::env::var("GRAPHITE_ONLY").ok().as_deref(), &known)
        .unwrap_or_else(|why| panic!("GRAPHITE_ONLY: {why}"));
    let wanted = select_ids(
        std::env::var("GRAPHITE_THEMES").ok().as_deref(),
        &["light", "dark"],
    )
    .unwrap_or_else(|why| panic!("GRAPHITE_THEMES: {why}"));
    let Some(mut renderer) = gpu() else {
        eprintln!("no wgpu adapter: skipping Graphite screens");
        return;
    };
    // The in-app log is what the Messages panel lists.
    let _ = signex_app::diagnostics::init_logging();
    let dir = PathBuf::from(std::env::var("GRAPHITE_SHOTS_DIR").expect("GRAPHITE_SHOTS_DIR"));
    std::fs::create_dir_all(&dir).expect("out dir");
    // The in-app log is one per process: a screen that logs an error is drawn
    // after every other screen of both themes, so no other shot lists it.
    for logs_last in [false, true] {
        for (suffix, theme) in [
            ("light", ThemeId::GraphiteLight),
            ("dark", ThemeId::GraphiteDark),
        ] {
            if !wanted.contains(&suffix) {
                continue;
            }
            for (name, build) in screens() {
                if !only.contains(&name) || LOGS_AN_ERROR.contains(&name) != logs_last {
                    continue;
                }
                let fx = fixture();
                let mut app = fresh(theme);
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    build(&mut app, &mut renderer, &fx)?;
                    let _ = draw(&mut renderer, &app);
                    // A dialog that opens as its own window is drawn as that window.
                    let detached = app.ui_state.windows.iter().find_map(|(id, kind)| {
                        format!("{kind:?}")
                            .starts_with("DetachedModal")
                            .then_some(*id)
                    });
                    Ok::<_, String>(match detached {
                        Some(id) => {
                            let size = (1000, 720);
                            (draw_window(&mut renderer, &app, id, size), size)
                        }
                        None => (draw(&mut renderer, &app), (WIDTH, HEIGHT)),
                    })
                }));
                match result {
                    Ok(Ok((rgba, size))) => {
                        save_png(&rgba, &dir, &format!("{name}-{suffix}.png"), size)
                    }
                    Ok(Err(why)) => eprintln!("SKIP {name}-{suffix}: {why}"),
                    Err(_) => eprintln!("SKIP {name}-{suffix}: panicked"),
                }
            }
        }
    }
}
