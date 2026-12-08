//! Edits of the project's modules (#3666). A part belongs to one module:
//! adding it to a module moves it out of the one that had it, and the edit
//! says which parts moved from where. A module's id is made once, from its
//! title, and never changes with a rename.

use std::collections::BTreeSet;

use serde::Serialize;

use super::UnknownJson;
use super::layout::{Module, ProjectLayout};
use super::layout_edit::LayoutEditProblem;

/// A part an edit took out of another module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MovedPart {
    pub part: String,
    /// The id of the module that had it.
    pub from: String,
    /// It was that module's core, which is cleared.
    pub was_core: bool,
}

/// The designators of a `members` text: comma separated, trimmed, each once.
pub fn member_list(text: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    text.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty() && seen.insert(*part))
        .map(str::to_string)
        .collect()
}

impl ProjectLayout {
    /// The module with id `id`.
    pub fn module(&self, id: &str) -> Option<&Module> {
        self.modules.iter().find(|module| module.id == id)
    }

    /// Add a module titled `title` holding `members`, with `core` one of
    /// them. Every member must be a part of the project (`parts`); one in
    /// another module moves. Answers the new id and the parts that moved.
    pub fn create_module(
        &mut self,
        title: &str,
        members: &[String],
        core: Option<&str>,
        parts: &BTreeSet<String>,
    ) -> Result<(String, Vec<MovedPart>), LayoutEditProblem> {
        let title = title.trim();
        if title.is_empty() {
            return Err(LayoutEditProblem::NoTitle);
        }
        let members = checked_members(members, parts)?;
        let id = self.fresh_id(title);
        let core = core.map(str::trim).filter(|core| !core.is_empty());
        if let Some(core) = core
            && !members.iter().any(|member| member == core)
        {
            return Err(LayoutEditProblem::CoreNotMember {
                id,
                core: core.to_string(),
            });
        }
        let moved = self.take_parts(&members, &id);
        self.modules.push(Module {
            id: id.clone(),
            title: title.to_string(),
            core: core.map(str::to_string),
            members,
            unknown: UnknownJson::default(),
        });
        Ok((id, moved))
    }

    /// Give module `id` the title `title`; its id stays.
    pub fn rename_module(&mut self, id: &str, title: &str) -> Result<(), LayoutEditProblem> {
        let title = title.trim();
        if title.is_empty() {
            return Err(LayoutEditProblem::NoTitle);
        }
        self.module_mut(id)?.title = title.to_string();
        Ok(())
    }

    /// Make `core` the core of module `id`, or clear it with `None`.
    pub fn set_module_core(
        &mut self,
        id: &str,
        core: Option<&str>,
    ) -> Result<(), LayoutEditProblem> {
        let module = self.module_mut(id)?;
        if let Some(core) = core
            && !module.members.iter().any(|member| member == core)
        {
            return Err(LayoutEditProblem::CoreNotMember {
                id: id.to_string(),
                core: core.to_string(),
            });
        }
        module.core = core.map(str::to_string);
        Ok(())
    }

    /// Add `members` to module `id`; a part in another module moves.
    /// Answers the parts that moved.
    pub fn add_module_members(
        &mut self,
        id: &str,
        members: &[String],
        parts: &BTreeSet<String>,
    ) -> Result<Vec<MovedPart>, LayoutEditProblem> {
        self.module_mut(id)?;
        let members = checked_members(members, parts)?;
        let moved = self.take_parts(&members, id);
        let module = self.module_mut(id)?;
        for member in members {
            if !module.members.contains(&member) {
                module.members.push(member);
            }
        }
        Ok(moved)
    }

    /// Take `members` out of module `id`; each must be one of its members.
    /// Taking out its core clears the core.
    pub fn remove_module_members(
        &mut self,
        id: &str,
        members: &[String],
    ) -> Result<(), LayoutEditProblem> {
        if members.is_empty() {
            return Err(LayoutEditProblem::NoMembers);
        }
        let module = self.module_mut(id)?;
        if let Some(part) = members.iter().find(|part| !module.members.contains(part)) {
            return Err(LayoutEditProblem::NotMember {
                id: id.to_string(),
                part: part.clone(),
            });
        }
        module.members.retain(|member| !members.contains(member));
        if module
            .core
            .as_ref()
            .is_some_and(|core| members.contains(core))
        {
            module.core = None;
        }
        Ok(())
    }

    /// Delete module `id`; its parts belong to no module then.
    pub fn delete_module(&mut self, id: &str) -> Result<(), LayoutEditProblem> {
        self.module_mut(id)?;
        self.modules.retain(|module| module.id != id);
        Ok(())
    }

    fn module_mut(&mut self, id: &str) -> Result<&mut Module, LayoutEditProblem> {
        self.modules
            .iter_mut()
            .find(|module| module.id == id)
            .ok_or_else(|| LayoutEditProblem::UnknownModule { id: id.to_string() })
    }

    /// Take `parts` out of every module but `keep`, clearing a core taken.
    fn take_parts(&mut self, parts: &[String], keep: &str) -> Vec<MovedPart> {
        let mut moved = Vec::new();
        for module in self.modules.iter_mut().filter(|module| module.id != keep) {
            for part in parts.iter().filter(|part| module.members.contains(part)) {
                let was_core = module.core.as_ref() == Some(part);
                if was_core {
                    module.core = None;
                }
                moved.push(MovedPart {
                    part: part.clone(),
                    from: module.id.clone(),
                    was_core,
                });
            }
            module.members.retain(|member| !parts.contains(member));
        }
        moved
    }

    /// A short id from `title` (lower-case letters and digits, `_` between
    /// words), made unique with `_2`, `_3`, ...
    fn fresh_id(&self, title: &str) -> String {
        let mut slug = String::new();
        for c in title.chars() {
            if c.is_ascii_alphanumeric() {
                slug.push(c.to_ascii_lowercase());
            } else if !slug.is_empty() && !slug.ends_with('_') {
                slug.push('_');
            }
        }
        let slug = match slug.trim_end_matches('_') {
            "" => "module".to_string(),
            trimmed => trimmed.to_string(),
        };
        let taken = |id: &str| self.modules.iter().any(|module| module.id == id);
        if !taken(&slug) {
            return slug;
        }
        (2..)
            .map(|n| format!("{slug}_{n}"))
            .find(|id| !taken(id))
            .unwrap_or_else(|| slug.clone())
    }
}

/// `members` when it names at least one part and every one is a part of
/// the project.
fn checked_members(
    members: &[String],
    parts: &BTreeSet<String>,
) -> Result<Vec<String>, LayoutEditProblem> {
    if members.is_empty() {
        return Err(LayoutEditProblem::NoMembers);
    }
    if let Some(part) = members.iter().find(|part| !parts.contains(*part)) {
        return Err(LayoutEditProblem::UnknownPart { part: part.clone() });
    }
    Ok(members.to_vec())
}
