//! Export / print-preview menu handlers (PDF, netlist, BOM, print).

use std::path::PathBuf;

// Print the dialog's variant, never the project's active one (#2430).
use signex_output::context::apply_printed_variant;
use signex_output::{ExportContext, ProjectMetadata, SheetSnapshot};
use signex_types::schematic::InstancePath;

use crate::app::Signex;
use crate::app::sheet_templates::TemplateSet;
use crate::app::state::UnreadableCause;

mod bom;
mod class_styles;
pub(crate) mod command_file;
#[cfg(test)]
mod current_page_tests;
mod erc_report;
#[cfg(test)]
mod filter_names_tests;
pub(crate) mod folder_files;
pub(crate) mod job_outputs;
mod loose_bom;
mod omitted;
pub(crate) mod page_list;
mod page_setup;
pub(crate) mod pdf_command;
mod pdf_netlist;
pub(crate) mod pdf_operands;
pub(crate) mod placements;
mod print_preview;
mod raster_job;
mod sheet_numbers;
pub(crate) mod write;
#[cfg(test)]
pub(crate) use write::settle;
#[cfg(test)]
mod source_tests;
#[cfg(test)]
pub(crate) mod tests;

/// Assemble the export context, discarding the stitch issues — for the
/// callers that render an *intermediate* artifact rather than a deliverable
/// (the BOM dialog, every print-preview rerasterize).
///
/// Deliberately silent. Round 3 logged each issue here, and
/// `rerasterize_print_preview` calls this on every settings toggle *and* on
/// every keystroke in the specific-page input; the Messages panel keeps only
/// `MAX_DIAGNOSTIC_ENTRIES` (200) with no dedupe, so those copies evicted the
/// user's ERC results and then the very stitch warnings this path delivers.
/// Surfacing belongs to the user actions — see [`log_stitch_issues`].
#[cfg(test)]
fn build_export_context(
    document_state: &crate::app::state::DocumentState,
) -> Option<ExportContext> {
    build_export_scope(document_state).map(|(ctx, _issues)| ctx)
}

/// The BOM's context: like [`build_export_context`] but carrying the project
/// hierarchy (`netlist_sheets` + placement counts), so a BOM counts every part
/// on every child sheet once per placement (#730). A loose document keeps the
/// exported page scope (every unowned open tab), like the PDF: the hierarchy
/// is dropped so the BOM does not narrow to the active sheet's subtree.
#[cfg(test)]
fn build_bom_export_context(
    document_state: &crate::app::state::DocumentState,
) -> Option<ExportContext> {
    build_bom_export_scope(document_state).map(|(ctx, _issues)| ctx)
}

/// The BOM's scope for the active document, for the tests; the app builds it
/// from an explicit source with [`build_bom_export_scope_for_source`].
#[cfg(test)]
fn build_bom_export_scope(
    document_state: &crate::app::state::DocumentState,
) -> Option<(ExportContext, ExportIssues)> {
    build_bom_export_scope_for_source(document_state, document_state.active_path.as_deref()?)
}

/// The BOM's scope, shared by the preview and the written file so the user
/// sees what gets exported: [`build_export_scope`] plus the loose-document
/// rule (drop the hierarchy, keep every unowned open tab), for an explicit
/// source document (#852): the BOM completion path, where the dialog may have
/// outlived the originating tab.
pub(crate) fn build_bom_export_scope_for_source(
    document_state: &crate::app::state::DocumentState,
    source: &std::path::Path,
) -> Option<(ExportContext, ExportIssues)> {
    if document_state.document_project(source).is_none() {
        // Walk from the loose hierarchy's tops, not the focused tab, so the
        // count does not depend on focus (#1139).
        let (mut ctx, issues) = loose_bom::loose_bom_scope(document_state, source)?;
        ctx.netlist_sheets.clear();
        ctx.netlist_placements.clear();
        return Some((ctx, issues));
    }
    // A BOM prints no frame: the cross-reference zones are not read.
    build_export_scope_for_source(document_state, source, &TemplateSet::default())
}

