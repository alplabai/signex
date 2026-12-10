//! Save current as template… in the template pickers (#3456, mockup row
//! 216). New Project's saves the project in view as a project template of
//! the user's library, named after the project, copied from its saved
//! files (its `.snxprj`, listed sheets and board). New Schematic from
//! template's saves the sheet in view of that project as a sheet template of
//! the project, named after the sheet, as it shows (unsaved edits
//! included). Nothing is replaced: a name already taken is refused. The
//! write runs off the update thread; the picker is read again after it.

use std::io::Write;
use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{ids, t};
use signex_types::reuse::ReuseKind;
use signex_types::schematic::SchematicSheet;

use super::picker::{TemplatePicker, TemplatePickerMsg, list_templates_task};
use crate::app::handlers::dock::project_navigation::add_io::{create_noclobber, on_blocking_pool};
use crate::app::new_project::NewProjectMsg;
use crate::app::{DocumentSetupMsg, Message, Signex, TabKind};

/// The dialog a template picker sits in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PickerOwner {
    NewProject,
    DocumentSetup,
}

impl PickerOwner {
    fn wrap(self) -> fn(TemplatePickerMsg) -> Message {
        match self {
            Self::NewProject => |msg| Message::from(NewProjectMsg::Template(msg)),
            Self::DocumentSetup => |msg| Message::from(DocumentSetupMsg::Template(msg)),
        }
    }
}

/// A read of a picker's template folders: the picker, and whether Save
/// current as template… waits for this very read (#3756).
#[derive(Debug, Clone, Copy)]
struct PickerRead {
    owner: PickerOwner,
    then_save: bool,
}

impl PickerRead {
    /// Where the read lands: the save's own read as `ReadForSave`, so an
    /// older read still in flight cannot start the save.
    fn wrap(self) -> fn(TemplatePickerMsg) -> Message {
        match (self.owner, self.then_save) {
            (owner, false) => owner.wrap(),
            (PickerOwner::NewProject, true) => {
                |msg| Message::from(NewProjectMsg::Template(msg.for_save()))
            }
            (PickerOwner::DocumentSetup, true) => {
                |msg| Message::from(DocumentSetupMsg::Template(msg.for_save()))
            }
        }
    }
}

/// What Save current as template… writes.
#[derive(Debug, Clone)]
pub(crate) enum TemplateSave {
    /// The saved project `file` copied into the template folder `into`.
    Project {
        file: PathBuf,
        into: PathBuf,
        name: String,
    },
    /// `sheet` written as the sheet template `file`.
    Sheet {
        sheet: Box<SchematicSheet>,
        file: PathBuf,
        name: String,
    },
}

impl TemplateSave {
    /// Write it. Blocking. Answers the template's name.
    pub(crate) fn write(self) -> Result<String, String> {
        match self {
            Self::Project { file, into, name } => {
                copy_project(&file, &into)?;
                Ok(name)
            }
            Self::Sheet { sheet, file, name } => {
                let text = signex_types::format::SnxSchematic::new(*sheet)
                    .write_string()
                    .map_err(|error| format!("{}: {error}", file.display()))?;
                if let Some(dir) = file.parent() {
                    std::fs::create_dir_all(dir)
                        .map_err(|error| format!("{}: {error}", dir.display()))?;
                }
                create_noclobber(&file, |out| out.write_all(text.as_bytes())).map_err(|error| {
                    if error.kind() == std::io::ErrorKind::AlreadyExists {
                        format!("a sheet template named `{name}` exists")
                    } else {
                        format!("{}: {error}", file.display())
                    }
                })?;
                Ok(name)
            }
        }
    }
}

