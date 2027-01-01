//! The "font is missing" notices in the Messages panel (#510).
//!
//! The document keeps the name its author chose; these only tell the user
//! that the canvas and the exports draw the bundled default instead. Each
//! family is reported once per project, or per sheet in no project
//! (`DocumentViewState::missing_fonts`), with its count of texts and sheets
//! across the project (Caner, 2026-12-02, #3401 Q6; the count is
//! `app::font_notices`). Each notice offers Locate font files..., Replace
//! with another font... and Show texts (#3401, mockup row 205), which act on
//! the whole project; nothing in the files changes until the user picks one.

use std::path::Path;

use signex_engine::font_uses::texts_asking_for;
use signex_i18n::{ids, t};
use signex_types::font::BUNDLED_DEFAULT_FAMILY;
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::super::*;
use crate::fonts::document_report::{FontCountRequest, MissingFont};
use crate::panels::MissingFontAction;

/// The log target of the missing-font notices.
const FONTS_TARGET: &str = "signex::fonts";

/// The file name of `path`, as a Messages line names a sheet.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

impl Signex {
    /// Report the missing families of the schematic at `path`. A no-op until
    /// the installed-font scan has landed: with no catalog nothing can be
    /// called missing, and the scan's completion re-checks every document.
    /// A family new to the scope is said at once on a sheet in no project; in
    /// a project it waits for the project's count
    /// (`start_missing_font_counts`), so it is said once with its totals.
    pub(crate) fn report_missing_fonts(&mut self, path: &Path) {
        report_missing_fonts(self, path)
    }

    /// The scope a family is reported once in: the project of the sheet at
    /// `path` (a project opened again has a new id, so it reports again), or
    /// the sheet itself when it is in no project.
    pub(crate) fn font_scope(&self, path: &Path) -> String {
        font_scope(self, path)
    }

    /// Say that `missing` is drawn in the stand-in, with its counts; the row
    /// acts on the project of the sheet at `sheet`.
    pub(crate) fn log_missing_font(&self, sheet: &Path, missing: &MissingFont) {
        log_missing_font(self, sheet, missing)
    }

    /// A missing-font notice's action, on the project of the sheet at
    /// `document` (#3401).
    pub(crate) fn act_on_missing_font(
        &mut self,
        document: &Path,
        family: &str,
        action: &MissingFontAction,
    ) -> iced::Task<Message> {
        act_on_missing_font(self, document, family, action)
    }

    /// Bring the sheet at `document` to the front for a notice's action; a
    /// sheet no longer open is said so and refused.
    fn front_font_sheet(&mut self, document: &Path) -> bool {
        front_font_sheet(self, document)
    }

    /// Say that the sheet at `document` is not open, so its texts cannot be
    /// reached.
    pub(crate) fn log_font_sheet_not_open(&self, document: &Path) {
        log_font_sheet_not_open(self, document)
    }

    /// Show texts: select the texts that ask for `family` on the active
    /// sheet when it is in the notice's project and holds some, else on the
    /// sheet at `document`, its tab brought to the front first.
    pub(crate) fn show_font_texts(&mut self, document: &Path, family: &str) {
        show_font_texts(self, document, family)
    }

    pub(crate) fn log_no_font_texts(&self, document: &Path, family: &str) {
        log_no_font_texts(self, document, family)
    }

    /// The family the text `item` of the active sheet asks for when it is
    /// drawn in a stand-in (#3401), for the hover line; `None` for any other
    /// object, and before the installed-font scan has landed.
    pub(crate) fn substituted_family_of(&self, item: SelectedItem) -> Option<String> {
        substituted_family_of(self, item)
    }

    /// What the bold texts of every sheet of a project ask, read off the UI
    /// thread, landed: say the families with no bold face (#4435).
    pub(crate) fn report_project_unheld_bold(
        &mut self,
        sheet: &Path,
        asks: &std::collections::BTreeSet<crate::fonts::unheld_bold::BoldAsk>,
    ) {
        report_project_unheld_bold(self, sheet, asks)
    }

    pub(crate) fn report_missing_fonts_for_active_document(&mut self) {
        report_missing_fonts_for_active_document(self)
    }

    /// Forget what was reported for the sheet at `path` when it is in no
    /// project, so opening it again reports again. A project's notices stand
    /// while it is open; opened again it is a new scope.
    pub(crate) fn forget_missing_font_reports(&mut self, path: &Path) {
        forget_missing_font_reports(self, path)
    }