/// Everything that went wrong while deriving the export's netlist: the
/// domain builder's `signex_output::context::ContextIssues` with the reader
/// causes and the live occurrences only the app keeps.
#[derive(Default)]
pub(crate) struct ExportIssues {
    /// What the stitcher reported in-band.
    pub(crate) stitch: Vec<signex_net::StitchIssue>,
    /// Declared pages with no file at their path at all. A page that does not
    /// exist is also dropped from the exported page set, so the PDF comes out
    /// short a page.
    ///
    /// A page that exists and was read but that nothing hierarchically
    /// references is *not* a shortfall of its own (#430): `project_roots`
    /// names it as an entry point in its own right, so the stitcher's
    /// multi-root traversal walks it as an independent top-level page and a
    /// flat multi-page project's second, third, … page contributes instead of
    /// vanishing.
    pub(crate) missing_pages: Vec<PathBuf>,
    /// Sheets that exist but could not be read: `(path, why)`.
    pub(crate) unreadable: Vec<(PathBuf, String)>,
    /// The reader's cause for each `unreadable` path (mockup row 28).
    pub(crate) unreadable_causes: std::collections::HashMap<PathBuf, UnreadableCause>,
    /// The project's sheet numbering (#1081), not an issue list: its own
    /// problems never stop an export and are not in [`Self::messages`]; the
    /// PDF and print-preview paths log them. `None` for a loose document.
    pub(crate) sheet_numbering: Option<sheet_numbers::ScopeNumbering>,
    /// The placements the stitcher walked (#1133), to vet a remembered one.
    pub(crate) live: placements::LiveOccurrences,
    /// The project has channels and its saved naming cannot be read: this
    /// scope's channel names are not the project's, so nothing is output.
    pub(crate) channel_naming_unreadable: bool,
}

impl ExportIssues {
    /// The scope issues as [`build_scope`] got them from the domain builder,
    /// with the app's reader causes and the walk as live occurrences.
    fn from_context(
        issues: signex_output::context::ContextIssues,
        unreadable_causes: std::collections::HashMap<PathBuf, UnreadableCause>,
    ) -> Self {
        let walk = issues.walk;
        Self {
            stitch: issues.stitch,
            missing_pages: issues.missing_pages,
            unreadable: issues.unreadable,
            unreadable_causes,
            sheet_numbering: issues.sheet_numbering,
            live: placements::LiveOccurrences::new(walk.occurrences, walk.keying, walk.channels),
            channel_naming_unreadable: issues.channel_naming_unreadable,
        }
    }

    /// Whether the derived netlist is missing connectivity rather than merely
    /// oddly named ([`signex_output::context::netlist_is_incomplete`]).
    pub(crate) fn netlist_is_incomplete(&self) -> bool {
        signex_output::context::netlist_is_incomplete(
            &self.stitch,
            &self.missing_pages,
            &self.unreadable,
        )
    }

    /// The refusal text when one child file is placed more than once and its
    /// parts keep one shared designator
    /// ([`signex_output::context::shared_reference_refusal`]).
    pub(crate) fn shared_reference_refusal(&self, ctx: &ExportContext) -> Option<String> {
        signex_output::context::shared_reference_refusal(&self.stitch, ctx)
    }

    /// One user-facing line per problem, in a stable order.
    pub(crate) fn messages(&self) -> Vec<String> {
        signex_output::context::issue_messages(&self.stitch, &self.unreadable, &self.missing_pages)
    }
}

/// The warning telling the user which characters none of the bundled PDF
/// fonts cover (the page shows an empty box for each); `None` when all are
/// covered. It travels with the export's write outcome and reaches the
/// Messages panel once the file is written.
pub(crate) fn uncovered_chars_warning(chars: &[char]) -> Option<String> {
    if chars.is_empty() {
        return None;
    }
    let listed: String = chars.iter().take(20).collect();
    let more = if chars.len() > 20 { "..." } else { "" };
    Some(format!(
        "PDF export: {} character(s) have no glyph in the bundled fonts and were drawn as empty boxes: {listed}{more}",
        chars.len()
    ))
}

