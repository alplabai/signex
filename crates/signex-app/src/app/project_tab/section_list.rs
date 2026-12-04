//! The Project tab's section list (mockup row 29): the project header, the
//! sections in their three groups, an icon per section and its status badge.
//! Pure: reads the facts it is given and emits `SectionSelected`.

use iced::alignment::Vertical;
use iced::widget::{Column, Row, Space, column, container, row};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use signex_i18n::{I18n, MessageId, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, text};

use super::look::{Glyph, ICON, field_label, glyph, mono_font, pill, ui_font};
use super::table::{SP, TS};
use super::version_control::Repository;
use super::{ProjectSection, ProjectTabMsg, requirements};
use crate::app::state::{LoadedProject, ProjectId};
use crate::app::{Message, ProjectMsg, Signex};
use crate::styles::tokens::{Overlay, danger, overlay, resolve};
use crate::styles::{HAIRLINE, PillTone, Radii, ti};

/// Width of the list (216 px).
const LIST_W: f32 = TS.body * 18.0;
/// Height of a section row (30 px).
const ROW_H: f32 = TS.body * 2.5;
/// Side of the folder tile in the header (26 px).
const TILE: f32 = TS.body * 13.0 / 6.0;
/// Width of the selected row's accent edge.
const EDGE_W: f32 = 2.0;
/// Side of the dot of a library in trouble (6 px).
const DOT: f32 = TS.body / 2.0;

/// The sections by group, in list order: Project, Rules and defaults,
/// Tracking.
pub(super) const GROUPS: [&[ProjectSection]; 3] = [
    &[
        ProjectSection::General,
        ProjectSection::Parameters,
        ProjectSection::Sheets,
        ProjectSection::Variants,
        ProjectSection::Libraries,
    ],
    &[
        ProjectSection::ErcAnnotation,
        ProjectSection::SchematicDefaults,
        ProjectSection::Fonts,
        ProjectSection::Setup,
    ],
    &[ProjectSection::VersionControl, ProjectSection::Requirements],
];

/// The heading of each of [`GROUPS`], in the same order.
pub(super) const GROUP_HEADINGS: [MessageId; 3] = [
    ids::PROJECT_SECTION_GROUP_PROJECT,
    ids::PROJECT_SECTION_GROUP_RULES,
    ids::PROJECT_SECTION_GROUP_TRACKING,
];

/// What the badges of the list read, taken from the Model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SectionFacts {
    pub sheets: usize,
    pub variants: usize,
    pub libraries: usize,
    pub library_missing: bool,
    /// The project folder's repository as last probed.
    pub repository: Repository,
    pub requirements_failed: usize,
    /// Font families the project carries (#1178).
    pub fonts: usize,
}

/// The status at the right of a section row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SectionBadge {
    Count(usize),
    /// A count with the error dot: a listed library is missing.
    CountWithDot(usize),
    /// The project folder has a repository (green).
    On,
    /// The project folder has none (neutral).
    Off,
    Failed(usize),
}

/// The badge of `section`, if it has one now.
pub(super) fn section_badge(section: ProjectSection, facts: &SectionFacts) -> Option<SectionBadge> {
    match section {
        ProjectSection::Sheets => Some(SectionBadge::Count(facts.sheets)),
        ProjectSection::Variants => Some(SectionBadge::Count(facts.variants)),
        ProjectSection::Libraries if facts.library_missing => {
            Some(SectionBadge::CountWithDot(facts.libraries))
        }
        ProjectSection::Libraries => Some(SectionBadge::Count(facts.libraries)),
        // Mockup row 35: the repository state, not Commit every save. While
        // the first probe is out, nothing is claimed.
        ProjectSection::VersionControl => match facts.repository {
            Repository::Present => Some(SectionBadge::On),
            Repository::Absent => Some(SectionBadge::Off),
            Repository::Unknown => None,
        },
        ProjectSection::Requirements if facts.requirements_failed > 0 => {
            Some(SectionBadge::Failed(facts.requirements_failed))
        }
        ProjectSection::Fonts if facts.fonts > 0 => Some(SectionBadge::Count(facts.fonts)),
        _ => None,
    }
}

/// Whether the row opens a document tab of its own rather than a page here:
/// Variants opens the Variant Manager (mockup row 29).
pub(super) const fn opens_own_tab(section: ProjectSection) -> bool {
    matches!(section, ProjectSection::Variants)
}