    /// The scan finished: text that names an installed family now draws
    /// with it, and every open document is checked for the ones that are not.
    pub(crate) fn handle_installed_fonts_scanned(&mut self) {
        handle_installed_fonts_scanned(self)
    }
}

fn report_missing_fonts(app: &mut Signex, path: &Path) {
    let Some(catalog) = crate::fonts::catalog::installed() else {
        return;
    };
    let scope = app.font_scope(path);
    let project = app.document_state.document_project(path);
    let in_project = project.is_some();
    // A project font still loading may hold the bold: its landing checks
    // again (#4435).
    let faces_known = !project.is_some_and(|p| app.document_state.project_fonts_pending(p));
    let Some(engine) = app.document_state.engines.get(path) else {
        return;
    };
    let unheld = if faces_known {
        (app.document_view.missing_fonts).claim_unheld_bold(
            &scope,
            engine.document(),
            crate::fonts::measure::held_bold_weight,
        )
    } else {
        Vec::new()
    };
    for family in &unheld {
        log_unheld_bold(
            app,
            family,
            bold_advice(&family.family, in_project, catalog),
        );
    }
    // The project's other sheets are asked off the UI thread (#4435).
    if in_project && faces_known {
        (app.document_view.missing_fonts).queue_bold_scan(&scope, path);
    }
    let families = (app.document_view.missing_fonts).claim(&scope, engine.document(), catalog);
    if families.is_empty() {
        return;
    }
    if in_project {
        let request = FontCountRequest {
            sheet: path.to_path_buf(),
            families,
        };
        app.document_view.missing_fonts.queue(request);
        return;
    }
    for missing in &families {
        app.log_missing_font(path, missing);
    }
}

/// Say once that `unheld`'s bold text draws in a lighter weight of its own
/// family (#4403 review), with `advice` ([`bold_advice`]).
fn log_unheld_bold(
    app: &Signex,
    unheld: &crate::fonts::unheld_bold::UnheldBold,
    advice: &'static str,
) {
    let message = unheld_bold_line(&app.ui_state.i18n, unheld, advice);
    crate::diagnostics::log_worded_warning(message);
}

/// Where the missing face of `family` can come from, as the line's
/// `$project` word: "yes" for the project's fonts; "bundled" for a built-in
/// family, which a project font may not take (#4435); else "no", install it
/// on the machine. A sheet in no project has no project fonts, and a family
/// the machine has is refused as a project font too.
fn bold_advice(
    family: &str,
    in_project: bool,
    catalog: &crate::fonts::catalog::FontCatalog,
) -> &'static str {
    if crate::fonts::catalog::is_bundled(family) {
        "bundled"
    } else if in_project && !catalog.has(family) {
        "yes"
    } else {
        "no"
    }
}

/// The Messages line for `unheld`.
fn unheld_bold_line(
    i18n: &signex_i18n::I18n,
    unheld: &crate::fonts::unheld_bold::UnheldBold,
    advice: &'static str,
) -> String {
    t!(
        i18n,
        ids::PROJECT_FONTS_NO_BOLD_FACE,
        "family" => unheld.family.as_str(),
        "weight" => u32::from(unheld.weight),
        "italic" => if unheld.italic { "yes" } else { "no" },
        "project" => advice
    )
    .into_string()
}

/// Say each family with no bold face that the bold texts in `asks` draw in,
/// gathered from every sheet of the project of the sheet at `sheet`, unless
/// already said in the project (#4435). Nothing when the project has closed
/// since.
fn report_project_unheld_bold(
    app: &mut Signex,
    sheet: &Path,
    asks: &std::collections::BTreeSet<crate::fonts::unheld_bold::BoldAsk>,
) {
    let Some(catalog) = crate::fonts::catalog::installed() else {
        return;
    };
    let Some(project) = app.document_state.document_project(sheet) else {
        return;
    };
    let pending = app.document_state.project_fonts_pending(project);
    let scope = app.font_scope(sheet);
    // A scan that landed while a changed list is read again waits for that
    // read; the project is scanned again after it (#4546).
    if pending {
        (app.document_view.missing_fonts).rescan_bold(&scope);
        return;
    }
    let unheld = (app.document_view.missing_fonts).claim_unheld_bold_of(
        &scope,
        asks,
        crate::fonts::measure::held_bold_weight,
    );
    for family in &unheld {
        log_unheld_bold(app, family, bold_advice(&family.family, true, catalog));
    }
}