/// The warning that `count` rich notes print as their source because their
/// compile was stopped or found no free slot (#3248); `None` for none. It
/// travels with the write outcome like [`uncovered_chars_warning`].
pub(crate) fn unfinished_notes_warning(count: usize) -> Option<String> {
    use signex_i18n::RenderTranslatable as _;
    (count > 0).then(|| {
        signex_i18n::Translatable::new(signex_i18n::ids::OVERLAY_RICH_NOTE_EXPORT_UNFINISHED)
            .arg("count", count)
            .render_en_us()
    })
}

/// One warning per family whose project font file the export could not
/// draw from (#4410): its texts printed in the bundled default font. It
/// travels with the write outcome like [`uncovered_chars_warning`]. A family
/// is named as the project's fonts spell it (`project`), the export's own
/// key being lower case.
pub(crate) fn undrawn_fonts_warnings<'a>(
    undrawn: &'a [(String, signex_output::UndrawnFont)],
    project: &'a crate::fonts::project_fonts::ProjectFamilies,
) -> impl Iterator<Item = String> + 'a {
    use signex_i18n::RenderTranslatable as _;
    use signex_i18n::ids;
    use signex_output::UndrawnFont;
    undrawn.iter().map(|(family, why)| {
        let id = match why {
            UndrawnFont::NotTrueType => ids::PROJECT_FONTS_EXPORT_NOT_TRUETYPE,
            UndrawnFont::Unreadable => ids::PROJECT_FONTS_EXPORT_UNREADABLE,
            UndrawnFont::Damaged => ids::PROJECT_FONTS_EXPORT_DAMAGED,
            UndrawnFont::NotEmbeddable => ids::PROJECT_FONTS_EXPORT_NOT_EMBEDDABLE,
            UndrawnFont::NoSubsetting => ids::PROJECT_FONTS_EXPORT_NO_SUBSETTING,
            UndrawnFont::BitmapOnly => ids::PROJECT_FONTS_EXPORT_BITMAP_ONLY,
            UndrawnFont::TooManyFaces => ids::PROJECT_FONTS_EXPORT_TOO_MANY,
            UndrawnFont::TooMuchFontData => ids::PROJECT_FONTS_EXPORT_TOO_LARGE,
        };
        let shown = project.canonical(family).unwrap_or(family);
        signex_i18n::Translatable::new(id)
            .arg("family", shown.to_string())
            .arg("max", signex_output::MAX_EXPORT_FACES)
            .arg(
                "megabytes",
                signex_output::MAX_EXPORT_FONT_BYTES / (1024 * 1024),
            )
            .render_en_us()
    })
}

/// Put the stitch issues in front of the user — called once per *user action*
/// (print-preview open, PDF written, netlist written), never from the shared
/// context builder.
fn log_stitch_issues(source: &std::path::Path, ctx: &ExportContext, issues: &ExportIssues) {
    for message in issues.messages() {
        crate::diagnostics::log_warning(format!("Export: {message}"));
    }
    if ctx.netlist.is_none() {
        // No root sheet in the exported set at all — the netlist exporter has
        // nothing to write (it returns `NetlistError::NoNetlist`) and every
        // `NET_NAME()` annotation in the PDF falls back to the literal token.
        // Raised here rather than in `signex-output`: that crate already
        // *errors* on a missing netlist where a netlist is the deliverable;
        // what it cannot do is warn about the silently-degraded PDF, and it is
        // a dependency-light domain crate that neither logs nor knows which
        // document the user was looking at.
        crate::diagnostics::log_warning(format!(
            "Export: no netlist derived for {} — NET_NAME() annotations will be unresolved",
            source.display()
        ));
    } else if issues.netlist_is_incomplete() {
        crate::diagnostics::log_warning(
            "Export: the project netlist is incomplete — NET_NAME() annotations may be \
             unresolved and may show the WRONG net name, because nets that merge through \
             the missing sheet's ports stay split. Do not use this export as a wiring \
             reference.",
        );
    }
}

impl Signex {
    /// [`log_stitch_issues`] for a user action on `source`, with each stitch
    /// problem also claimed in its project's reported warnings, so a net
    /// index build the action sets off (the cross references) does not say
    /// it a second time.
    fn report_stitch_issues(
        &mut self,
        source: &std::path::Path,
        ctx: &ExportContext,
        issues: &ExportIssues,
    ) {
        report_stitch_issues(self, source, ctx, issues)
    }
}