const fn section_glyph(section: ProjectSection) -> Glyph {
    match section {
        ProjectSection::General => Glyph::Info,
        ProjectSection::Parameters => Glyph::Tag,
        ProjectSection::Sheets => Glyph::File,
        ProjectSection::Variants => Glyph::Layers,
        ProjectSection::Libraries => Glyph::Library,
        ProjectSection::ErcAnnotation => Glyph::Shield,
        ProjectSection::SchematicDefaults => Glyph::Sliders,
        ProjectSection::Fonts => Glyph::Font,
        ProjectSection::Setup => Glyph::Gear,
        ProjectSection::VersionControl => Glyph::Branch,
        ProjectSection::Requirements => Glyph::Target,
        ProjectSection::Extension { .. } => Glyph::Plus,
    }
}

impl Signex {
    /// The badge facts of `project`, read from the Model.
    pub(super) fn section_facts(&self, project: &LoadedProject) -> SectionFacts {
        let libraries = self.project_library_rows(project);
        let tab = self.document_view.project_tabs.get(&project.id);
        SectionFacts {
            sheets: project.data.sheets.len(),
            // Base counts too, as in the Variant Manager header (row 29).
            variants: project.data.variant_definitions.len() + 1,
            library_missing: libraries
                .iter()
                .any(|row| row.mount == super::libraries::LibraryMount::Missing),
            libraries: libraries.len(),
            repository: self.version_control_facts(project).repository,
            requirements_failed: requirements::failed_count(
                &project.data.requirements,
                tab.map(|tab| &tab.requirements),
            ),
            fonts: project.data.project_fonts().map_or(0, |fonts| fonts.len()),
        }
    }
}

/// The folder tile, the project's name and the folder that holds it.
fn header<'a>(project: &LoadedProject, tokens: &ThemeTokens) -> Element<'a, Message> {
    let r = resolve(tokens);
    let (soft, soft_ink, line_soft) = (r.chip_neutral, r.chip_neutral_ink, r.line_soft);
    let tile = container(glyph(Glyph::Folder, ICON, soft_ink))
        .center_x(Length::Fixed(TILE))
        .center_y(Length::Fixed(TILE))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(soft)),
            border: Border {
                radius: Radii::GRAPHITE.control.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let parent = project
        .dir()
        .parent()
        .map(|dir| dir.display().to_string())
        .unwrap_or_default();
    let words = column![
        text(UserText::new(project.data.name.clone()))
            .size(TS.body)
            .font(ui_font(iced::font::Weight::Semibold))
            .color(ti(tokens.text))
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
        text(UserText::new(parent))
            .size(TS.caption)
            .font(mono_font())
            .color(r.ink3)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
    ]
    .width(Length::Fill);
    container(row![tile, words].spacing(SP.m).align_y(Alignment::Center))
        .width(Length::Fill)
        .padding([SP.m, SP.m])
        .style(move |_: &Theme| container::Style {
            border: Border {
                color: line_soft,
                ..Border::default()
            }
            .bottom(iced::border::Side::default().width(HAIRLINE)),
            ..container::Style::default()
        })
        .boxed()
}

/// A section's badge; `on_selected` inks a count for the selected row's fill.
fn badge_view<'a>(
    badge: SectionBadge,
    i18n: &I18n,
    tokens: &ThemeTokens,
    on_selected: bool,
) -> Element<'a, Message> {
    let r = resolve(tokens);
    let count_ink = if on_selected {
        r.selected_ink_muted
    } else {
        r.ink3
    };
    let count = |n: usize| {
        text(UserText::new(i18n.count(n as i64)))
            .size(TS.caption)
            .font(mono_font())
            .color(count_ink)
    };
    match badge {
        SectionBadge::Count(n) => count(n).boxed(),
        SectionBadge::CountWithDot(n) => {
            let fill = danger(tokens);
            let dot = container(Space::new())
                .width(Length::Fixed(DOT))
                .height(Length::Fixed(DOT))
                .style(move |_: &Theme| container::Style {
                    background: Some(Background::Color(fill)),
                    border: Border {
                        radius: (DOT / 2.0).into(),
                        ..Border::default()
                    },
                    ..container::Style::default()
                });
            row![count(n), dot]
                .spacing(SP.s)
                .align_y(Alignment::Center)
                .boxed()
        }
        SectionBadge::On => pill(t!(i18n, ids::DIALOG_RULES_ON), PillTone::Ok, None, tokens),
        SectionBadge::Off => pill(
            t!(i18n, ids::DIALOG_RULES_OFF),
            PillTone::Neutral,
            None,
            tokens,
        ),
        SectionBadge::Failed(n) => pill(
            t!(i18n, ids::REQUIREMENTS_FAILED_COUNT, "count" => n),
            PillTone::Err,
            None,
            tokens,
        ),
    }
}

