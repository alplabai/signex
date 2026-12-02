//! The template picker of New Project (Start from: Template) and of New
//! Schematic from template (#3150, mockup row 216): the templates
//! `list_templates` lists, read off the update thread and grouped into
//! cards, and the card picked. Nothing is written here: Create reads the
//! picked template as the `template=` operand of the commands does.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_types::reuse::{ReuseEntry, ReuseKind, ReuseListing, ReuseScope};

use crate::app::Message;

/// What the picked template makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateFor {
    Project,
    Sheet,
}

impl TemplateFor {
    /// The kind of store entry this picker lists.
    pub const fn kind(self) -> ReuseKind {
        match self {
            Self::Project => ReuseKind::ProjectTemplate,
            Self::Sheet => ReuseKind::SheetTemplate,
        }
    }
}

/// A group of cards, in the order the picker draws them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateGroupKind {
    /// The blank project or sheet, always first.
    BuiltIn,
    /// The sheet templates of the project the sheet goes into.
    Project,
    /// The templates of the user's library.
    Library,
}

/// One card: a template on disk, or (`file: None`) the blank built-in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateCard {
    pub name: String,
    /// The template's `.snxsch`, or a project template's folder.
    pub file: Option<PathBuf>,
}

/// The cards of one group; an empty group still draws its caption.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateGroup {
    pub kind: TemplateGroupKind,
    pub cards: Vec<TemplateCard>,
}

/// What happened in a template picker.
#[derive(Debug, Clone)]
pub enum TemplatePickerMsg {
    /// The template folders were read.
    Listed(Arc<ReuseListing>),
    /// A card was picked: a template's file, or `None` for the blank one.
    Picked(Option<PathBuf>),
}

/// The picker's state: the listing once read and the card picked.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplatePicker {
    pub(crate) target: TemplateFor,
    /// `None` while the folders are being read.
    pub(crate) listing: Option<Arc<ReuseListing>>,
    /// The picked template; `None` is the blank built-in.
    pub(crate) picked: Option<PathBuf>,
}

impl TemplatePicker {
    /// A picker on the blank built-in, its folders not read yet.
    pub(crate) fn new(target: TemplateFor) -> Self {
        Self {
            target,
            listing: None,
            picked: None,
        }
    }

    pub(crate) fn apply(&mut self, msg: TemplatePickerMsg) {
        match msg {
            TemplatePickerMsg::Listed(listing) => {
                // A pick the new listing no longer holds falls back to blank.
                if let Some(picked) = &self.picked
                    && !self.entries_in(&listing).any(|entry| &entry.file == picked)
                {
                    self.picked = None;
                }
                self.listing = Some(listing);
            }
            TemplatePickerMsg::Picked(file) => self.picked = file,
        }
    }

    pub(crate) fn is_listed(&self) -> bool {
        self.listing.is_some()
    }

    /// The template Create uses; `None` makes the blank project or sheet.
    pub(crate) fn chosen(&self) -> Option<&Path> {
        self.picked.as_deref()
    }

    /// The entry of the picked card, `None` on the blank one.
    pub(crate) fn picked_entry(&self) -> Option<&ReuseEntry> {
        let picked = self.picked.as_ref()?;
        let listing = self.listing.as_deref()?;
        self.entries_in(listing).find(|entry| &entry.file == picked)
    }

    /// What could not be read, each with why.
    pub(crate) fn unreadable(&self) -> &[String] {
        self.listing
            .as_deref()
            .map_or(&[], |listing| listing.unreadable.as_slice())
    }

    fn entries_in<'a>(&self, listing: &'a ReuseListing) -> impl Iterator<Item = &'a ReuseEntry> {
        listing.of_kind(self.target.kind())
    }

    /// The groups the picker draws: the blank built-in first, then this
    /// project's sheet templates (sheet picker only), then the library's.
    /// The project and library groups are empty until the folders are read.
    pub(crate) fn groups(&self, blank_name: &str) -> Vec<TemplateGroup> {
        let built_in = TemplateGroup {
            kind: TemplateGroupKind::BuiltIn,
            cards: vec![TemplateCard {
                name: blank_name.to_string(),
                file: None,
            }],
        };
        let of_scope = |scope: ReuseScope| -> Vec<TemplateCard> {
            self.listing
                .as_deref()
                .map(|listing| {
                    self.entries_in(listing)
                        .filter(|entry| entry.scope == scope)
                        .map(|entry| TemplateCard {
                            name: entry.name.clone(),
                            file: Some(entry.file.clone()),
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut groups = vec![built_in];
        if self.target == TemplateFor::Sheet {
            groups.push(TemplateGroup {
                kind: TemplateGroupKind::Project,
                cards: of_scope(ReuseScope::Project),
            });
        }
        groups.push(TemplateGroup {
            kind: TemplateGroupKind::Library,
            cards: of_scope(ReuseScope::Library),
        });
        groups
    }
}

impl crate::app::Signex {
    /// The folders a picker reads: the library's, and for a sheet the
    /// folder of `project` too. A project template lives in the library
    /// only (`ReuseKind::kept_in`).
    pub(crate) fn template_roots(
        &self,
        target: TemplateFor,
        project: Option<crate::app::state::ProjectId>,
    ) -> Vec<(ReuseScope, PathBuf)> {
        let project_dir = match target {
            TemplateFor::Project => None,
            TemplateFor::Sheet => project
                .and_then(|id| self.document_state.project_by_id(id))
                .map(|loaded| loaded.dir().to_path_buf()),
        };
        let library = super::user_library_root();
        project_dir
            .map(|dir| (ReuseScope::Project, dir))
            .into_iter()
            .chain(library.map(|dir| (ReuseScope::Library, dir)))
            .collect()
    }
}

/// Read the `target`'s templates under `roots` off the update thread;
/// `wrap` routes the listing back to the dialog that asked.
pub(crate) fn list_templates_task(
    roots: Vec<(ReuseScope, PathBuf)>,
    target: TemplateFor,
    wrap: impl Fn(TemplatePickerMsg) -> Message + Send + 'static,
) -> Task<Message> {
    let kinds = vec![target.kind()];
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || signex_types::reuse::list(&roots, &kinds))
                .await
                .unwrap_or_else(|error| ReuseListing {
                    unreadable: vec![format!("the listing did not finish: {error}")],
                    ..ReuseListing::default()
                })
        },
        move |listing| wrap(TemplatePickerMsg::Listed(Arc::new(listing))),
    )
}
