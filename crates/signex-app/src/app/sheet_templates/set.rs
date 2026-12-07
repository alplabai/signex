//! The user frame templates of the last listing, shared with the jobs that
//! run off the update thread, and the template a sheet draws with (#3510).
//! The canvas, the cross references, the PDF and the print preview all ask
//! [`TemplateSet::for_sheet`], so they never disagree.

use std::borrow::Cow;
use std::sync::Arc;

use signex_output::template::{Template, TemplateId, load_builtin, sheet_frame};
use signex_types::schematic::SchematicSheet;

use super::{ResolvedTemplate, UserTemplate};

/// The user templates, each id once, Project first, then the libraries in
/// open order. Cloned cheaply into a job.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TemplateSet(Arc<Vec<UserTemplate>>);

impl TemplateSet {
    pub(crate) fn new(templates: Vec<UserTemplate>) -> Self {
        Self(Arc::new(templates))
    }

    pub(super) fn templates(&self) -> &[UserTemplate] {
        &self.0
    }

    /// The template `id` names: a user template first (Project, then the
    /// libraries), then a built-in, else [`ResolvedTemplate::Missing`].
    pub fn resolve(&self, id: &str) -> ResolvedTemplate<'_> {
        if let Some(user) = self.user_template(id) {
            return ResolvedTemplate::User(user);
        }
        match load_builtin(&TemplateId::from(id)) {
            Some(template) => ResolvedTemplate::Builtin(Box::new(template)),
            None => ResolvedTemplate::Missing,
        }
    }

    /// The template `sheet` draws its frame and title block with: the one
    /// its `page_template` names, else [`Template::standard`], also for an
    /// id nothing has (the sheet keeps the id). A user template is borrowed,
    /// not cloned.
    pub fn for_sheet(&self, sheet: &SchematicSheet) -> Cow<'_, Template> {
        let id = sheet.page_template.as_deref();
        sheet_frame(id.and_then(|id| self.user_template(id)), id)
    }

    /// The user template with this id, the first in Project-then-libraries order.
    fn user_template(&self, id: &str) -> Option<&Template> {
        self.0
            .iter()
            .find(|user| user.template.id.0 == id)
            .map(|user| &user.template)
    }
}

/// The export scope builder and the cross references read frames through
/// [`TemplateSet::for_sheet`].
impl signex_output::context::FrameTemplates for TemplateSet {
    fn for_sheet(&self, sheet: &SchematicSheet) -> Cow<'_, Template> {
        TemplateSet::for_sheet(self, sheet)
    }
}