/// Copy the saved project `file`, the sheets it lists and its board into
/// the new folder `into`, under their names. A folder already there is
/// refused; a copy that fails takes back what it made.
pub(crate) fn copy_project(file: &Path, into: &Path) -> Result<(), String> {
    let data = signex_types::project::parse_project(file)
        .map_err(|error| format!("{}: {error}", file.display()))?;
    let from = file
        .parent()
        .ok_or_else(|| format!("{} has no folder", file.display()))?;
    if let Some(parent) = into.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    std::fs::create_dir(into).map_err(|error| {
        if error.kind() == std::io::ErrorKind::AlreadyExists {
            format!("a project template named `{}` exists", folder_name(into))
        } else {
            format!("{}: {error}", into.display())
        }
    })?;
    let mut names: Vec<String> = file
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .into_iter()
        .collect();
    names.extend(data.sheets.iter().map(|sheet| sheet.filename.clone()));
    names.extend(data.pcb_file.iter().cloned());
    // The files written and every folder a sheet goes in, so a failure takes
    // back the ones made.
    let mut made = super::Made::default();
    let copied = names.iter().try_for_each(|name| {
        let source = super::store::inside(from, name)?;
        let target = super::store::inside(into, name)?;
        let bytes =
            std::fs::read(&source).map_err(|error| format!("{}: {error}", source.display()))?;
        if let Some(dir) = target.parent() {
            made.asked_for(dir);
            std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        }
        create_noclobber(&target, |out| out.write_all(&bytes))
            .map_err(|error| format!("{}: {error}", target.display()))?;
        made.push(target);
        Ok::<(), String>(())
    });
    if let Err(why) = copied {
        take_back(&made, into);
        return Err(why);
    }
    Ok(())
}

