//! The Variant Manager (#1690, #1293, mockup row 32), a document tab of its
//! project (`tab`): a top bar (active variant, parts filter, Only rows that
//! differ, Settings, Compare variants and Open in BOM Studio), the variant
//! list with the selected variant's actions, a summary card per variant, the
//! parts by variants matrix, read off the UI thread from the project's sheets
//! (or the not-fitted style picker or the comparison of two variants in
//! their place), and the selected cell's part on the right. The project's
//! variant settings are laid over the read as it is shown, so an edit shows
//! at once. Every edit is one step of the General history; a refused one
//! shows its reason and changes nothing. See `docs/PROJECT_TAB.md`,
//! "Variants".

mod actions;
mod alternate;
#[cfg(test)]
mod alternate_tests;
mod bar;
#[cfg(test)]
mod cell_tests;
mod cells;
mod channel_edits;
mod channel_rows;
#[cfg(test)]
mod channel_tests;
mod columns;
mod commands;
#[cfg(test)]
mod commands_tests;
mod compare;
mod compare_probe;
#[cfg(test)]
mod compare_probe_tests;
#[cfg(test)]
mod compare_tests;
mod detail;
mod edits;
mod empty;
mod fitted_counts;
#[cfg(test)]
mod layout_tests;
mod list;
mod manager;
#[cfg(test)]
mod manager_tests;
mod matrix;
mod part_commands;
#[cfg(test)]
mod part_commands_tests;
mod parts_read_error;
mod read;
#[cfg(test)]
mod read_tests;
mod settings;
#[cfg(test)]
mod settings_tests;
mod summary;
mod tab;
#[cfg(test)]
mod tests;
mod view_state;

use manager::VariantCell;
pub use manager::VariantManagerMsg;
pub(crate) use part_commands::{
    alternate_parameters, project_duplicate_variant, project_set_variant_alternate,
    project_set_variant_fit, project_set_variant_override, variant_parameters_command,
};
pub(super) use parts_read_error::PartsReadError;
pub(super) use read::PartsReadInputs;
pub use view_state::VariantManagerUi;

use iced::font::Weight;
use iced::widget::{Column, column, container, row, svg};
use iced::{Background, Border, Color, Element, Font, Length, Theme, Widget as _};
use signex_i18n::{I18n, Localized, ids, t};
use signex_output::{VariantMatrix, VariantRow};
use signex_types::project::{PlacedPart, VariantPart, VariantSettings, is_base_variant};
use signex_types::theme::ThemeTokens;
use signex_widgets::doc_tab_shell::{DocTabShell, DocTabShellStyle};
use signex_widgets::text;

use super::ProjectTabState;
use super::table::{SP, TS, note, problem};
use crate::app::Message;
use crate::app::state::{LoadedProject, ProjectId};
use crate::library::LibraryState;
use crate::styles::{PillTone, Radii, ti};

/// The parts read, as the view shows it.
#[derive(Clone, Copy)]
enum Parts<'v> {
    Reading,
    Failed(&'v PartsReadError),
    Read(&'v VariantMatrix),
}

/// The catalog message of a failed parts read.
fn read_failed(i18n: &I18n, why: &PartsReadError) -> Localized {
    match why {
        PartsReadError::NoRootSheet => t!(i18n, ids::PROJECT_VARIANTS_READ_NO_ROOT),
        PartsReadError::RootUnreadable(path) => t!(
            i18n,
            ids::PROJECT_VARIANTS_READ_ROOT_UNREADABLE,
            "path" => path.display().to_string()
        ),
        PartsReadError::ChannelNamingUnreadable => {
            t!(i18n, ids::DIALOG_SCHEMATIC_DESIGN_UNREADABLE)
        }
        PartsReadError::Interrupted(reason) => {
            t!(i18n, ids::PROJECT_VARIANTS_READ_FAILED, "reason" => reason.as_str())
        }
    }
}

/// Everything the Variants views read, borrowed from the model.
struct Manager<'v> {
    project_id: ProjectId,
    /// The variant definitions, live from the project.
    definitions: &'v [String],
    /// The active variant's definition; `None` is Base.
    active: Option<&'v str>,
    /// The variant selected in the list; `None` is Base.
    selected: Option<&'v str>,
    /// The default variant's definition; `None` is Base.
    default: Option<&'v str>,
    tab: Option<&'v ProjectTabState>,
    parts: Parts<'v>,
    /// The parts read with the project's variant settings laid over it.
    shown: Option<VariantMatrix>,
    /// The selected cell, while its variant and part are still there.
    cell: Option<&'v VariantCell>,
    /// The project's variant settings, live.
    settings: &'v VariantSettings,
    /// The settings section could not be read: nothing in it can change.
    settings_locked: bool,
    /// The parts were read before the latest sheet edit, or for other
    /// variant names or project inputs than the project has now.
    stale: bool,
    /// The open libraries, whose cached prices Compare variants costs the
    /// sides from (#3136).
    library: &'v LibraryState,
    /// The project's requirements: the board quantity a cost is priced at.
    requirements: &'v [signex_types::project::RequirementEntry],
    i18n: &'v I18n,
    tokens: &'v ThemeTokens,
}

