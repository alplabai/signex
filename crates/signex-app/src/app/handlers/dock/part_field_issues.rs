//! Part fields whose `=` expression does not evaluate (an unknown
//! designator, a unit mismatch, a cycle across parts, a typed `-` sign) are
//! reported in Messages when their sheet is saved, by Ctrl+S, Save All or a
//! save before a close, and when an export reads it (#1986). The canvas, the
//! outputs and the BOM show such a field's source text, and its Properties
//! row shows the error.

use super::super::super::*;
use signex_types::designator::DesignatorStandard;
use signex_types::variables::{Resolver, TextTable};

impl Signex {
    /// Write the part-field issues of the open sheet at `path` to Messages,
    /// each row naming the sheet and the part, for Show (#2897).
    pub(crate) fn report_part_field_issues(&self, path: &std::path::Path) {
        report_part_field_issues(self, path)
    }

    /// [`Self::report_part_field_issues`] for `anchor` and the open sheets
    /// of its project: what an export (PDF, BOM, netlist) reads.
    pub(crate) fn report_part_field_issues_in_scope_of(&self, anchor: &std::path::Path) {
        report_part_field_issues_in_scope_of(self, anchor)
    }
}

fn report_part_field_issues(app: &Signex, path: &std::path::Path) {
    let document_state = &app.document_state;
    let Some(engine) = document_state.engines.get(path) else {
        return;
    };
    let sheet = engine.document();
    let no_project = std::collections::BTreeMap::new();
    let project = document_state
        .document_project(path)
        .map_or(&no_project, |project| &project.data.parameters);
    let signed = document_state
        .designator_standard_for(path)
        .is_some_and(DesignatorStandard::shows_product_aspect_sign);
    let (sheet_table, project_table) = (TextTable(&sheet.variables), TextTable(project));
    let variables: [&dyn Resolver; 2] = [&sheet_table, &project_table];
    let issues = signex_types::part_fields::part_field_issues(&sheet.symbols, &variables, signed);
    for issue in issues {
        let line = format!("{}: {issue}", path.display());
        crate::diagnostics::log_part_warning(line, path, issue.symbol);
    }
}

fn report_part_field_issues_in_scope_of(app: &Signex, anchor: &std::path::Path) {
    let document_state = &app.document_state;
    let project = document_state.document_project(anchor).map(|p| p.id);
    let in_scope = |path: &std::path::Path| {
        path == anchor
            || project.is_some_and(|id| {
                document_state
                    .document_project(path)
                    .is_some_and(|p| p.id == id)
            })
    };
    let mut paths: Vec<&std::path::PathBuf> = document_state
        .engines
        .keys()
        .filter(|path| in_scope(path.as_path()))
        .collect();
    paths.sort();
    for path in paths {
        app.report_part_field_issues(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::schematic::{SchematicSheet, SelectedItem, SelectedKind, Symbol};

    /// #2897 (mockup row 86): a part field that does not evaluate is
    /// reported on a Messages row that names its sheet and the part.
    #[test]
    fn a_field_issue_row_names_its_sheet_and_part() {
        let _ = crate::diagnostics::init_logging();
        let part = Symbol {
            uuid: uuid::Uuid::now_v7(),
            reference: "R1".into(),
            value: "= R9.Value".into(),
            ..Default::default()
        };
        let path = std::path::PathBuf::from(format!("/w/p/fields-{}.snxsch", part.uuid));
        let sheet = SchematicSheet {
            symbols: vec![part.clone()],
            ..Default::default()
        };
        let (mut app, _boot) = Signex::new();
        app.document_state.engines.insert(
            path.clone(),
            signex_engine::Engine::new(sheet).expect("engine"),
        );

        // The report is logged here, on this thread.
        let caught = crate::test_scope::OwnLines::begin();
        app.report_part_field_issues(&path);

        let needle = path.display().to_string();
        let rows: Vec<_> = (caught.lines().into_iter())
            .filter(|e| e.message.contains(&needle))
            .collect();
        assert_eq!(rows.len(), 1, "one row for R1: {rows:?}");
        assert!(rows[0].message.contains("R1 field 'Value'"), "{rows:?}");
        assert_eq!(rows[0].document.as_deref(), Some(path.as_path()));
        let item = SelectedItem::new(part.uuid, SelectedKind::Symbol);
        assert_eq!(rows[0].object, Some(item));
    }
}
