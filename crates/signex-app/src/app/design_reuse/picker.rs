//! The template picker of New Project (Start from: Template) and of New
//! Schematic from template (#3150, #3456, mockup row 216): the templates of
//! the project, the user's library and the open libraries, read off the
//! update thread with their facts and grouped into cards, the search over
//! them and the card picked. Nothing is written here: Create reads the
//! picked template as the `template=` operand of the commands does; Save
//! current as template… is `save_template.rs`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_types::reuse::{ReuseEntry, ReuseKind, ReuseListing, ReuseScope};

use super::template_read::{TemplateFacts, TemplateRead, TemplateRoot, read_templates};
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
    /// The templates of the open libraries and the user's library.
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
    /// The template folders were read with each template's facts.
    Read(Arc<TemplateRead>),
    /// A card was picked: a template's file, or `None` for the blank one.
    Picked(Option<PathBuf>),
    /// The search text changed.
    SearchEdited(String),
    /// Save current as template… was pressed (#3456).
    SaveCurrentRequested,
    /// The save finished: the template's name, or why it was not saved.
    Saved(Result<String, String>),
}

/// Save current as template… waiting for the read of the folders it
/// started (#3756).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SaveAfterRead {
    /// The number of that read among the picker's reads started.
    read: u64,
    /// Every entry the reads that landed since listed, so an older read
    /// landing after it cannot hide a file it found.
    seen: Vec<ReuseEntry>,
}

/// The picker's state: the listing once read, the facts of each template,
/// the search text and the card picked.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplatePicker {
    pub(crate) target: TemplateFor,
    /// `None` while the folders are being read.
    pub(crate) listing: Option<Arc<ReuseListing>>,
    /// Each listed template's facts, by its file.
    pub(crate) facts: HashMap<PathBuf, TemplateFacts>,
    /// Cards whose name holds this text show, without case; empty shows all.
    pub(crate) query: String,
    /// The picked template; `None` is the blank built-in.
    pub(crate) picked: Option<PathBuf>,
    /// The reads of the folders started for this picker, and how many of
    /// them landed (#3756).
    reads_started: u64,
    reads_landed: u64,
    /// Save current as template…, while it waits for its own read.
    save_after: Option<SaveAfterRead>,
}

impl TemplatePicker {
    /// A picker on the blank built-in, its folders not read yet.
    pub(crate) fn new(target: TemplateFor) -> Self {
        Self {
            target,
            listing: None,
            facts: HashMap::new(),
            query: String::new(),
            picked: None,
            reads_started: 0,
            reads_landed: 0,
            save_after: None,
        }
    }

    /// A read of the folders started; its number among the picker's reads.
    pub(crate) fn read_started(&mut self) -> u64 {
        self.reads_started += 1;
        self.reads_started
    }

    /// Save current as template… waits for read number `read` (#3756).
    pub(crate) fn save_after_read(&mut self, read: u64) {
        self.save_after = Some(SaveAfterRead {
            read,
            seen: Vec::new(),
        });
    }

    /// Whether the save waiting on a read may run now: every read up to its
    /// own landed. The listing it runs on is then every entry those reads
    /// listed since it was pressed, the newest read's included.
    pub(crate) fn take_save_ready(&mut self) -> bool {
        let ready = self
            .save_after
            .as_ref()
            .is_some_and(|save| self.reads_landed >= save.read);
        if !ready {
            return false;
        }
        let Some(save) = self.save_after.take() else {
            return false;
        };
        let mut entries: Vec<ReuseEntry> = Vec::new();
        for entry in save.seen {
            if !entries.iter().any(|kept| kept.file == entry.file) {
                entries.push(entry);
            }
        }
        let unreadable = self
            .listing
            .as_ref()
            .map(|listing| listing.unreadable.clone())
            .unwrap_or_default();
        self.take_listing(Arc::new(ReuseListing {
            entries,
            unreadable,
        }));
        true
    }