/// What the Variant Manager reads from outside its project: the sheet
/// content count its parts read is checked against, and the open libraries.
#[derive(Clone, Copy)]
pub(super) struct ManagerSources<'v> {
    pub sheet_epoch: u64,
    pub library: &'v LibraryState,
}

impl<'v> Manager<'v> {
    fn new(
        project: &'v LoadedProject,
        tab: Option<&'v ProjectTabState>,
        sources: ManagerSources<'v>,
        i18n: &'v I18n,
        tokens: &'v ThemeTokens,
    ) -> Self {
        let sheet_epoch = sources.sheet_epoch;
        let definitions = project.data.variant_definitions.as_slice();
        let find = |name: &str| {
            definitions
                .iter()
                .find(|defined| defined.eq_ignore_ascii_case(name.trim()))
                .map(String::as_str)
        };
        let active = project
            .data
            .active_variant
            .as_deref()
            .filter(|name| !is_base_variant(name))
            .and_then(find);
        let selected = match tab.and_then(|tab| tab.variant_selected.as_deref()) {
            None => active,
            Some(name) if is_base_variant(name) => None,
            Some(name) => find(name).or(active),
        };
        let parts = match tab.and_then(|tab| tab.variant_parts.as_deref()) {
            None => Parts::Reading,
            Some(Err(why)) => Parts::Failed(why),
            Some(Ok(matrix)) => Parts::Read(matrix),
        };
        let stale = match (parts, tab) {
            (Parts::Read(matrix), Some(tab)) => !read_holds(tab, matrix, project, sheet_epoch),
            _ => false,
        };
        let settings = &project.data.variant_settings;
        let shown = match parts {
            Parts::Read(matrix) => Some(matrix.with_settings(settings)),
            _ => None,
        };
        let cell = tab
            .and_then(|tab| tab.variant_manager.cell.as_ref())
            .filter(|cell| {
                shown
                    .as_ref()
                    .is_some_and(|matrix| cell_is_read(matrix, cell))
            });
        Self {
            project_id: project.id,
            definitions,
            active,
            selected,
            default: project.data.default_variant(),
            tab,
            parts,
            shown,
            cell,
            settings,
            settings_locked: project.data.has_unreadable_variant_settings(),
            stale,
            library: sources.library,
            requirements: &project.data.requirements,
            i18n,
            tokens,
        }
    }

    /// The parts read with the variant settings applied, as every view
    /// shows them.
    fn matrix(&self) -> Option<&VariantMatrix> {
        self.shown.as_ref()
    }

    fn is_default(&self, variant: Option<&str>) -> bool {
        variant == self.default
    }

