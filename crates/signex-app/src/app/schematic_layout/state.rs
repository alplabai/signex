//! The schematic layout slice's state and messages (#3666, mockup rows
//! m232-m235): the ERC dialog's Layout page with the draft it edits, the
//! Modules panel's find text, folds and rename, and the sheet keepout
//! overlay switch. View settings only; the rules and the modules are the
//! project's and change through `project_tab::layout`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use signex_types::project::{LayoutRules, NetPolicy, PolicyTarget, SheetRuleScope};

use crate::app::state::ProjectId;

/// The ERC dialog's top switch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ErcPage {
    /// The rule list and the pin-connection matrix.
    #[default]
    Rules,
    /// The project's layout rules.
    Layout,
}

/// The Layout page's side list.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LayoutSection {
    #[default]
    NetPolicies,
    SheetRules,
}

/// The pick lists of the Layout page that open under their button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutMenu {
    /// The Default policy dropdown.
    DefaultPolicy,
    /// The policy dropdown of a net class or net row.
    RowPolicy(PolicyTarget),
    /// Add net class…: the project's classes without a row.
    AddNetClass,
    /// Add net…: the nets the app holds without a row.
    AddNet,
    /// Add sheet size or template…
    AddScope,
}

/// A keepout cell of the Sheet rules table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeepoutField {
    Name,
    X,
    Y,
    W,
    H,
}

impl KeepoutField {
    pub const ALL: [KeepoutField; 5] = [Self::Name, Self::X, Self::Y, Self::W, Self::H];
}

/// A typed cell of the picked sheet rule, kept as typed until Apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SheetCell {
    Spacing,
    Keepout(usize, KeepoutField),
}

/// What a context menu or an ERC finding opened the Layout page on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutFocus {
    /// A net's row in Net drawing policies.
    Net(String),
    /// The rule a sheet is checked with, in Sheet rules.
    Sheet(PathBuf),
}

/// A pick of the canvas Drawing Policy menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyChoice {
    Set(NetPolicy),
    /// The net follows its class again: its row goes.
    UseNetClass,
    /// The net or class follows the default again.
    UseDefault,
}

/// The Layout page while it is shown: the project it edits and the draft
/// that Apply stores as one step of the project's rule history.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutPage {
    pub project: ProjectId,
    pub section: LayoutSection,
    /// The rules as edited; the project's until Apply.
    pub draft: LayoutRules,
    /// The rules the draft started from, for "changed".
    pub base: LayoutRules,
    /// The Find field over the net and class rows.
    pub find: String,
    pub menu: Option<LayoutMenu>,
    /// The net or class row a context menu opened the page on.
    pub focus: Option<PolicyTarget>,
    /// The sheet rule shown on the right of Sheet rules.
    pub scope: SheetRuleScope,
    /// Scopes added with nothing in them yet; the draft drops an empty rule.
    pub added_scopes: Vec<SheetRuleScope>,
    /// Cells of the shown rule as typed, until Apply or another scope.
    pub cells: BTreeMap<SheetCell, String>,
}

impl LayoutPage {
    /// The page on `rules` of project `project`.
    pub fn new(project: ProjectId, rules: LayoutRules) -> Self {
        let scope = rules
            .sheet
            .first()
            .map_or(SheetRuleScope::Other, |rule| rule.applies.clone());
        Self {
            project,
            section: LayoutSection::NetPolicies,
            draft: rules.clone(),
            base: rules,
            find: String::new(),
            menu: None,
            focus: None,
            scope,
            added_scopes: Vec::new(),
            cells: BTreeMap::new(),
        }
    }

    /// The scopes the Applies-to list shows: the draft's rules, then the
    /// ones added and still empty, then "All other sheets" when neither
    /// holds it.
    pub fn scopes(&self) -> Vec<SheetRuleScope> {
        let mut scopes: Vec<SheetRuleScope> = self
            .draft
            .sheet
            .iter()
            .map(|rule| rule.applies.clone())
            .collect();
        for scope in &self.added_scopes {
            if !scopes.contains(scope) {
                scopes.push(scope.clone());
            }
        }
        if !scopes.contains(&SheetRuleScope::Other) {
            scopes.push(SheetRuleScope::Other);
        }
        scopes
    }

    /// Whether the draft differs from what the project stores.
    pub fn is_changed(&self) -> bool {
        self.draft != self.base || !self.cells.is_empty()
    }
}

/// The Modules panel's own state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModulesPanelState {
    pub find: String,
    /// Modules unfolded to their member rows, by id.
    pub expanded: BTreeSet<String>,
    /// The module picked in the panel, by id: the foot acts on it.
    pub picked: Option<String>,
    /// The title field while a module is renamed: its id and the text.
    pub rename: Option<(String, String)>,
    /// The pointer is over the panel: F2 renames the picked module.
    pub pointer_inside: bool,
}

/// The dock panel row a right-click menu of the slice opened on.
#[derive(Debug, Clone, PartialEq)]
pub enum RowMenuTarget {
    /// A module of the Modules panel, by id.
    Module(String),
    /// A net class row of the Net Classes panel, by name.
    NetClass(String),
    /// An ERC panel finding, by its global index.
    ErcFinding(usize),
}

