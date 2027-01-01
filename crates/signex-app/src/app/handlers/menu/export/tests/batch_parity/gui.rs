//! The GUI side of the parity tests: a fixture project open in a `Signex` as
//! its tabs would hold it, and each export driven through the handlers the
//! menus finish in.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_output::{Exporter, NetlistExporter, NetlistFormat, NetlistOptions};
use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::project::parse_project_bytes;
use signex_types::theme::ThemeId;

use super::{DAY, Fixture};
use crate::app::handlers::menu::export::tests::exit_fixtures::fixture_noon;
use crate::app::handlers::menu::export::tests::open_with;
use crate::app::handlers::menu::export::{build_export_scope_for_source, settle};
use crate::app::state::{LoadedProject, PdfExportRequest};
use crate::app::{Message, PrintPreviewMsg, Signex};
use crate::io_ports::Clock;
use crate::library::mount::prepare_mount_without_history;

/// `fixture` loaded and active with every sheet open, its root in view.
///
/// What the GUI keeps in preferences and state is set to what the CLI fixes,
/// so the run compares the shared export code and not two settings: the clock
/// (local noon on [`DAY`], read by every export handler), the default theme's
/// palette, and "Cross out not-fitted parts" on (the writer's default). The
/// libraries the project declares are mounted, as the project's open mounts
/// them, with the library clock at [`library_noon`], and the library names
/// come from the app's own drift pass (#3639). A project that declares none
/// has none open, so its price, lifecycle and library-name BOM columns are
/// blank, as in the CLI.
pub(super) fn open(fixture: Fixture) -> Signex {
    open_at(fixture, Path::new(Fixture::DIR))
}

/// The library clock: the instant the CLI's clock reads (noon UTC on
/// [`DAY`]), so price ages agree in every time zone (#3723). The printed date
/// and time stay on local noon: the GUI prints local time, the CLI UTC.
pub(super) fn library_noon() -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::from_timestamp(super::cli::noon(), 0).expect("noon is one instant")
}

/// [`open`] with the project held in `dir`, which is a real folder when the
/// test runs a job (the run writes there).
pub(super) fn open_at(fixture: Fixture, dir: &Path) -> Signex {
    let (mut app, _task) = Signex::new();
    let noon = fixture_noon(DAY);
    app.document_state.times.now = Some(noon);
    app.ui_state.io.clock = Clock::Fixed(noon);
    app.library.clock = library_noon();
    app.ui_state.theme_id = ThemeId::DEFAULT;
    app.document_state.settings.cross_out_not_fitted = true;

    let files = fixture.files();
    let path = dir.join(format!("{}.snxprj", fixture.name()));
    let (_, bytes) = files
        .iter()
        .find(|(name, _)| name.ends_with(".snxprj"))
        .expect("the fixture has a project file");
    let data = parse_project_bytes(&path, bytes, |name| files.iter().any(|(f, _)| *f == name))
        .expect("the fixture project parses");
    let dir = dir.to_path_buf();
    let root = dir.join(data.schematic_root.as_deref().expect("a root sheet"));
    let declared: Vec<PathBuf> = (data.libraries.iter())
        .map(|entry| data.resolve_library_path(entry))
        .collect();
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path,
        data,
        pending_libraries: HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    for (name, bytes) in files.iter().filter(|(name, _)| name.ends_with(".snxsch")) {
        let text = std::str::from_utf8(bytes).expect("a sheet is UTF-8");
        let sheet = SnxSchematic::parse(text)
            .expect("the fixture sheet parses")
            .sheet;
        open_with(&mut app.document_state, &dir.join(name), sheet);
    }
    open_declared_board(&mut app, &files, &dir);
    app.document_state.active_path = Some(root);
    mount_declared_libraries(&mut app, fixture, &dir, &declared);
    list_project_frames(&mut app, &files, &dir);
    app
}

/// The frame templates in the project's `templates/frames`, landed as the
/// app's listing of the project folder lands them (#3665), so Run ERC and
/// the canvas draw the sheets on them as the CLI's port reads them.
fn list_project_frames(app: &mut Signex, files: &[(&str, &[u8])], dir: &Path) {
    use crate::app::sheet_templates::{FrameListing, FrameRoot, TemplateOrigin, UserTemplate};
    let templates: Vec<UserTemplate> = (files.iter())
        .filter_map(|(name, bytes)| {
            let stem = name.strip_prefix("templates/frames/")?;
            let stem = stem.strip_suffix(".snxsht")?;
            let template = signex_output::template::template_from_bytes(bytes.to_vec(), stem)
                .expect("the fixture's frame template reads");
            Some(UserTemplate {
                origin: TemplateOrigin::Project,
                file: dir.join(name),
                template,
            })
        })
        .collect();
    if templates.is_empty() {
        return;
    }
    let root = FrameRoot {
        origin: TemplateOrigin::Project,
        dir: dir.to_path_buf(),
    };
    let listed = &mut app.ui_state.sheet_templates;
    let generation = listed.begin_listing(vec![root]);
    let listing = FrameListing {
        templates,
        problems: Vec::new(),
    };
    assert!(listed.take_listing(generation, &listing).is_some());
}