fn font_scope(app: &Signex, path: &Path) -> String {
    match app.document_state.document_project(path) {
        Some(project) => project.id.to_string(),
        None => format!("sheet:{}", path.display()),
    }
}

fn log_missing_font(app: &Signex, sheet: &Path, missing: &MissingFont) {
    let message = t!(
        &app.ui_state.i18n,
        ids::PROJECT_FONTS_MISSING_NOTICE,
        "family" => missing.family.as_str(),
        "standin" => BUNDLED_DEFAULT_FAMILY,
        "texts" => missing.item_count,
        "sheets" => missing.sheet_count
    );
    let link = crate::diagnostics::MessageLink::MissingFont {
        document: sheet.to_path_buf(),
        family: missing.family.clone(),
    };
    crate::diagnostics::log_warning_with_link(FONTS_TARGET, message.into_string(), link);
}

fn act_on_missing_font(
    app: &mut Signex,
    document: &Path,
    family: &str,
    action: &MissingFontAction,
) -> iced::Task<Message> {
    match action {
        MissingFontAction::Locate => app.pick_project_font_for(Some(document)),
        MissingFontAction::Replace { with } => app.replace_missing_font(document, family, with),
        MissingFontAction::ShowTexts => {
            app.show_font_texts(document, family);
            iced::Task::none()
        }
    }
}

fn front_font_sheet(app: &mut Signex, document: &Path) -> bool {
    if app.activate_tab_for_path(document) {
        return true;
    }
    app.log_font_sheet_not_open(document);
    false
}

fn log_font_sheet_not_open(app: &Signex, document: &Path) {
    let line = t!(
        &app.ui_state.i18n,
        ids::PROJECT_FONTS_SHEET_NOT_OPEN,
        "document" => file_name(document)
    );
    crate::diagnostics::log_warning(line.into_string());
}

fn show_font_texts(app: &mut Signex, document: &Path, family: &str) {
    let scope = app.font_scope(document);
    let on_active = (app.document_state.active_path.as_deref()).is_some_and(|active| {
        app.font_scope(active) == scope
            && (app.document_state.engines.get(active))
                .is_some_and(|engine| !texts_asking_for(engine.document(), family).is_empty())
    });
    if !on_active && !app.front_font_sheet(document) {
        return;
    }
    let items: Vec<SelectedItem> = app
        .document_state
        .active_engine()
        .map(|engine| {
            // A part with several body texts is selected once.
            let mut items = Vec::new();
            for text in texts_asking_for(engine.document(), family) {
                if !items.contains(&text.item) {
                    items.push(text.item);
                }
            }
            items
        })
        .unwrap_or_default();
    if items.is_empty() {
        app.log_no_font_texts(document, family);
        return;
    }
    app.replace_selection(items);
}

fn log_no_font_texts(app: &Signex, document: &Path, family: &str) {
    let line = t!(
        &app.ui_state.i18n,
        ids::PROJECT_FONTS_NO_TEXTS,
        "document" => file_name(document),
        "family" => family.to_string()
    );
    crate::diagnostics::log_info(line.into_string());
}

fn substituted_family_of(app: &Signex, item: SelectedItem) -> Option<String> {
    if !matches!(
        item.kind,
        SelectedKind::Label
            | SelectedKind::TextNote
            | SelectedKind::Symbol
            | SelectedKind::SymbolRefField
            | SelectedKind::SymbolValField
            | SelectedKind::SymbolParamField
            | SelectedKind::ChildSheet
    ) {
        return None;
    }
    let catalog = crate::fonts::catalog::installed()?;
    let sheet = app.document_state.active_engine()?.document();
    let project = crate::fonts::project_fonts::current();
    crate::fonts::document_report::substituted_texts(sheet, catalog, &project)
        .into_iter()
        .find(|text| text.item == item)
        .map(|text| text.family.to_string())
}

fn report_missing_fonts_for_active_document(app: &mut Signex) {
    // The sheet the edit acted on: an agent's target sheet (#4435).
    if let Some(path) = app.document_state.edit_path().map(Path::to_path_buf) {
        app.report_missing_fonts(&path);
    }
}

fn forget_missing_font_reports(app: &mut Signex, path: &Path) {
    if app.document_state.document_project(path).is_some() {
        return;
    }
    let scope = app.font_scope(path);
    app.document_view.missing_fonts.forget(&scope);
}

