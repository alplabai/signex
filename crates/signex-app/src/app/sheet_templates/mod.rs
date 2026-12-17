//! Sheet frame templates (#3510): the `.snxsht` files in `templates/frames`
//! of each open library and of the project, read off the update thread, with
//! the built-ins; the menu Page Options ▸ Template draws from them; and the
//! template a sheet names, resolved for that menu and for the drawn frame.
//! Where templates are found and how they are picked:
//! `docs/SHEET_TEMPLATES.md`.
//!
//! - `listing` — the blocking read of the folders and the one-id-once merge.
//! - `sync` — when the folders are read, and the landed result.
//! - `pick` — a pick from the menu, applied as one undo step.
//! - `set` — the templates found, and the one a sheet draws with.
//! - `draw` — that template on the canvas and in a PDF, and the note for an
//!   id nothing has.

mod draw;
#[cfg(test)]
mod draw_tests;
mod listing;
#[cfg(test)]
mod listing_tests;
mod pick;
#[cfg(test)]
mod pick_tests;
#[cfg(test)]
mod resolve_tests;
mod set;
mod sync;

use std::borrow::Cow;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use signex_output::template::{Template, all_builtin_ids, load_builtin};
use signex_types::schematic::SchematicSheet;

pub use listing::{FrameListing, FrameProblem, FrameRoot};
pub use set::TemplateSet;

use crate::panels::{PageTemplateFacts, PageTemplateGroup, PageTemplateGroupKind, PageTemplateRow};

/// Where a user template was found.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TemplateOrigin {
    /// The project's `templates/frames`.
    Project,
    /// An open library's `templates/frames`, by the library's display name.
    Library(String),
}

/// A template read from its `.snxsht`.
#[derive(Debug, Clone, PartialEq)]
pub struct UserTemplate {
    pub origin: TemplateOrigin,
    pub file: PathBuf,
    pub template: Template,
}

/// What a template id names.
#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedTemplate<'a> {
    /// A template that ships with Signex (boxed: a `Template` is large next
    /// to the borrowed user one).
    Builtin(Box<Template>),
    /// A template of the project or an open library.
    User(&'a Template),
    /// No template has this id (now): the sheet keeps the id and draws the
    /// built-in default.
    Missing,
}

/// A listed result came back: the generation it answers.
#[derive(Debug, Clone)]
pub enum SheetTemplatesMsg {
    /// The folders were read; a result of an older listing is dropped.
    Listed {
        generation: u64,
        listing: Arc<FrameListing>,
    },
}

/// The frame templates found, what the menu shows of them, and the listing
/// in flight.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetTemplates {
    /// The user templates found.
    set: TemplateSet,
    /// The menu's groups, rebuilt when a listing lands.
    groups: Arc<Vec<PageTemplateGroup>>,
    /// The folders the last listing read; `None` before the first.
    roots: Option<Vec<FrameRoot>>,
    /// Bumped by each listing; a result of an older one is dropped.
    generation: u64,
    /// The generation of the listing in hand; until it equals `generation`
    /// a user id cannot be told from a missing one.
    landed: u64,
    /// The problems of the last listing, said in Messages once.
    reported: HashSet<FrameProblem>,
    /// The missing ids already said in Messages this session.
    missing_said: HashSet<String>,
    /// The id last checked for [`Self::take_missing_note`], with the listing
    /// it was checked against.
    missing_checked: Option<(String, u64)>,
}

impl Default for SheetTemplates {
    fn default() -> Self {
        Self {
            set: TemplateSet::default(),
            groups: Arc::new(menu_groups(&[])),
            roots: None,
            generation: 0,
            landed: 0,
            reported: HashSet::new(),
            missing_said: HashSet::new(),
            missing_checked: None,
        }
    }
}