    /// The selected cell, while its variant and part are still there.
    fn cell(&self) -> Option<&'v VariantCell> {
        self.cell
    }

    /// What `variant` changes on `part` in the project's settings.
    fn own(&self, variant: Option<&str>, part: &VariantRow) -> Option<&'v VariantPart> {
        self.settings.part(variant, placed(part))
    }

    /// The matrix column of `variant` (`None` is Base), when it was read.
    fn column(&self, variant: Option<&str>) -> Option<usize> {
        self.matrix().and_then(|matrix| matrix.column(variant))
    }

    /// Base, then each definition, as the list, cards and columns show them.
    fn variants(&self) -> impl Iterator<Item = Option<&'v str>> + 'v {
        let definitions: &'v [String] = self.definitions;
        std::iter::once(None).chain(definitions.iter().map(|name| Some(name.as_str())))
    }

    /// A variant's name as shown: Base's from the catalog.
    fn name(&self, variant: Option<&str>) -> String {
        match variant {
            None => self.i18n.message_plain(ids::PROJECT_VARIANTS_BASE, &[]),
            Some(name) => name.to_string(),
        }
    }

    fn is_active(&self, variant: Option<&str>) -> bool {
        variant == self.active
    }

    /// Whether the row of a part on a repeated sheet is open into its
    /// channels' copies.
    fn is_channel_part_open(&self, part: &signex_types::pcb::SymbolLink) -> bool {
        self.tab
            .is_some_and(|tab| tab.variant_manager.open_channel_parts.contains(part))
    }
}

/// Whether `matrix` has a column for `cell`'s variant and a row for its part.
fn cell_is_read(matrix: &VariantMatrix, cell: &VariantCell) -> bool {
    matrix.column(cell.variant.as_deref()).is_some()
        && matrix
            .rows
            .iter()
            .any(|row| row.designator == cell.designator)
}

/// `row`'s part as the variant settings find it.
fn placed(row: &VariantRow) -> PlacedPart<'_> {
    PlacedPart::new(&row.designator, row.link.as_ref())
}

/// Whether `matrix`, the read `tab` keeps, still holds: read at the sheet
/// content count `sheet_epoch` (`DocumentState::sheet_content_epoch`, which
/// a variant setting edit does not move, #3135), for the variant names and
/// with the project inputs `project` has now.
fn read_holds(
    tab: &ProjectTabState,
    matrix: &VariantMatrix,
    project: &LoadedProject,
    sheet_epoch: u64,
) -> bool {
    tab.variant_parts_epoch == sheet_epoch
        && read_for(matrix, &project.data.variant_definitions)
        && tab.variant_parts_inputs.as_ref() == Some(&PartsReadInputs::of(project))
}

/// Whether the parts read `tab` keeps still holds for `project` at the
/// sheet content count `sheet_epoch`, for readers outside the Variant
/// Manager (the Variants panel, the status bar's popover): a read as
/// [`read_holds`] decides; a failed one until the sheets or the project
/// inputs change, so it is not retried in a loop. No read does not hold.
pub(crate) fn parts_read_holds(
    tab: &ProjectTabState,
    project: &LoadedProject,
    sheet_epoch: u64,
) -> bool {
    match tab.variant_parts.as_deref() {
        None => false,
        Some(Ok(matrix)) => read_holds(tab, matrix, project, sheet_epoch),
        Some(Err(_)) => {
            tab.variant_parts_epoch == sheet_epoch
                && tab.variant_parts_inputs.as_ref() == Some(&PartsReadInputs::of(project))
        }
    }
}

/// Whether `matrix` was read for the names the project defines now.
fn read_for(matrix: &VariantMatrix, definitions: &[String]) -> bool {
    matrix.variants.len() == definitions.len()
        && matrix
            .variants
            .iter()
            .zip(definitions)
            .all(|(read, defined)| read.eq_ignore_ascii_case(defined))
}

/// The Variants section of the Project tab: its title and help over the
/// Variant Manager. The section list opens the Variant Manager tab instead
/// of showing it, so this draws only for a section state set elsewhere; it
/// stays so that state never draws an empty page.
pub(super) fn view<'a>(
    project: &LoadedProject,
    tab: Option<&ProjectTabState>,
    sources: ManagerSources<'_>,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    column![
        text(t!(i18n, ids::PROJECT_SECTION_VARIANTS))
            .size(TS.heading)
            .color(ti(tokens.text)),
        note(t!(i18n, ids::PROJECT_VARIANTS_HELP), tokens),
        frame(project, tab, sources, i18n, tokens),
    ]
    .spacing(SP.l)
    .padding(SP.xl)
    .height(Length::Fill)
    .boxed()
}