fn report_stitch_issues(
    app: &mut Signex,
    source: &std::path::Path,
    ctx: &ExportContext,
    issues: &ExportIssues,
) {
    log_stitch_issues(source, ctx, issues);
    let Some(project) = app.document_state.document_project(source).map(|p| p.id) else {
        return;
    };
    let reported = &mut app.document_view.net_nav.reported;
    for issue in &issues.stitch {
        reported.claim(
            project,
            &crate::app::project_sheets::stitch_issue_message(issue),
        );
    }
}

/// Pages for a loose .snxsch: the unowned open tabs, active one first. An open
/// tab belonging to some *other* loaded project must not ride along.
fn loose_pages(
    document_state: &crate::app::state::DocumentState,
    active_path: &std::path::Path,
) -> Vec<SheetSnapshot> {
    let mut paths: Vec<PathBuf> = document_state.unowned_engine_paths();
    paths.sort_by_key(|p| p.as_path() != active_path);
    let sheet_count = paths.len();
    paths
        .into_iter()
        .enumerate()
        .filter_map(|(i, path)| {
            let engine = document_state.engines.get(&path)?;
            let sheet_name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Sheet")
                .to_string();
            Some(SheetSnapshot {
                path: path.clone(),
                schematic: engine.document().clone(),
                sheet_name,
                sheet_number: i + 1,
                sheet_count,
                placement: Default::default(),
            })
        })
        .collect()
}

/// Title-block metadata for `title_block` in `owning_project`
/// ([`signex_output::context::export_metadata`]), the values the export
/// prints; the canvas lays a field's uncommitted draft over the engine's own
/// `title_block` (#2027) and resolves with the same values (#1079).
pub(crate) fn export_metadata_with(
    owning_project: Option<&crate::app::state::LoadedProject>,
    title_block: &std::collections::HashMap<String, String>,
) -> ProjectMetadata {
    signex_output::context::export_metadata(owning_project.map(|p| &p.data), title_block)
}

/// The export's page set + metadata + project netlist, alongside the stitch
/// issues raised while deriving that netlist. Returns `None` if there is no
/// active engine.
///
/// The issues are handed back rather than acted on here, because severity is
/// a **per-deliverable policy**, not a property of the scope: the `.net` file
/// is machine-consumed and refuses on a hole, the PDF is human-consumed and
/// degrades loudly. See `handle_export_netlist_finished` /
/// `handle_export_pdf_finished`.
///
/// The PDF, print preview and print draw from it too, hierarchy included, so
/// a page's not-fitted parts are decided across the project as the BOM
/// decides them (#2962). Its cross references, which the preview it opens
/// does not print, read zones on the built-in frames.
fn build_export_scope(
    document_state: &crate::app::state::DocumentState,
) -> Option<(ExportContext, ExportIssues)> {
    let source = document_state.active_path.as_deref()?;
    build_scope(document_state, source, &TemplateSet::default())
}

/// [`build_export_scope`] for an explicit source document rather than the
/// active tab (#852, #833): the netlist and PDF completion paths and the
/// preview raster path, where the OS dialog may have outlived the tab the
/// export was started from. `None` when `source` is no longer open. The
/// cross-reference zones are read on the frames of `templates` (#3510).
fn build_export_scope_for_source(
    document_state: &crate::app::state::DocumentState,
    source: &std::path::Path,
    templates: &TemplateSet,
) -> Option<(ExportContext, ExportIssues)> {
    build_scope(document_state, source, templates)
}

