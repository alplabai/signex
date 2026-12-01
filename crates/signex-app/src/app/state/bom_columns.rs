//! State of the BOM dialog's column set (mockup row 218, #3164): the
//! computed columns it defines, the inline form that adds or edits one, and
//! the footer's Template menu with the template in use.

use signex_output::{BomColumn, ComputedCell, ComputedColumn, ComputedIssue};

/// The column set of the BOM dialog beyond the ticked columns themselves
/// (`BomOptions.columns`).
#[derive(Debug, Clone, Default)]
pub struct BomColumnSet {
    /// Every computed column the dialog defines, ticked or not, in the order
    /// they were added. A ticked one is also in `BomOptions.columns`.
    pub computed: Vec<ComputedColumn>,
    /// The add or edit form, while it is open.
    pub form: Option<ComputedForm>,
    /// The computed column whose row menu (Edit, Remove) is open, by name.
    pub row_menu: Option<String>,
    /// The footer's Template menu, while it is open.
    pub template_menu: Option<TemplateMenu>,
    /// The file name of the template in use; `None` is the default columns.
    pub template_name: Option<String>,
    /// The columns of the template in use (the default columns when none):
    /// the dialog has unsaved changes while its columns differ from these.
    pub template_columns: Vec<BomColumn>,
}

/// What the footer's Template menu shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateMenu {
    /// Load…, Save as… and Reset.
    Actions,
    /// Load… was pressed with unsaved changes: Load anyway asks for the file.
    ConfirmLoad,
}

/// The inline computed-column form.
#[derive(Debug, Clone, Default)]
pub struct ComputedForm {
    /// The computed column being edited, by name; `None` adds a new one.
    pub editing: Option<String>,
    pub name: String,
    /// The expression as typed; a missing leading `=` is added on Add.
    pub expression: String,
    /// The Insert field list is open.
    pub fields_open: bool,
    /// The fields an expression reads, with the first line's values.
    pub fields: Vec<(String, String)>,
    /// The expression worked out on the current lines.
    pub preview: ComputedPreview,
}

/// The form's expression worked out on the current lines. Recomputed in
/// `update` whenever the expression changes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ComputedPreview {
    /// Why the expression is refused (it does not parse); nothing else is
    /// filled while it is.
    pub refused: Option<String>,
    /// The first line: its designators and its cell.
    pub first: Option<(Vec<String>, ComputedCell)>,
    /// The lines whose cell cannot be worked out, with the reason. They
    /// export empty, as every failed computed cell does.
    pub failures: Vec<ComputedIssue>,
}

impl BomColumnSet {
    /// A column set over `columns`, the default ones of a newly opened
    /// dialog, with no template in use.
    pub fn new(columns: &[BomColumn]) -> Self {
        Self {
            template_columns: columns.to_vec(),
            ..Self::default()
        }
    }

    /// Whether `columns` (the ticked ones) differ from the template in use.
    pub fn is_unsaved(&self, columns: &[BomColumn]) -> bool {
        self.template_columns != columns
    }
}

/// The expression a computed column stores for what the form holds: the
/// text trimmed, with `= ` put before it when it does not start with `=`.
pub fn stored_expression(typed: &str) -> String {
    let typed = typed.trim();
    if typed.starts_with('=') {
        typed.to_string()
    } else {
        format!("= {typed}")
    }
}

/// What keeps `name` from naming a computed column of `set`, other than the
/// one `editing` names: blank, or the name of another computed column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameProblem {
    Blank,
    Taken,
}

/// The problem with the form's name, if any.
pub fn name_problem(set: &BomColumnSet, form: &ComputedForm) -> Option<NameProblem> {
    let name = form.name.trim();
    if name.is_empty() {
        return Some(NameProblem::Blank);
    }
    let taken = set
        .computed
        .iter()
        .any(|c| c.name() == name && form.editing.as_deref() != Some(c.name()));
    taken.then_some(NameProblem::Taken)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_equals_sign_is_added_and_a_present_one_kept() {
        assert_eq!(stored_expression(" Power * Qty "), "= Power * Qty");
        assert_eq!(stored_expression("= Power * Qty"), "= Power * Qty");
        assert_eq!(stored_expression("=Qty"), "=Qty");
    }

    #[test]
    fn a_name_is_refused_blank_or_taken_but_not_by_the_column_it_edits() {
        let power = ComputedColumn::new("Power", "= 1").unwrap();
        let set = BomColumnSet {
            computed: vec![power],
            ..BomColumnSet::default()
        };
        let mut form = ComputedForm {
            name: "  ".into(),
            ..ComputedForm::default()
        };
        assert_eq!(name_problem(&set, &form), Some(NameProblem::Blank));
        form.name = "Power".into();
        assert_eq!(name_problem(&set, &form), Some(NameProblem::Taken));
        form.editing = Some("Power".into());
        assert_eq!(name_problem(&set, &form), None);
        form.editing = None;
        form.name = "Cost".into();
        assert_eq!(name_problem(&set, &form), None);
    }

    #[test]
    fn the_set_is_unsaved_while_its_columns_differ_from_the_template() {
        let set = BomColumnSet::new(&[BomColumn::Designator, BomColumn::Qty]);
        assert!(!set.is_unsaved(&[BomColumn::Designator, BomColumn::Qty]));
        assert!(set.is_unsaved(&[BomColumn::Qty, BomColumn::Designator]));
    }
}