impl SheetTemplates {
    /// The template `id` names: see [`TemplateSet::resolve`].
    pub fn resolve(&self, id: &str) -> ResolvedTemplate<'_> {
        self.set.resolve(id)
    }

    /// The template `sheet` draws with: see [`TemplateSet::for_sheet`].
    pub fn for_sheet(&self, sheet: &SchematicSheet) -> Cow<'_, Template> {
        self.set.for_sheet(sheet)
    }

    /// The templates found, for a job off the update thread.
    pub(crate) fn set(&self) -> &TemplateSet {
        &self.set
    }

    /// The frame and title block of a sheet that names no template, or a
    /// missing one: [`Template::standard`].
    pub fn default_template() -> Template {
        Template::standard()
    }

    /// Whether `id` names nothing and is said now: true once per id per
    /// session, and only after the listing of the folders in view landed.
    /// Asking again for the same id and listing is free.
    pub(crate) fn take_missing_note(&mut self, id: &str) -> bool {
        if self.roots.is_none() || self.landed != self.generation {
            return false;
        }
        let checked = (self.missing_checked.as_ref())
            .is_some_and(|(seen, landed)| seen == id && *landed == self.landed);
        if checked {
            return false;
        }
        self.missing_checked = Some((id.to_string(), self.landed));
        matches!(self.set.resolve(id), ResolvedTemplate::Missing)
            && self.missing_said.insert(id.to_string())
    }

    /// What Page Options ▸ Template shows for `sheet`.
    pub(crate) fn facts(&self, sheet: Option<&SchematicSheet>) -> PageTemplateFacts {
        PageTemplateFacts {
            current: sheet.and_then(|sheet| sheet.page_template.clone()),
            groups: Arc::clone(&self.groups),
        }
    }

    /// The generation of the listing in hand: it moves whenever the
    /// templates found may have changed.
    pub(crate) fn landed_generation(&self) -> u64 {
        self.landed
    }

    /// Whether the last listing read exactly `roots`.
    pub(crate) fn is_listed_for(&self, roots: &[FrameRoot]) -> bool {
        self.roots.as_deref() == Some(roots)
    }

    /// A listing of `roots` starts: its generation.
    pub(crate) fn begin_listing(&mut self, roots: Vec<FrameRoot>) -> u64 {
        self.roots = Some(roots);
        self.generation += 1;
        self.generation
    }

    /// Take the listing of `generation`, unless a newer one started.
    pub(crate) fn take_listing(
        &mut self,
        generation: u64,
        listing: &FrameListing,
    ) -> Option<TakenListing> {
        if generation != self.generation {
            return None;
        }
        let set = TemplateSet::new(listing.templates.clone());
        let set_changed = set != self.set;
        self.set = set;
        self.groups = Arc::new(menu_groups(self.set.templates()));
        self.landed = generation;
        let new_problems = (listing.problems.iter())
            .filter(|problem| !self.reported.contains(*problem))
            .cloned()
            .collect();
        self.reported = listing.problems.iter().cloned().collect();
        Some(TakenListing {
            new_problems,
            set_changed,
        })
    }
}

/// What taking a listing changed.
pub(crate) struct TakenListing {
    /// The problems the last listing did not have, to be said now.
    pub new_problems: Vec<FrameProblem>,
    /// Whether the templates found differ from the last listing's, which
    /// moves the frames the layout rules read (#3665).
    pub set_changed: bool,
}

/// The name a menu row shows: the template's display name, else its id.
fn row_of(template: &Template) -> PageTemplateRow {
    let name = template.display_name.trim();
    PageTemplateRow {
        id: template.id.0.clone(),
        name: if name.is_empty() {
            template.id.0.clone()
        } else {
            name.to_string()
        },
    }
}

/// The menu's groups: the built-ins a user template does not hide, the
/// libraries' (one group, or one per library when more than one library has
/// templates), then the project's. An empty user group is left out.
pub(crate) fn menu_groups(templates: &[UserTemplate]) -> Vec<PageTemplateGroup> {
    let hidden: HashSet<&str> = templates
        .iter()
        .map(|user| user.template.id.0.as_str())
        .collect();
    let builtins = all_builtin_ids()
        .iter()
        .filter(|id| !hidden.contains(id.0.as_str()))
        .filter_map(load_builtin)
        .map(|template| row_of(&template))
        .collect();
    let mut groups = vec![PageTemplateGroup {
        kind: PageTemplateGroupKind::BuiltIn,
        rows: builtins,
    }];
    let mut libraries: Vec<&str> = Vec::new();
    for user in templates {
        if let TemplateOrigin::Library(name) = &user.origin
            && !libraries.contains(&name.as_str())
        {
            libraries.push(name);
        }
    }
    let rows_of = |origin: &TemplateOrigin| -> Vec<PageTemplateRow> {
        (templates.iter())
            .filter(|user| &user.origin == origin)
            .map(|user| row_of(&user.template))
            .collect()
    };
    if let [only] = libraries.as_slice() {
        groups.push(PageTemplateGroup {
            kind: PageTemplateGroupKind::Library(None),
            rows: rows_of(&TemplateOrigin::Library((*only).to_string())),
        });
    } else {
        groups.extend(libraries.iter().map(|name| PageTemplateGroup {
            kind: PageTemplateGroupKind::Library(Some((*name).to_string())),
            rows: rows_of(&TemplateOrigin::Library((*name).to_string())),
        }));
    }
    let project = rows_of(&TemplateOrigin::Project);
    if !project.is_empty() {
        groups.push(PageTemplateGroup {
            kind: PageTemplateGroupKind::Project,
            rows: project,
        });
    }
    groups
}
