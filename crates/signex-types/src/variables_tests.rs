use super::*;

fn table(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// #3758: a text compiled once shows what `display_text` shows, through
/// each resolver it is evaluated with.
#[test]
fn a_compiled_text_shows_what_display_text_shows_for_every_resolver() {
    let compiled = CompiledText::of("= VCC / 2").expect("parses");
    for vcc in ["3.3V", "5V"] {
        let project = table(&[("VCC", vcc)]);
        let resolver = TextTable(&project);
        assert_eq!(
            compiled.display(&resolver),
            display_text("= VCC / 2", &resolver)
        );
    }
    let literal = CompiledText::of("==A").expect("a literal");
    assert_eq!(literal.display(&TextTable(&table(&[]))), Ok("=A".into()));
    assert!(CompiledText::of("= (").is_err());
}

#[test]
fn a_literal_variable_shows_as_written() {
    let project = table(&[("REVISION_TEXT", "Rev B"), ("ESCAPED", "==A")]);
    let resolver = TextTable(&project);
    assert_eq!(
        variable_text(&resolver, "REVISION_TEXT"),
        Some(Ok("Rev B".to_string()))
    );
    assert_eq!(
        variable_text(&resolver, "ESCAPED"),
        Some(Ok("=A".to_string()))
    );
    assert_eq!(variable_text(&resolver, "UNKNOWN"), None);
}

#[test]
fn an_expression_variable_evaluates_through_other_variables() {
    let project = table(&[("VCC", "3.3V"), ("VREF", "= VCC / 2")]);
    assert_eq!(
        variable_text(&TextTable(&project), "VREF"),
        Some(Ok("1.65V".to_string()))
    );
}

#[test]
fn a_sheet_variable_shadows_the_project_variable() {
    let project = table(&[("VCC", "5V"), ("VREF", "= VCC / 2")]);
    let sheet = table(&[("VCC", "3.3V")]);
    let (sheet_table, project_table) = (TextTable(&sheet), TextTable(&project));
    let layered = Layered::new(vec![&sheet_table as &dyn Resolver, &project_table]);
    // The project's expression reads the sheet's VCC on this sheet.
    assert_eq!(
        variable_text(&layered, "VREF"),
        Some(Ok("1.65V".to_string()))
    );
    assert_eq!(
        variable_text(&project_table, "VREF"),
        Some(Ok("2.5V".to_string()))
    );
}

#[test]
fn a_variable_cycle_is_an_error_not_an_overflow() {
    let project = table(&[("A", "= B + 1"), ("B", "= A * 2")]);
    assert!(matches!(
        variable_text(&TextTable(&project), "A"),
        Some(Err(ExprError::Cycle(_)))
    ));
    let issues = project_variable_issues(&project);
    assert_eq!(issues.len(), 2);
    assert!(
        issues
            .iter()
            .all(|issue| matches!(issue.error, ExprError::Cycle(_)))
    );
    assert!(issues[0].to_string().starts_with("Project variable 'A': "));
}

#[test]
fn an_unknown_reference_is_reported_for_the_sheet() {
    let project = table(&[("VCC", "3.3V")]);
    let sheet = table(&[("HALF", "= VDD / 2"), ("OK", "= VCC * 2"), ("NOTE", "text")]);
    let issues = sheet_variable_issues(&sheet, &project);
    assert_eq!(
        issues,
        vec![VariableIssue {
            scope: VariableScope::Sheet,
            name: "HALF".to_string(),
            error: ExprError::Unknown("VDD".to_string()),
        }]
    );
}

#[test]
fn display_text_applies_the_eq_rule() {
    let project = table(&[("VCC", "3.3V")]);
    let resolver = TextTable(&project);
    assert_eq!(display_text("= VCC * 2", &resolver), Ok("6.6V".to_string()));
    assert_eq!(display_text("Power", &resolver), Ok("Power".to_string()));
    assert_eq!(display_text("==5", &resolver), Ok("=5".to_string()));
    assert!(display_text("= NOPE", &resolver).is_err());
}

#[test]
fn a_name_matches_exactly_before_ignoring_case() {
    let fields: HashMap<String, String> = HashMap::from([
        ("comment".to_string(), "lower".to_string()),
        ("Comment".to_string(), "upper".to_string()),
        ("Value".to_string(), "10k".to_string()),
    ]);
    let resolver = TextTable(&fields);
    assert_eq!(
        variable_text(&resolver, "Comment"),
        Some(Ok("upper".to_string()))
    );
    assert_eq!(
        variable_text(&resolver, "VALUE"),
        Some(Ok("10k".to_string()))
    );
}

#[test]
fn variable_names_are_identifiers() {
    assert!(is_variable_name("VCC"));
    assert!(is_variable_name("_v2"));
    assert!(!is_variable_name(""));
    assert!(!is_variable_name("2V"));
    assert!(!is_variable_name("a b"));
    assert!(!is_variable_name("R1.Value"));
}

/// #2684: with both `MPN` and `Mpn` on a part, `= mpn` reads the same field
/// on every run, whatever order a fresh map holds them in, and the one the
/// BOM reads (`part_field_text`).
#[test]
fn a_case_insensitive_lookup_reads_the_same_field_every_run() {
    let mut symbol = crate::schematic::Symbol::default();
    let mut answers = std::collections::BTreeSet::new();
    for _ in 0..100 {
        let mut fields: HashMap<String, String> = HashMap::new();
        fields.insert("Mpn".to_string(), "20".to_string());
        fields.insert("MPN".to_string(), "10".to_string());
        let shown = display_text("= mpn", &TextTable(&fields)).expect("evaluates");
        answers.insert(shown);
        symbol.fields = fields;
    }
    assert_eq!(answers.len(), 1, "{answers:?}");
    let bom = crate::part_fields::part_field_text(&symbol, "mpn").expect("a field");
    assert_eq!(answers.first().map(String::as_str), Some(bom));
}

/// #2684: a sheet or project variable named `pi` is never read by an
/// expression, which reads the constant, so it is reported, literal or not,
/// as a sketch parameter of that name is refused.
#[test]
fn a_variable_named_pi_is_reported_as_reserved() {
    let project = table(&[("pi", "3"), ("TAU", "= 2 * pi")]);
    let issues = project_variable_issues(&project);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].name, "pi");
    assert_eq!(issues[0].error, ExprError::ReservedName("pi".to_string()));

    let sheet = table(&[("pi", "= 3")]);
    let issues = sheet_variable_issues(&sheet, &BTreeMap::new());
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0].scope, VariableScope::Sheet);
    assert_eq!(issues[0].error, ExprError::ReservedName("pi".to_string()));
    assert_eq!(reserved_variable_names(&project), ["pi"]);
    let near = table(&[("PI", "3"), ("pin", "1")]);
    assert!(
        reserved_variable_names(&near).is_empty(),
        "only `pi` itself"
    );
    // The constant wins in an expression: TAU reads 2π, not 2 × 3.
    assert_eq!(
        variable_text(&TextTable(&project), "TAU"),
        Some(Ok("6.28319".to_string()))
    );
}