/// A row's fill: `selected` when selected, else the hover overlay.
fn entry_style(
    tokens: &ThemeTokens,
    is_selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let soft = resolve(tokens).selected;
    let hover = overlay(tokens, Overlay::Hover);
    let pressed = overlay(tokens, Overlay::Pressed);
    move |_: &Theme, status: button::Status| button::Style {
        background: if is_selected {
            Some(Background::Color(soft))
        } else {
            match status {
                button::Status::Hovered => Some(Background::Color(hover)),
                button::Status::Pressed => Some(Background::Color(pressed)),
                _ => None,
            }
        },
        border: Border {
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

fn entry<'a>(
    project_id: ProjectId,
    section: ProjectSection,
    selected: ProjectSection,
    facts: &SectionFacts,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let is_selected = section == selected;
    let ink = if is_selected {
        resolve(tokens).selected_ink
    } else {
        ti(tokens.text_secondary)
    };
    let mut face: Row<Element<'a, Message>> = Row::new()
        .spacing(SP.s + SP.xs)
        .align_y(Alignment::Center)
        .push(glyph(section_glyph(section), ICON, ink))
        .push(
            text(t!(i18n, section.title()))
                .size(TS.body)
                .color(ink)
                .width(Length::Fill)
                .boxed(),
        );
    if let Some(badge) = section_badge(section, facts) {
        face = face.push(badge_view(badge, i18n, tokens, is_selected));
    }
    if opens_own_tab(section) {
        face = face.push(glyph(Glyph::OpenInTab, ICON, ink));
    }
    let pressable = button(
        container(face)
            .height(Length::Fill)
            .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(ROW_H))
    .padding([0.0, SP.m])
    .style(entry_style(tokens, is_selected))
    .on_press(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::SectionSelected {
            project_id,
            section,
        },
    )));
    let edge_ink = ti(tokens.accent);
    let edge = container(Space::new())
        .width(Length::Fixed(EDGE_W))
        .height(Length::Fixed(ROW_H))
        .style(move |_: &Theme| container::Style {
            background: is_selected.then_some(Background::Color(edge_ink)),
            ..container::Style::default()
        });
    row![edge, pressable]
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .boxed()
}

/// A group's small heading, its left edge on the rows' icons.
fn group_heading<'a>(id: MessageId, i18n: &I18n, tokens: &ThemeTokens) -> Element<'a, Message> {
    container(field_label(t!(i18n, id), tokens))
        .padding([SP.xs, EDGE_W + SP.xs + SP.m])
        .boxed()
}

/// The list: the header, then each group under its heading, with a gap
/// between groups. The installed extensions' sections (#3073) follow under
/// Extensions; with none the group is not shown.
pub(super) fn section_list<'a>(
    project: &LoadedProject,
    facts: &SectionFacts,
    selected: ProjectSection,
    extensions: &[ProjectSection],
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Element<'a, Message> {
    let mut groups: Column<Element<'a, Message>> =
        Column::new().spacing(SP.l).padding([SP.m, SP.s]);
    let group_of = |sections: &[ProjectSection], heading: MessageId| -> Element<'a, Message> {
        let mut group: Column<Element<'a, Message>> = Column::new()
            .spacing(SP.xs)
            .push(group_heading(heading, i18n, tokens));
        for section in sections {
            group = group.push(entry(project.id, *section, selected, facts, i18n, tokens));
        }
        group.boxed()
    };
    for (sections, heading) in GROUPS.into_iter().zip(GROUP_HEADINGS) {
        groups = groups.push(group_of(sections, heading));
    }
    if !extensions.is_empty() {
        groups = groups.push(group_of(extensions, ids::PROJECT_SECTION_GROUP_EXTENSIONS));
    }
    container(column![header(project, tokens), groups])
        .width(Length::Fixed(LIST_W))
        .height(Length::Fill)
        .style(crate::styles::panel_region(tokens))
        .boxed()
}