fn build_scope(
    document_state: &crate::app::state::DocumentState,
    active_path: &std::path::Path,
    templates: &TemplateSet,
) -> Option<(ExportContext, ExportIssues)> {
    let active_engine = document_state.engines.get(active_path)?;

    // Scope comes from `active_document_project()` — the project that owns
    // the active document — NOT `active_loaded_project()`, whose
    // `active_project` pointer is sticky by design and keeps pointing at the
    // last-loaded project while a loose file is focused (#406).
    let owning_project = document_state.document_project(active_path);

    // One assembler answers what the project consists of — for the export, the
    // cached canvas netlist, the ERC run, annotate and the duplicate-designator
    // reset alike — including what it is rooted at. Pages alone drop
    // hierarchical subtrees; root reachability alone drops flat pages.
    //
    // A project-wide export roots at the *project's* root sheet. Rooting at
    // `active_path` made one Tools ▸ Reports ▸ Netlist yield either the project
    // netlist or a subtree-only netlist depending on which sheet the user
    // happened to be looking at — same intent, two different .net files, no
    // way to tell them apart. Active-path rooting stays on the loose-document
    // path, where the active document *is* the whole scope.
    if let Some(warning) =
        crate::app::project_sheets::netlist_root_fallback_warning_for(document_state, active_path)
    {
        crate::diagnostics::log_warning(warning);
    }
    let (pages, sheet_set) =
        crate::app::project_sheets::assemble_project_sheets_for(document_state, active_path);

    // Open tabs carry the live engine snapshot (so unsaved edits show in the
    // preview); the rest were read from disk by the assembler. The pure body
    // is `signex_output::context::build`, shared with headless readers.
    let loose = match owning_project {
        Some(_) => Vec::new(),
        None => loose_pages(document_state, active_path),
    };
    let input = signex_output::context::ContextInput {
        project: owning_project.map(|project| signex_output::context::ProjectInput {
            data: &project.data,
            dir: project.dir(),
            pages: &pages,
        }),
        loose_pages: loose,
        sheets: &sheet_set.sheets,
        root: sheet_set.root.as_deref(),
        pages_outside_the_hierarchy: &sheet_set.pages_outside_the_hierarchy,
        unreadable: &sheet_set.unreadable,
        fold: sheet_set.fold,
        current: active_path,
        title_block: &active_engine.document().title_block,
        // The clock and file times the computed tokens print, as kept in state.
        document_facts: document_state.times.facts(),
        templates,
    };
    let (ctx, issues) = signex_output::context::build(input);
    log_scope_issues(&issues);
    let causes = match sheet_set.root {
        Some(_) => sheet_set.unreadable_causes,
        None => Default::default(),
    };
    Some((ctx, ExportIssues::from_context(issues, causes)))
}

/// The Messages lines the scope builder leaves to the app, in the order it
/// met them: the declared pages it skipped, the child references the graph
/// refused, then a root that never assembled.
fn log_scope_issues(issues: &signex_output::context::ContextIssues) {
    for (name, path) in &issues.skipped_pages {
        log::warn!(
            "Print preview: skipping sheet {} ({}): not loadable",
            name,
            path.display()
        );
    }
    for refusal in &issues.refused_references {
        crate::app::project_sheets::log_refusal(refusal);
    }
    if let Some(root_path) = &issues.root_not_assembled {
        // Bailing silently is what produced no `.net`, a PDF whose
        // `NET_NAME()` resolved against nothing, and not one line in the
        // Messages panel.
        crate::diagnostics::log_warning(format!(
            "Netlist: root sheet '{}' is not part of the assembled project, so no netlist \
             was derived",
            root_path.display()
        ));
    }
}

impl Signex {
    /// A tab's remembered placement (#1133) that the stitcher no longer
    /// reaches (sheet symbol deleted, rebound, undone) is reported once and
    /// dropped, so the next render or export falls back to the first copy
    /// silently. Only "Current page" uses the placement, so other ranges leave
    /// it alone.
    pub(crate) fn retire_dead_placement(
        &mut self,
        issues: &ExportIssues,
        source: &std::path::Path,
        range: &signex_output::PageRange,
    ) {
        retire_dead_placement(self, issues, source, range)
    }
}

fn retire_dead_placement(
    app: &mut Signex,
    issues: &ExportIssues,
    source: &std::path::Path,
    range: &signex_output::PageRange,
) {
    if !matches!(range, signex_output::PageRange::Current) {
        return;
    }
    let Some(placement) = app.document_view.tab_placements.get(source) else {
        return;
    };
    if issues.live.contains(source, placement) {
        return;
    }
    crate::diagnostics::log_warning(format!(
        "Export: {} was opened through sheet placement {placement}, which no longer \
             exists; printing the first placement instead",
        source.display()
    ));
    app.document_view.tab_placements.forget(source);
}