/// The Variant Manager in the shared document-tab shell (DECISIONS
/// 2026-11-18): the top bar as its toolbar; the list, the centre and the
/// selected cell's pane as its body; the status line as its footer.
fn shell<'a>(
    project: &LoadedProject,
    tab: Option<&ProjectTabState>,
    sources: ManagerSources<'_>,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let manager = Manager::new(project, tab, sources, i18n, tokens);
    let body = if manager.definitions.is_empty() {
        row![list::view(&manager), empty::view(&manager)]
    } else {
        row![list::view(&manager), main(&manager), detail::view(&manager)]
    };
    DocTabShell::new(
        body.height(Length::Fill).boxed(),
        DocTabShellStyle::from_tokens(tokens, TS.body),
    )
    .toolbar(bar::toolbar(&manager))
    .footer(bar::footer(&manager))
    .view()
}

/// The shell in one framed panel, as the Project tab's section shows it.
fn frame<'a>(
    project: &LoadedProject,
    tab: Option<&ProjectTabState>,
    sources: ManagerSources<'_>,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let line = ti(tokens.border);
    let panel = ti(tokens.panel_bg);
    container(shell(project, tab, sources, i18n, tokens))
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(panel)),
            border: Border {
                width: 1.0,
                color: line,
                radius: Radii::GRAPHITE.card.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

/// The centre: the summary cards over the matrix, or where the read stands;
/// the not-fitted style picker or the comparison of two variants in their
/// place while it is open.
fn main<'a>(m: &Manager<'_>) -> Element<'a, Message> {
    if m.tab.is_some_and(|tab| tab.variant_manager.settings) {
        return settings::view(m);
    }
    if let Some(sides) = m.tab.and_then(|tab| tab.variant_manager.compare.as_ref()) {
        return compare::view(m, sides);
    }
    let mut col: Column<Element<'a, Message>> = column![summary::view(m)]
        .spacing(SP.l)
        .padding(SP.l)
        .width(Length::Fill)
        .height(Length::Fill);
    col = col.push(match (m.parts, m.matrix()) {
        (Parts::Failed(why), _) => problem(read_failed(m.i18n, why), m.tokens),
        (_, Some(matrix)) => matrix::view(m, matrix),
        (_, None) => note(t!(m.i18n, ids::PROJECT_VARIANTS_READING), m.tokens),
    });
    col.boxed()
}

/// Horizontal padding of a pill, as a share of `SP.m`.
const PILL_PAD_RATIO: f32 = 0.75;

/// A rounded pill of catalog words in `tone`.
fn pill<'a>(words: Localized, tone: PillTone, tokens: &ThemeTokens) -> Element<'a, Message> {
    container(text(words).size(TS.caption).font(medium()))
        .padding([0.0, SP.m * PILL_PAD_RATIO])
        .style(crate::styles::pill(tokens, tone))
        .boxed()
}

/// A 16 × 16 stroke glyph (`currentColor`) drawn `size` square in `color`.
fn glyph<'a>(bytes: &'static [u8], size: f32, color: Color) -> Element<'a, Message> {
    svg(crate::icons::static_glyph(bytes))
        .width(size)
        .height(size)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(color),
            ..Default::default()
        })
        .boxed()
}

const GLYPH_STAR: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 2.2l1.75 3.6 3.95.55-2.85 2.75.7 3.9L8 11.15 4.45 13l.7-3.9L2.3 6.35l3.95-.55z" fill="currentColor"/></svg>"#;
const GLYPH_PLUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 3.5v9M3.5 8h9" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/></svg>"#;
const GLYPH_CHECK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M4 8.4l2.6 2.6L12 5.4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#;
const GLYPH_CROSS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M5.2 5.2l5.6 5.6M10.8 5.2l-5.6 5.6" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>"#;

fn medium() -> Font {
    weighted(Weight::Medium)
}

fn semibold() -> Font {
    weighted(Weight::Semibold)
}

fn weighted(weight: Weight) -> Font {
    Font {
        weight,
        ..crate::fonts::iced_font_for_family(crate::fonts::DEFAULT_UI_FONT)
    }
}

fn mono() -> Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// The mono face at medium weight: a designator.
fn weighted_mono() -> Font {
    Font {
        weight: Weight::Medium,
        ..mono()
    }
}

/// `color` at `share` of its strength over the panel.
fn tint_over_panel(color: Color, share: f32, tokens: &ThemeTokens) -> Color {
    crate::styles::tokens::composite_over(
        Color {
            a: color.a * share,
            ..color
        },
        ti(tokens.panel_bg),
    )
}