/// An open row menu: what it is on, the window point it opened at and the
/// undocked window whose panel opened it (`None`: the main window), which
/// alone paints it (#1910).
#[derive(Debug, Clone, PartialEq)]
pub struct RowMenu {
    pub target: RowMenuTarget,
    pub at: (f32, f32),
    pub window: Option<iced::window::Id>,
}

/// What the schematic layout slice keeps. Lives in `UiState`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SchematicLayoutState {
    /// The ERC dialog's top switch.
    pub erc_page: ErcPage,
    /// The Layout page's draft while the dialog shows it.
    pub page: Option<LayoutPage>,
    pub modules: ModulesPanelState,
    /// View ▸ Show Sheet Keepouts: the dashed keepout overlay on the
    /// canvas. A session setting, off at launch, never saved.
    pub keepouts_shown: bool,
    /// The keepout picked on the canvas (#4142), apart from the selection.
    pub picked_keepout: Option<super::KeepoutPick>,
    /// The right-click menu of a Modules, Net Classes or ERC panel row.
    pub row_menu: Option<RowMenu>,
}

/// What happened on the ERC dialog's Layout page, the canvas menus that set
/// a policy or a keepout, and View ▸ Show Sheet Keepouts. Under `ErcMsg`.
#[derive(Debug, Clone)]
pub enum LayoutRulesMsg {
    /// Design ▸ Schematic Layout Rules…, Edit Drawing Policy…, Edit Sheet
    /// Rules…: the ERC dialog opened on the Layout page.
    PageOpened {
        section: LayoutSection,
        focus: Option<LayoutFocus>,
    },
    /// The dialog's top switch was pressed.
    ErcPagePicked(ErcPage),
    SectionPicked(LayoutSection),
    /// A dropdown or Add list was opened, or closed when it was open.
    MenuToggled(LayoutMenu),
    /// A press outside an open list.
    MenuClosed,
    DefaultPolicyPicked(NetPolicy),
    RowPolicyPicked(PolicyTarget, NetPolicy),
    /// A row's ✕: the net or class follows the level above.
    RowRemoved(PolicyTarget),
    /// Add net class… or Add net…: a row for it, at the default's policy
    /// or Direct when the default is None.
    RowAdded(PolicyTarget),
    FindEdited(String),
    ScopePicked(SheetRuleScope),
    ScopeAdded(SheetRuleScope),
    /// A cell of the shown sheet rule was typed in.
    CellEdited(SheetCell, String),
    KeepoutAdded,
    KeepoutRemoved(usize),
    /// Draw on a sheet: the dialog closes and the keepout tool starts.
    DrawOnSheetRequested,
    Applied,
    Cancelled,
    /// Reset to shipped profile: the draft takes the shipped rules.
    ResetToShipped,
    /// Run ERC: the draft is applied, then ERC runs.
    RunRequested,
    /// The canvas Drawing Policy menu: set at once, one undo step.
    PolicyChosen {
        target: PolicyTarget,
        choice: PolicyChoice,
    },
    /// View ▸ Show Sheet Keepouts.
    KeepoutsToggled,
    /// Design ▸ Schematic Layout Rules ▸ Draw Keepout, Sheet Rules ▸ Draw
    /// Keepout: the keepout tool starts on the sheet in view.
    DrawKeepoutRequested,
    /// A panel row was right-clicked: its menu opens at the pointer.
    RowMenuOpened(RowMenuTarget),
    /// A row menu's row: the menu closes, then the row's message runs.
    RowMenuPicked(Box<crate::app::Message>),
    /// A press outside the row menu, or Esc.
    RowMenuDismissed,
}

/// What the dock panels send the slice: the Modules panel's actions, and an
/// ERC finding's Edit Drawing Policy… or Edit Sheet Rules….
#[derive(Debug, Clone)]
pub enum PanelLayoutMsg {
    Modules(ModulesMsg),
    RuleOpened(LayoutRulesMsg),
}

/// What happened in the Modules panel and the canvas Module menu. Under
/// `EditMsg`.
#[derive(Debug, Clone)]
pub enum ModulesMsg {
    FindEdited(String),
    /// A module row was clicked: it is picked and its parts on the open
    /// sheets selected.
    ModulePicked(String),
    /// A module's chevron.
    ModuleToggled(String),
    /// + / New Module from Selection.
    NewFromSelectionRequested,
    /// Rename… (or a double-click on the title): the title field opens.
    RenameStarted(String),
    RenameEdited(String),
    RenameCommitted,
    RenameCancelled,
    CoreFromSelectionRequested(String),
    /// Make Core on a member row.
    MemberMadeCore {
        module: String,
        part: String,
    },
    SelectedAddedTo(String),
    SelectedRemovedFrom(String),
    /// The canvas Module ▸ Remove from Module: the selected parts leave
    /// whichever module holds them.
    SelectedRemoved,
    MembersSelected(String),
    DeleteRequested(String),
    /// The pointer entered or left the panel (F2 renames while inside).
    PointerMoved(bool),
}
