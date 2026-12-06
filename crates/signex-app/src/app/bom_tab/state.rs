//! A BOM Studio tab's view state, kept per project in
//! [`crate::app::DocumentViewState::bom_studio_tabs`] until the project
//! closes.

/// What one project's BOM Studio tab holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BomStudioTab {
    /// The variant the tab shows; `None` is Base. Set when the tab is
    /// opened from the Variant Manager's Open in BOM Studio.
    pub variant: Option<String>,
}