    /// Apply what the picker itself answers; Save current as template… and
    /// its result are the dialog's (`Signex::template_picker_message`).
    pub(crate) fn apply(&mut self, msg: TemplatePickerMsg) {
        match msg {
            TemplatePickerMsg::Listed(listing) => self.take_listing(listing),
            TemplatePickerMsg::Read(read) => {
                self.reads_landed += 1;
                if let Some(save) = &mut self.save_after {
                    save.seen.extend(read.listing.entries.iter().cloned());
                }
                self.facts = read.facts.clone();
                self.take_listing(Arc::new(read.listing.clone()));
            }
            TemplatePickerMsg::Picked(file) => self.picked = file,
            TemplatePickerMsg::SearchEdited(query) => self.query = query,
            TemplatePickerMsg::SaveCurrentRequested | TemplatePickerMsg::Saved(_) => {}
        }
    }

    fn take_listing(&mut self, listing: Arc<ReuseListing>) {
        // A pick the new listing no longer holds falls back to blank.
        if let Some(picked) = &self.picked
            && !self.entries_in(&listing).any(|entry| &entry.file == picked)
        {
            self.picked = None;
        }
        self.listing = Some(listing);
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

    /// The facts of the template at `file`, once read.
    pub(crate) fn facts_of(&self, file: &Path) -> Option<&TemplateFacts> {
        self.facts.get(file)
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

    /// Whether a card named `name` shows under the search text.
    fn shows(&self, name: &str) -> bool {
        let query = self.query.trim().to_lowercase();
        query.is_empty() || name.to_lowercase().contains(&query)
    }

    /// The groups the picker draws: the blank built-in first, then this
    /// project's sheet templates (sheet picker only), then the libraries'.
    /// The project and library groups are empty until the folders are read;
    /// a search leaves only the cards whose name holds its text.
    pub(crate) fn groups(&self, blank_name: &str) -> Vec<TemplateGroup> {
        let blank = TemplateCard {
            name: blank_name.to_string(),
            file: None,
        };
        let built_in = TemplateGroup {
            kind: TemplateGroupKind::BuiltIn,
            cards: self
                .shows(blank_name)
                .then_some(blank)
                .into_iter()
                .collect(),
        };
        let of_scope = |scope: ReuseScope| -> Vec<TemplateCard> {
            self.listing
                .as_deref()
                .map(|listing| {
                    self.entries_in(listing)
                        .filter(|entry| entry.scope == scope && self.shows(&entry.name))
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
    /// The folders a picker reads: for a sheet the folder of `project`, then
    /// the user's library and each open library's folder (#3456). A project
    /// template lives in a library only (`ReuseKind::kept_in`).
    pub(crate) fn template_roots(
        &self,
        target: TemplateFor,
        project: Option<crate::app::state::ProjectId>,
    ) -> Vec<TemplateRoot> {
        let project_dir = match target {
            TemplateFor::Project => None,
            TemplateFor::Sheet => project
                .and_then(|id| self.document_state.project_by_id(id))
                .map(|loaded| loaded.dir().to_path_buf()),
        };
        let user = super::user_library_root().map(|root| TemplateRoot {
            scope: ReuseScope::Library,
            root,
            library: None,
        });
        let open = self.library.open_libraries.iter().filter_map(|library| {
            Some(TemplateRoot {
                scope: ReuseScope::Library,
                root: library.root_dir()?.to_path_buf(),
                library: Some(library.display_name.clone()),
            })
        });
        project_dir
            .map(|root| TemplateRoot {
                scope: ReuseScope::Project,
                root,
                library: None,
            })
            .into_iter()
            .chain(user)
            .chain(open)
            .collect()
    }
}

/// Read the `target`'s templates under `roots` with their facts off the
/// update thread; `wrap` routes the result back to the dialog that asked.
pub(crate) fn list_templates_task(
    roots: Vec<TemplateRoot>,
    target: TemplateFor,
    wrap: impl Fn(TemplatePickerMsg) -> Message + Send + 'static,
) -> Task<Message> {
    let kind = target.kind();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || read_templates(&roots, kind))
                .await
                .unwrap_or_else(|error| TemplateRead {
                    listing: ReuseListing {
                        unreadable: vec![format!("the listing did not finish: {error}")],
                        ..ReuseListing::default()
                    },
                    ..TemplateRead::default()
                })
        },
        move |read| wrap(TemplatePickerMsg::Read(Arc::new(read))),
    )
}
