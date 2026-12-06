//! The Interactive Routing page of Properties (#3497, mockup row 223): it
//! takes the place of the Track form while Interactive Routing or
//! Differential Pair Routing is armed. Top to bottom: the header (the net
//! or pair, and the layer; for one half of a pair, the notice with Route as
//! pair), Preview (the top and side views and the values a route can
//! override), Conflict Resolution, Corner Style, Behaviour and the rules the
//! router applies to the net. A pure view over [`RoutePageFacts`], built
//! from the Graphite kit; every event is a [`RoutePageMsg`].

mod preview;
mod sections;

use std::path::PathBuf;

use iced::widget::{Column, Row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_drc_dsl::table::catalog::Domain;
use signex_engine::pcb::route::{GlossEffort, RouteGloss, RouteMode};
use signex_engine::pcb::via_types::ViaTypeKey;
use signex_i18n::{ids, t};
use signex_types::corner::CornerMode;
use signex_types::pcb_layer::CopperLayer;
use signex_widgets::text;

use super::{PanelContext, PanelMsg};
use crate::app::{RouteField, RouteSection, RouteToggle, RouteToggles};
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// The corner styles the page lists. The two arcs wait for the router
/// (Phase B) and cannot be picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CornerStyle {
    Ortho90,
    Arc90,
    Angle45,
    Arc45,
    AnyAngle,
}

impl CornerStyle {
    pub const ALL: [Self; 5] = [
        Self::Ortho90,
        Self::Arc90,
        Self::Angle45,
        Self::Arc45,
        Self::AnyAngle,
    ];

    /// The style a corner mode is drawn as: both 45° modes are 45°, the
    /// bend (Space) picks which leg is diagonal.
    pub fn of(mode: CornerMode) -> Self {
        match mode {
            CornerMode::Ortho90 => Self::Ortho90,
            CornerMode::Angle45Start | CornerMode::Angle45End => Self::Angle45,
            CornerMode::FreeAngle => Self::AnyAngle,
        }
    }

    /// Whether the router draws it yet.
    pub fn is_available(self) -> bool {
        !matches!(self, Self::Arc90 | Self::Arc45)
    }
}

/// An event of the routing page.
#[derive(Debug, Clone, PartialEq)]
pub enum RoutePageMsg {
    /// The Conflict Resolution field pressed: its list opens or closes.
    ConflictMenuToggled,
    /// A press outside the open list.
    ConflictMenuClosed,
    ConflictModePicked(RouteMode),
    CornerPicked(CornerStyle),
    ToggleSet {
        toggle: RouteToggle,
        on: bool,
    },
    FieldTyped {
        field: RouteField,
        text: String,
    },
    /// Enter in a field: its text is applied for this route.
    FieldSubmitted(RouteField),
    /// The reset arrow: the rule's value again.
    FieldReset(RouteField),
    ViaStylePicked(ViaTypeKey),
    PreviewHiddenToggled,
    SectionToggled(RouteSection),
    /// Route as pair: the diff-pair tool, from the route's start point.
    RouteAsPairPressed,
    /// Gloss while routing (#3498): the effort of the route's own tracks,
    /// or (`pushed`) of the tracks it pushes.
    GlossPicked {
        pushed: bool,
        effort: GlossEffort,
    },
    /// A rule card's arrow: the rule in the Rules tab.
    RuleOpened {
        domain: Domain,
        rule: Option<String>,
    },
}

/// A value the page shows and a route can override.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldFacts {
    pub field: RouteField,
    /// What the route uses: the override, else the rule's.
    pub value_mm: f64,
    /// What the rules give.
    pub rule_mm: f64,
    pub overridden: bool,
    /// Text typed and not applied yet, and whether its apply was refused.
    pub draft: Option<(String, bool)>,
}

/// A via style the Via Style dropdown lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViaStyleChoice {
    pub key: ViaTypeKey,
    pub label: String,
}

impl std::fmt::Display for ViaStyleChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A conflict mode the dropdown lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeChoice {
    pub mode: RouteMode,
    pub label: String,
}

impl std::fmt::Display for ModeChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// The side view: the stack and the via style's span.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionFacts {
    /// Each copper layer top first: its short name, its layer and the
    /// dielectric under it in mm.
    pub copper: Vec<(String, CopperLayer, f64)>,
    pub span: (usize, usize),
    pub is_micro: bool,
    /// The style's span name, `Thru 1:4`.
    pub style_name: String,
    /// The drilled depth, from the span's first copper to its last, mm.
    pub depth_mm: f64,
    /// The whole stack's thickness, mm.
    pub stack_mm: f64,
    /// The style's protection, drawn per face (#3618); `None` without a
    /// style.
    pub protection: Option<signex_types::pcb_via_protection::ViaProtection>,
}

/// The keys shown beside the controls, as the active profile spells them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RouteKeys {
    pub conflict: String,
    pub corner: String,
    pub clearance: String,
    pub gauge: String,
}

/// Which rule a rule card shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleKind {
    Width,
    PairGap,
    Via,
    Clearance,
}

/// Where a rule's value comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum RuleSource {
    /// The net class's value.
    Class(String),
    /// The board's own setup.
    Board,
    /// A written rule, by name.
    Rule(String),
    /// The clearance of the scope (a class, else the net) to every other
    /// net.
    Clearance(String),
    /// The differential pair's rule.
    Pair(String),
}

/// One rule the router applies to the net.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleFacts {
    pub kind: RuleKind,
    /// The rule's value, formatted (`0.200`, `0.450 / 0.200`).
    pub value: String,
    pub source: RuleSource,
    /// The route's own value, while it overrides this rule.
    pub override_mm: Option<f64>,
    /// A rule this route does not use (the pair gap while routing one half).
    pub is_context: bool,
    pub domain: Domain,
    pub rule: Option<String>,
}