/// A declared page placed several times prints one copy per placement, and
/// "Current page" is the first of them. When the user descended into this tab
/// through one of the placements (#1133), keep only that copy of the page.
fn keep_descended_copy(ctx: &mut ExportContext, placement: Option<&InstancePath>) {
    let Some(placement) = placement else {
        return;
    };
    let current = ctx.current_sheet.clone();
    let has_copy = ctx
        .sheets
        .iter()
        .any(|s| Some(&s.path) == current.as_ref() && &s.placement == placement);
    // A copy that no longer exists leaves the first; `retire_dead_placement`
    // has already told the user and dropped the stale entry.
    if has_copy {
        ctx.sheets
            .retain(|s| Some(&s.path) != current.as_ref() || &s.placement == placement);
    }
}

/// "Current page" for a document that is not a declared page — a hierarchical
/// child opened by descending into a sheet symbol. The declared pages do not
/// contain it, so the plain index lookup would silently print sheet 0. When
/// `range` is `Current` and the viewed sheet is not among `ctx.sheets`, replace
/// the page set with that sheet's live snapshot and return `true` (the caller
/// then skips its file-pick filter, which only names declared pages). Inside a
/// project (`issues.sheet_numbering`) the page prints its placement's project number and
/// count; a loose document prints 1 of 1.
///
/// `descended` is the placement the user came through to reach `source`
/// (#1133), read by the caller when the export was requested. It is used only
/// while `issues.live` still lists it; a placement the walk no longer reaches
/// is ignored and the first-copy guess stands in (the caller reports it once
/// through [`Signex::retire_dead_placement`]).
fn isolate_undeclared_current(
    ctx: &mut ExportContext,
    issues: &ExportIssues,
    document_state: &crate::app::state::DocumentState,
    source: &std::path::Path,
    descended: Option<&InstancePath>,
    range: &signex_output::PageRange,
) -> bool {
    if !matches!(range, signex_output::PageRange::Current) {
        return false;
    }
    let descended = descended.filter(|placement| issues.live.contains(source, placement));
    if ctx
        .sheets
        .iter()
        .any(|s| Some(&s.path) == ctx.current_sheet.as_ref())
    {
        keep_descended_copy(ctx, descended);
        return false;
    }
    let Some(engine) = document_state.engines.get(source) else {
        crate::diagnostics::log_warning(format!(
            "Export: current sheet {} is not open; printing the first page instead",
            source.display()
        ));
        return false;
    };
    let sheet_name = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Sheet")
        .to_string();
    let mut schematic = engine.document().clone();
    // The placement the user descended through, when one was recorded (#1133).
    // A child opened straight from disk has none, so print the copy a
    // placed-twice child would list first: the smallest occurrence path among
    // its symbols' netlist terminals. A child the netlist never reached stays
    // a root-placement page.
    let placement = match descended {
        Some(recorded) => recorded.clone(),
        None => {
            let uuids: std::collections::HashSet<_> =
                schematic.symbols.iter().map(|s| s.uuid).collect();
            crate::app::state::default_placement(
                ctx.netlist
                    .iter()
                    .flat_map(|netlist| &netlist.nets)
                    .flat_map(|net| &net.terminals)
                    .filter(|t| uuids.contains(&t.symbol))
                    .map(|t| t.occurrence.clone()),
            )
            .unwrap_or_default()
        }
    };
    issues.live.stamp_channels(&mut schematic, &placement);
    // A child with no symbol on a net terminal guesses the root path, which no
    // placement of it carries: number it as its first placement instead.
    let (sheet_number, sheet_count) = issues.sheet_numbering.as_ref().map_or((1, 1), |numbering| {
        let number = numbering
            .number_of(source, &placement)
            .or_else(|| numbering.first_number_of(source))
            .unwrap_or(1);
        (number, numbering.count())
    });
    ctx.sheets = vec![
        SheetSnapshot {
            path: source.to_path_buf(),
            schematic,
            sheet_name,
            sheet_number,
            sheet_count,
            placement: Default::default(),
        }
        .for_placement(placement, ""),
    ];
    // The page read from the engine prints as the scope's do (#1416); the
    // rest are already shown, and showing is idempotent.
    ctx.show_references_for(document_state.designator_standard_for(source));
    ctx.current_sheet = Some(source.to_path_buf());
    true
}
