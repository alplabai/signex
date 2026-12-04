//! The Variants dock panel (#3153, mockup row 59): the active variant of
//! the project in view with its fitted parts, its cost per board and its
//! changes against Base; the variant list, where a click makes a variant
//! active; the active variant's changes, where a click goes to the part;
//! and Open Variant Manager. A project with only Base shows the Only Base
//! card. A pure view over [`VariantsPanelView`], which `update` builds
//! (`app/handlers/dock/variants_panel.rs`) from the Variant Manager's
//! parts read; nothing here reads a sheet.

mod active;
mod list;
mod model;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod tests;

pub(crate) use model::{VariantsPanelKey, VariantsSource, facts};

use iced::widget::{column, container};
use iced::{Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_output::{RowChannel, VariantCost};
use signex_types::project::PartRef;

use super::{EmptyStateAction, PanelContext, PanelMsg, empty_state_card_with_actions};
use crate::app::ProjectId;
use crate::styles::{Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// What happened in the Variants panel.
#[derive(Debug, Clone, PartialEq)]
pub enum VariantsPanelMsg {
    /// The Active select or a variant row picked the active variant;
    /// `None` is Base.
    VariantPicked {
        project_id: ProjectId,
        name: Option<String>,
    },
    /// A change row was clicked: go to its part, a channel's copy on that
    /// channel's tab.
    ChangePressed {
        part: PartRef,
        channel: Option<RowChannel>,
    },
    /// Open Variant Manager was pressed.
    ManagerRequested(ProjectId),
    /// New variant… of the Only Base card was pressed.
    NewVariantRequested(ProjectId),
}

fn msg(m: VariantsPanelMsg) -> PanelMsg {
    PanelMsg::Variants(m)
}

/// What the panel shows; built in `update` while the panel is open.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VariantsPanelView {
    pub status: VariantsStatus,
    /// What the view was built from; `None` while the panel is closed.
    pub(crate) built_from: Option<VariantsPanelKey>,
}

/// Where the panel's content comes from.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum VariantsStatus {
    /// No sheet of a project is in view.
    #[default]
    NoProject,
    Ready(Box<VariantsFacts>),
}

/// The variants of the project in view.
#[derive(Debug, Clone, PartialEq)]
pub struct VariantsFacts {
    pub project_id: ProjectId,
    /// Base first, then each definition, as the Variant Manager lists them.
    pub variants: Vec<VariantEntry>,
    /// The active variant's place in [`Self::variants`].
    pub active: usize,
    /// How many parts the project places; `None` before the parts are read.
    pub total: Option<usize>,
    /// The last parts read failed; the Variant Manager says why.
    pub read_failed: bool,
    /// The active variant's cost per board; `None` before the parts are read.
    pub cost: Option<CostLine>,
    /// What the active variant changes against Base, in designator order;
    /// empty for Base.
    pub changes: Vec<ChangeRow>,
}

impl VariantsFacts {
    /// The active variant's entry.
    pub fn active_entry(&self) -> Option<&VariantEntry> {
        self.variants.get(self.active)
    }

    /// Only Base: the project defines no variant.
    pub fn is_only_base(&self) -> bool {
        self.variants.len() <= 1
    }
}

/// One variant of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantEntry {
    /// Its definition; `None` is Base.
    pub name: Option<String>,
    pub is_default: bool,
    /// How many parts it fits; `None` before the parts are read.
    pub fitted: Option<usize>,
    /// How many parts it changes against Base; `None` before the parts are
    /// read, and always 0 for Base.
    pub changes: Option<usize>,
}

/// The cost line of the active variant: one board of it at the board
/// quantity, priced as the Compare footer prices it
/// (`VariantMatrix::cost`).
#[derive(Debug, Clone, PartialEq)]
pub struct CostLine {
    pub cost: VariantCost,
    /// The active variant's cost per board less Base's, when the active
    /// variant is not Base and both are priced in one currency
    /// (`VariantCost::more_than`).
    pub vs_base: Option<f64>,
}

/// One part the active variant changes against Base.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangeRow {
    pub part: PartRef,
    /// The channel this copy is in, for a part on a repeated sheet.
    pub channel: Option<RowChannel>,
    pub change: PartChange,
}

/// How a variant changes a part against Base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartChange {
    /// Base fits it; the variant does not.
    NotFitted,
    /// Base leaves it out; the variant fits it.
    Fitted,
    /// The variant uses an alternate part, by its part number.
    Alternate(String),
    /// The variant gives it another value.
    Value { from: String, to: String },
    /// The variant changes other values of it.
    Values,
}

/// Render the panel.
pub fn view<'a>(ctx: &'a PanelContext) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    match &ctx.variants.status {
        VariantsStatus::NoProject => card(
            ctx,
            t!(i18n, ids::PANELS_VARIANTS_NO_PROJECT_TITLE),
            t!(i18n, ids::PANELS_VARIANTS_NO_PROJECT),
            Vec::new(),
        ),
        VariantsStatus::Ready(facts) if facts.is_only_base() => column![
            active::view(ctx, facts),
            card(
                ctx,
                t!(i18n, ids::PANELS_VARIANTS_ONLY_BASE_TITLE),
                t!(i18n, ids::PANELS_VARIANTS_ONLY_BASE),
                vec![
                    EmptyStateAction {
                        label: t!(i18n, ids::PANELS_VARIANTS_NEW_VARIANT),
                        on_press: msg(VariantsPanelMsg::NewVariantRequested(facts.project_id)),
                        primary: true,
                    },
                    EmptyStateAction {
                        label: t!(i18n, ids::PANELS_VARIANTS_OPEN_MANAGER),
                        on_press: msg(VariantsPanelMsg::ManagerRequested(facts.project_id)),
                        primary: false,
                    },
                ],
            ),
        ]
        .width(Length::Fill)
        .boxed(),
        VariantsStatus::Ready(facts) => column![
            active::view(ctx, facts),
            list::variants(ctx, facts),
            list::changes(ctx, facts),
            list::foot(ctx, facts),
        ]
        .width(Length::Fill)
        .boxed(),
    }
}

/// An empty-state card across the panel.
fn card<'a>(
    ctx: &'a PanelContext,
    title: signex_i18n::Localized,
    body: signex_i18n::Localized,
    actions: Vec<EmptyStateAction<PanelMsg>>,
) -> Element<'a, PanelMsg> {
    container(empty_state_card_with_actions(
        &ctx.tokens,
        title,
        body,
        None,
        actions,
    ))
    .padding(crate::kit::inset::vertical(SP.m))
    .width(Length::Fill)
    .boxed()
}