/// What the routing page shows.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutePageFacts {
    pub board: PathBuf,
    pub is_pair_tool: bool,
    /// The net routed, or the pair's name for the pair tool.
    pub net: Option<String>,
    /// The pair tool's two nets, positive first.
    pub pair_nets: Option<(String, String)>,
    /// The pair the routed net belongs to, with the single route tool.
    pub half_of_pair: Option<String>,
    /// The active layer and its name, `L1 (Top)`.
    pub layer: CopperLayer,
    pub layer_name: String,
    /// Placing is paused (Tab): Width has the focus.
    pub paused: bool,
    pub preview_hidden: bool,
    pub width: FieldFacts,
    pub gap: Option<FieldFacts>,
    pub via_diameter: FieldFacts,
    pub via_hole: FieldFacts,
    pub via_styles: Vec<ViaStyleChoice>,
    pub via_style: Option<ViaStyleChoice>,
    pub section: SectionFacts,
    pub modes: Vec<ModeChoice>,
    pub conflict_mode: RouteMode,
    /// The Conflict Resolution list is open.
    pub conflict_menu_open: bool,
    pub corner: CornerStyle,
    pub toggles: RouteToggles,
    /// The gloss efforts (#3498).
    pub gloss: RouteGloss,
    pub keys: RouteKeys,
    pub rules: Vec<RuleFacts>,
    pub folded: Vec<RouteSection>,
}

impl RoutePageFacts {
    pub fn is_folded(&self, section: RouteSection) -> bool {
        self.folded.contains(&section)
    }
}

/// The mode's name in the Conflict Resolution dropdown.
pub fn mode_name(mode: RouteMode) -> signex_i18n::MessageId {
    match mode {
        RouteMode::IgnoreObstacles => ids::ROUTE_PAGE_MODE_IGNORE,
        RouteMode::Walkaround => ids::ROUTE_PAGE_MODE_WALKAROUND,
        RouteMode::Shove => ids::ROUTE_PAGE_MODE_PUSH,
        RouteMode::StopAtObstacle => ids::ROUTE_PAGE_MODE_STOP,
    }
}

/// `event` as the panel's message.
pub(crate) fn msg(event: RoutePageMsg) -> PanelMsg {
    PanelMsg::RoutePage(event)
}

/// The page.
pub fn view<'a>(ctx: &'a PanelContext, f: &'a RoutePageFacts) -> Element<'a, PanelMsg> {
    Column::<Element<'a, PanelMsg>>::new()
        .width(Length::Fill)
        .push(header(ctx, f))
        .push(preview::section(ctx, f))
        .push(sections::conflict(ctx, f))
        .push(sections::corner(ctx, f))
        .push(sections::behaviour(ctx, f))
        .push(sections::rules(ctx, f))
        .boxed()
}

/// The header line: the page's name, the net or pair, the layer; the pair
/// tool's two nets; for one half of a pair, the notice and Route as pair.
fn header<'a>(ctx: &'a PanelContext, f: &'a RoutePageFacts) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let r = resolve(&ctx.tokens);
    let net = f
        .net
        .clone()
        .unwrap_or_else(|| t!(i18n, ids::ROUTE_PAGE_NO_NET).into_string());
    let mut line = Row::<Element<'a, PanelMsg>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(
            text(t!(i18n, ids::ROUTE_PAGE_TITLE))
                .size(TS.label)
                .color(ti(ctx.tokens.text))
                .boxed(),
        )
        .push(
            text(signex_i18n::UserText::new(net))
                .size(TS.body)
                .color(r.accent_text)
                .boxed(),
        );
    if let Some(pair) = &f.half_of_pair {
        let pill = t!(i18n, ids::ROUTE_PAGE_PAIR_PILL, "pair" => pair.clone());
        line = line.push(crate::kit::plain_chip(
            &ctx.tokens,
            pill,
            false,
            None::<PanelMsg>,
        ));
    }
    line = line.push(
        text(signex_i18n::UserText::new(f.layer_name.clone()))
            .size(TS.body)
            .color(r.ink3)
            .boxed(),
    );
    let mut head = Column::<Element<'a, PanelMsg>>::new()
        .spacing(SP.xs)
        .padding(crate::kit::inset::horizontal(SP.m))
        .push(line.boxed());
    if let Some((positive, negative)) = &f.pair_nets {
        let both = t!(
            i18n,
            ids::ROUTE_PAGE_PAIR_TOOL,
            "positive" => positive.clone(),
            "negative" => negative.clone()
        );
        head = head.push(text(both).size(TS.caption).color(r.ink4).boxed());
    }
    if let Some(pair) = &f.half_of_pair {
        head = head.push(half_pair_notice(ctx, pair));
    }
    head.boxed()
}

/// "Part of diff pair <pair>", with Route as pair.
fn half_pair_notice<'a>(ctx: &'a PanelContext, pair: &str) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let note = t!(i18n, ids::ROUTE_PAGE_HALF_PAIR, "pair" => pair.to_string());
    let button = crate::kit::button::small_labelled(
        t!(i18n, ids::ROUTE_PAGE_ROUTE_AS_PAIR).into(),
        crate::kit::ghost(&ctx.tokens),
        Some(msg(RoutePageMsg::RouteAsPairPressed)),
    );
    Row::<Element<'a, PanelMsg>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(
            iced::widget::container(text(note).size(TS.caption).color(resolve(&ctx.tokens).info))
                .width(Length::Fill)
                .boxed(),
        )
        .push(button)
        .boxed()
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