fn handle_installed_fonts_scanned(app: &mut Signex) {
    // Every window's slot: an undocked window holds flags and hit boxes
    // sized for the bundled font until its cache is dropped.
    for slot in app.interaction_state.all_schematic_canvases_mut() {
        slot.clear_content_cache();
    }
    // A face file added to a family it already had (a bold) changes what
    // the stored widths were measured from (#4435).
    app.document_state.forget_text_widths();
    let paths: Vec<_> = app.document_state.engines.keys().cloned().collect();
    for path in paths {
        app.report_missing_fonts(&path);
    }
}

#[cfg(test)]
#[path = "missing_font_actions_tests.rs"]
mod action_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// #4403 review: the line names the face that is missing (bold, or bold
    /// italic over an upright bold), and tells a sheet in no project to
    /// install it rather than add it to project fonts.
    #[test]
    fn the_no_bold_face_line_names_the_face_and_where_it_goes() {
        let i18n = signex_i18n::I18n::en_us();
        let unheld = |italic| crate::fonts::unheld_bold::UnheldBold {
            family: "Roboto".into(),
            weight: 400,
            italic,
        };
        let line = unheld_bold_line(&i18n, &unheld(false), "yes");
        assert!(line.contains("has no bold face"), "{line}");
        assert!(line.contains("project's fonts"), "{line}");
        let line = unheld_bold_line(&i18n, &unheld(true), "no");
        assert!(line.contains("has no bold italic face"), "{line}");
        assert!(line.contains("Install that face"), "{line}");
        assert!(!line.contains("project"), "{line}");
    }

    /// #4435: a project font may not take a bundled family's name, nor one
    /// the machine has, so the line tells neither to add the face to the
    /// project's fonts.
    #[test]
    fn a_bundled_family_is_not_told_to_add_a_project_font() {
        let catalog = crate::fonts::catalog::FontCatalog::from_families(["Fira Mono"]);
        assert_eq!(bold_advice("JetBrains Mono", true, &catalog), "bundled");
        assert_eq!(bold_advice("Fira Mono", true, &catalog), "no");
        assert_eq!(bold_advice("Project Slab", true, &catalog), "yes");
        assert_eq!(bold_advice("Project Slab", false, &catalog), "no");

        let i18n = signex_i18n::I18n::en_us();
        let unheld = crate::fonts::unheld_bold::UnheldBold {
            family: "JetBrains Mono".into(),
            weight: 500,
            italic: false,
        };
        let line = unheld_bold_line(&i18n, &unheld, "bundled");
        assert!(line.contains("has no bold face"), "{line}");
        assert!(line.contains("built in"), "{line}");
        assert!(!line.contains("project"), "{line}");
    }

    #[test]
    fn font_scan_clears_every_window_canvas_cache() {
        let (mut app, _task) = Signex::new();
        let window = iced::window::Id::unique();
        app.interaction_state
            .canvases
            .insert(window, crate::canvas::CanvasSlot::new());
        let main = app.interaction_state.canvas.content_cache_clears;
        let undocked = app.interaction_state.canvases[&window].content_cache_clears;

        app.handle_installed_fonts_scanned();

        assert!(app.interaction_state.canvas.content_cache_clears > main);
        assert!(app.interaction_state.canvases[&window].content_cache_clears > undocked);
    }

    /// #4435: a bold file added to a project font draws its bold texts in
    /// it, so the widths measured in the lighter weight are measured again.
    #[test]
    fn font_scan_measures_every_open_sheets_texts_again() {
        use signex_types::schematic::{SchematicSheet, TextField};
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, _task) = Signex::new();
        let path = dir.path().join("main.snxsch");
        crate::app::handlers::editing_commands::net_color_driver::add_sheet_with(
            &mut app,
            &path,
            SchematicSheet::default(),
        );
        let widths = app.document_state.engines[&path]
            .document()
            .text_widths
            .clone();
        let face = (Some("Roboto"), signex_types::font::FaceStyle::default());
        let key = (uuid::Uuid::from_u128(7), TextField::Label);
        widths.width_mm(key, "SDA", face, 1.27, || (3.0, true));
        assert_eq!(widths.len(), 1, "measured");

        app.handle_installed_fonts_scanned();

        assert!(widths.is_empty(), "forgotten");
        assert_eq!(widths.width_mm(key, "SDA", face, 1.27, || (4.0, true)), 4.0);
    }
}
