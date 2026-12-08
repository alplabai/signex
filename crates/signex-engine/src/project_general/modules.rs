//! The project's modules as one edit leaves them (#3666): one step on the
//! project's General history. The edits and the checks that refuse one live
//! in `signex-types` (`ProjectLayout`).

use signex_types::project::{LayoutProblem, ProjectData, ProjectLayout};

/// Store `layout` as the project's modules; an empty one stores none, so the
/// project saves without a `layout` key.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectModulesCommand {
    pub layout: ProjectLayout,
}

impl ProjectModulesCommand {
    /// Apply to `data`. A module set that breaks ownership changes nothing.
    pub fn apply(&self, data: &mut ProjectData) -> Result<(), LayoutProblem> {
        self.layout.check()?;
        data.layout = (!self.layout.is_empty()).then(|| self.layout.clone());
        Ok(())
    }
}