/// The board tab of a fixture that has a `.snxpcb`, opened as File > Open
/// opens it: a job's board outputs, its DRC and the BOM's board exclusions
/// all read the open board, and refuse a project whose board is not open.
fn open_declared_board(app: &mut Signex, files: &[(&str, &[u8])], dir: &Path) {
    for (name, bytes) in files.iter().filter(|(name, _)| name.ends_with(".snxpcb")) {
        let text = std::str::from_utf8(bytes).expect("a board is UTF-8");
        let board = SnxPcb::parse(text).expect("the fixture board parses").board;
        app.open_pcb_tab(dir.join(name), (*name).to_string(), board);
    }
}

/// Mount each library the project declares, read-only and from the fixture's
/// folder on disk, then run the drift pass the app runs after a mount: it
/// names each placed library symbol `Library/Symbol` for the BOM's LibRef
/// column.
fn mount_declared_libraries(app: &mut Signex, fixture: Fixture, dir: &Path, declared: &[PathBuf]) {
    for path in declared {
        let inside = path.strip_prefix(dir).expect("a project-local library");
        let prepared = prepare_mount_without_history(&fixture.disk_dir().join(inside))
            .expect("the fixture library opens");
        app.library
            .mount_prepared(prepared)
            .expect("the fixture library mounts");
    }
    if declared.is_empty() {
        return;
    }
    app.library.drift.check_pending = true;
    let job = app.take_drift_job().expect("a library is mounted");
    let _ = app.handle_library_drift_checked(job.run());
}

/// The BOM the dialog writes to `bom.<extension>` with `variant` picked
/// (`None` is Base): the dialog's own default options, finished by
/// `handle_export_bom_finished`, which takes the format from the extension.
pub(super) fn bom(app: &mut Signex, variant: Option<&str>, extension: &str) -> Vec<u8> {
    let _ = app.handle_bom_preview_open();
    app.handle_bom_preview_set_variant(variant.map(str::to_string));
    let preview = app
        .document_view
        .bom_preview
        .as_ref()
        .expect("the BOM dialog is open");
    let (source, options) = (preview.source.clone(), preview.options.clone());
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join(format!("bom.{extension}"));
    let task = app.handle_export_bom_finished(
        source,
        options,
        Ok(crate::io_ports::SavePick::for_test(out.clone())),
    );
    settle(app, task);
    std::fs::read(&out).expect("the BOM was written")
}

/// The PDF Export PDF writes with `variant` picked: the dialog opened, the
/// variant chosen, and the request the Export button builds, finished by
/// `handle_export_pdf_finished`.
pub(super) fn pdf(app: &mut Signex, variant: Option<&str>) -> Vec<u8> {
    let task = app.update(Message::PrintPreview(PrintPreviewMsg::Requested));
    settle(app, task);
    let task = app.update(Message::PrintPreview(PrintPreviewMsg::SetVariant(
        variant.map(str::to_string),
    )));
    settle(app, task);
    let preview = app
        .document_view
        .preview
        .as_ref()
        .expect("the Export PDF dialog is open");
    // The two lines `handle_print_preview_export` runs before it opens the
    // save dialog: the picker's quality becomes the DPI.
    let mut options = preview.output_options();
    options.dpi = preview.quality.export_dpi();
    let request = Box::new(PdfExportRequest {
        source: preview.source.clone(),
        options,
        files: preview.selected_files.clone(),
        descended_placement: None,
        listed: None,
    });
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out.pdf");
    let task = app.handle_export_pdf_finished(
        request,
        Ok(crate::io_ports::SavePick::for_test(out.clone())),
    );
    settle(app, task);
    std::fs::read(&out).expect("the PDF was written")
}

/// The `.net` file Export Netlist writes, through `handle_export_netlist_finished`.
pub(super) fn netlist_net(app: &mut Signex) -> Vec<u8> {
    let source = app
        .document_state
        .active_path
        .clone()
        .expect("a sheet is in view");
    let dir = tempfile::tempdir().expect("a temp dir");
    let out = dir.path().join("out.net");
    let task = app.handle_export_netlist_finished(
        source,
        Ok(crate::io_ports::SavePick::for_test(out.clone())),
    );
    settle(app, task);
    std::fs::read(&out).expect("the netlist was written")
}

/// The listing format. The GUI writes only `.net`, so there is no handler to
/// finish in: this is the handler's own scope (clock read, the same
/// templates, the same refusals) given to the writer with the listing format.
pub(super) fn netlist_listing(app: &mut Signex) -> Vec<u8> {
    let source = app
        .document_state
        .active_path
        .clone()
        .expect("a sheet is in view");
    app.read_clock();
    let templates = app.ui_state.sheet_templates.set().clone();
    let (ctx, issues) = build_export_scope_for_source(&app.document_state, &source, &templates)
        .expect("the netlist scope");
    assert!(
        issues.shared_reference_refusal(&ctx).is_none() && !issues.netlist_is_incomplete(),
        "the fixture's netlist is whole, so the GUI would write it"
    );
    let options = NetlistOptions {
        format: NetlistFormat::Listing,
        ..NetlistOptions::default()
    };
    NetlistExporter
        .export(&ctx, &options)
        .expect("the listing exports")
        .bytes
}