/// Remove the files a failed copy `made`, then the subfolders it made inside
/// its folder `into`, deepest first, and `into` itself; a folder is left when
/// anything else is in it. Best effort, each failure said.
fn take_back(made: &super::Made, into: &Path) {
    for path in made.files() {
        if let Err(error) = std::fs::remove_file(path) {
            crate::diagnostics::log_warning(format!(
                "Save as template: could not remove {} after a failure: {error}",
                path.display()
            ));
        }
    }
    // `into` is new, so every folder inside it is this copy's (#3519).
    let subfolders = made.subfolders_within(into);
    for into in subfolders.iter().map(PathBuf::as_path).chain([into]) {
        if let Err(error) = std::fs::remove_dir(into) {
            crate::diagnostics::log_warning(format!(
                "Save as template: could not remove {} after a failure: {error}",
                into.display()
            ));
        }
    }
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

impl Signex {
    fn template_picker_mut(&mut self, owner: PickerOwner) -> Option<&mut TemplatePicker> {
        match owner {
            PickerOwner::NewProject => self.ui_state.new_project.as_mut().map(|s| &mut s.templates),
            PickerOwner::DocumentSetup => self
                .ui_state
                .document_setup
                .as_mut()
                .and_then(|s| s.templates.as_mut()),
        }
    }

    /// A message of `owner`'s template picker: Save current as template…
    /// and its result here, the rest to the picker.
    pub(crate) fn template_picker_message(
        &mut self,
        owner: PickerOwner,
        msg: TemplatePickerMsg,
    ) -> Task<Message> {
        match msg {
            // The folders are read again first, so the save sees a template
            // made outside the app since the picker listed them (#3756).
            TemplatePickerMsg::SaveCurrentRequested => self.relist_templates(owner, true),
            TemplatePickerMsg::ReadForSave(read) => {
                let Some(picker) = self.template_picker_mut(owner) else {
                    return Task::none();
                };
                picker.apply(TemplatePickerMsg::Read(read));
                self.save_current_as_template(owner)
            }
            TemplatePickerMsg::Saved(result) => {
                let i18n = &self.ui_state.i18n;
                match result {
                    Ok(name) => crate::diagnostics::log_info(
                        t!(i18n, ids::SETUP_TEMPLATE_SAVED, "name" => name).into_string(),
                    ),
                    Err(why) => crate::diagnostics::log_warning(
                        t!(i18n, ids::SETUP_TEMPLATE_SAVE_FAILED, "why" => why).into_string(),
                    ),
                }
                self.relist_templates(owner, false)
            }
            other => {
                if let Some(picker) = self.template_picker_mut(owner) {
                    picker.apply(other);
                }
                Task::none()
            }
        }
    }

    /// Read `owner`'s template folders again; `then_save` runs Save current
    /// as template… on that read when it lands.
    fn relist_templates(&mut self, owner: PickerOwner, then_save: bool) -> Task<Message> {
        let project = match owner {
            PickerOwner::NewProject => None,
            PickerOwner::DocumentSetup => self.ui_state.document_setup.as_ref().map(|s| s.project),
        };
        let Some(target) = self.template_picker_mut(owner).map(|picker| picker.target) else {
            return Task::none();
        };
        let roots = self.template_roots(target, project);
        // The read's route: `owner` is the picker and the save waiting on it.
        let owner = PickerRead { owner, then_save };
        list_templates_task(roots, target, owner.wrap())
    }

    /// What Save current as template… in `owner`'s dialog would write;
    /// `None` greys the button: no project in view (New Project), or no
    /// sheet of the dialog's project in view (New Schematic from template),
    /// or a name that cannot name a template.
    pub(crate) fn template_save(&self, owner: PickerOwner) -> Option<TemplateSave> {
        let docs = &self.document_state;
        match owner {
            PickerOwner::NewProject => {
                let (file, name) = self.project_to_save_as_template()?;
                let into =
                    ReuseKind::ProjectTemplate.entry_path(&super::user_library_root()?, &name);
                Some(TemplateSave::Project { file, into, name })
            }
            PickerOwner::DocumentSetup => {
                let (path, file, name) = self.sheet_to_save_as_template()?;
                let sheet = docs.engines.get(&path)?.document().clone();
                Some(TemplateSave::Sheet {
                    sheet: Box::new(sheet),
                    file,
                    name,
                })
            }
        }
    }

    /// Whether Save current as template… in `owner`'s dialog has something
    /// to save. Copies nothing: the view asks it.
    pub(crate) fn can_save_template(&self, owner: PickerOwner) -> bool {
        match owner {
            PickerOwner::NewProject => {
                self.project_to_save_as_template().is_some() && super::user_library_root().is_some()
            }
            PickerOwner::DocumentSetup => self
                .sheet_to_save_as_template()
                .is_some_and(|(path, _, _)| self.document_state.engines.contains_key(&path)),
        }
    }

    /// The saved project file of the project in view and the template name
    /// it gives.
    fn project_to_save_as_template(&self) -> Option<(PathBuf, String)> {
        let project = self.document_state.project_by_id(self.project_in_view()?)?;
        let name = super::checked_name(&project.data.name, "project template").ok()?;
        Some((project.path.clone(), name))
    }

    /// The sheet in view when it belongs to the New Schematic from template
    /// dialog's project: its path, the template file it is saved as (the
    /// one of that name the picker lists, its extension in any case, #3756)
    /// and the template's name.
    fn sheet_to_save_as_template(&self) -> Option<(PathBuf, PathBuf, String)> {
        let docs = &self.document_state;
        let state = self.ui_state.document_setup.as_ref()?;
        let tab = docs.tabs.get(docs.active_tab)?;
        if !matches!(tab.kind, TabKind::Schematic) {
            return None;
        }
        let project = docs.document_project(&tab.path)?;
        if project.id != state.project {
            return None;
        }
        let stem = tab.path.file_stem()?.to_str()?;
        let name = super::checked_name(stem, "sheet template").ok()?;
        let entry = ReuseKind::SheetTemplate.entry_path(project.dir(), &name);
        let file = match state.templates.as_ref().and_then(|t| t.listing.as_deref()) {
            Some(listing) => listing.file_of(ReuseKind::SheetTemplate, &entry),
            None => entry,
        };
        Some((tab.path.clone(), file, name))
    }

    fn save_current_as_template(&mut self, owner: PickerOwner) -> Task<Message> {
        let Some(save) = self.template_save(owner) else {
            return Task::none();
        };
        let wrap = owner.wrap();
        Task::perform(
            async move { on_blocking_pool(move || save.write()).await },
            move |result| wrap(TemplatePickerMsg::Saved(result)),
        )
    }
}
