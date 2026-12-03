//! #3219, mockup row 198: a Calculation computes its result with
//! `compute:`, an expression over its inputs read at every compile; an
//! error prints in the block and in Problems, never a stale number.

use crate::{
    Compilation, CompileOptions, ComputeInput, DiagnosticSeverity, NotebookSources, PACKAGE_IMPORT,
    Record, compile, compute_result, scan,
};

/// A divider whose `compute:` is `expression` in `unit`; the typed
/// `result: 9.99` and the `was:` that differs from the design must not
/// show.
fn divider(expression: &str, unit: &str) -> String {
    format!(
        r#"#show: report.with(doc: "DN-0001")
= Output voltage
#calculation(
  id: "CALC-1.1",
  title: [Output voltage],
  target: (3.00, 5%),
  result: 9.99,
  unit: "{unit}",
  inputs: (
    ($R_1$, [Upper divider], (part: "R3")),
    ($R_2$, [Lower divider], (part: "R4", was: "10k")),
    ($V_"in"$, [Input], "MEAS-1.1"),
  ),
  compute: "{expression}",
)[
  $ V_"out" = V_"in" R_2 / (R_1 + R_2) $
]
#measurement(id: "MEAS-1.1", target: net("VIN"), value: 12, unit: "V")
"#
    )
}

const VOUT: &str = "V_in * R_2 / (R_1 + R_2)";

fn sources(notebook: &str, r4: &str) -> NotebookSources {
    let mut sources =
        NotebookSources::new("design.snxnbk", format!("{PACKAGE_IMPORT}\n{notebook}"));
    sources.set_design_values([("R3", "100k"), ("R4", r4)].into_iter().collect());
    sources
}

fn text_of(compilation: &Compilation) -> String {
    compilation.notebook.as_ref().expect("pages").text()
}

#[test]
fn the_record_keeps_the_expression() {
    let (found, problems) = scan(&divider(VOUT, "V"));
    assert!(problems.is_empty(), "{problems:?}");
    let Record::Calculation(record) = &found[0].record else {
        panic!("a calculation");
    };
    assert_eq!(record.compute.as_deref(), Some(VOUT));
    assert_eq!(record.input_rows[2].name.as_deref(), Some("V_in"));
}

#[test]
fn a_divider_computes_its_output_and_follows_the_design() {
    let compilation = compile(
        &sources(&divider(VOUT, "V"), "33k"),
        &CompileOptions::default(),
    );
    assert!(
        compilation.diagnostics.is_empty(),
        "{:?}",
        compilation.diagnostics
    );
    let text = text_of(&compilation);
    // 12 V x 33k / 133k
    assert!(text.contains("2.977"), "{text}");
    assert!(
        !text.contains("9.99"),
        "the typed result is not printed: {text}"
    );
    assert!(!text.contains("OUT OF DATE"), "{text}");
    assert!(
        text.contains("Recomputed when R3 value, R4 value, MEAS-1.1 changes"),
        "{text}"
    );

    // R4 changed in the design: the next compile gives 12 V x 47k / 147k.
    let compilation = compile(
        &sources(&divider(VOUT, "V"), "47k"),
        &CompileOptions::default(),
    );
    let text = text_of(&compilation);
    assert!(text.contains("3.837"), "{text}");
    assert!(!text.contains("2.977"), "{text}");
}

#[test]
fn the_footer_names_only_the_inputs_the_expression_reads() {
    let compilation = compile(
        &sources(&divider("R_1 / R_2", ""), "50k"),
        &CompileOptions::default(),
    );
    let text = text_of(&compilation);
    assert!(
        text.contains("Recomputed when R3 value, R4 value changes"),
        "{text}"
    );
    assert!(!text.contains("MEAS-1.1 changes"), "{text}");
}

#[test]
fn a_length_where_a_voltage_is_wanted_is_an_error_naming_the_block() {
    let compilation = compile(
        &sources(&divider("R_1 * 1mm", "V"), "33k"),
        &CompileOptions::default(),
    );
    let problems: Vec<_> = compilation
        .diagnostics
        .iter()
        .filter(|d| d.message.starts_with("CALC-1.1: compute:"))
        .collect();
    assert_eq!(problems.len(), 1, "{:?}", compilation.diagnostics);
    assert_eq!(problems[0].severity, DiagnosticSeverity::Warning);
    assert!(
        problems[0].message.contains("not a value in V"),
        "{problems:?}"
    );
    assert_eq!(problems[0].file, "design.snxnbk");
    assert_eq!(problems[0].line, 4, "the block's line");
    let text = text_of(&compilation);
    assert!(text.contains("Result not computed"), "{text}");
    assert!(text.contains("not a value in V"), "{text}");
    assert!(!text.contains("9.99"), "never a stale number: {text}");
}

#[test]
fn a_missing_input_and_an_unknown_name_are_errors() {
    let complete = compile(
        &sources(&divider(VOUT, "V"), "33k"),
        &CompileOptions::default(),
    );
    assert!(
        complete.diagnostics.is_empty(),
        "{:?}",
        complete.diagnostics
    );
    let mut no_r4 = NotebookSources::new(
        "design.snxnbk",
        format!("{PACKAGE_IMPORT}\n{}", divider(VOUT, "V")),
    );
    no_r4.set_design_values([("R3", "100k")].into_iter().collect());
    let compilation = compile(&no_r4, &CompileOptions::default());
    let messages: Vec<&str> = compilation
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["CALC-1.1: compute: R_2 (R4 value) has no value: the design has no R4"]
    );
    let unknown = compile(
        &sources(&divider("V_out * 2", "V"), "33k"),
        &CompileOptions::default(),
    );
    assert_eq!(
        unknown.diagnostics[0].message,
        "CALC-1.1: compute: V_out is not one of the inputs"
    );
}

#[test]
fn a_computed_notebook_exports_the_same_pdf_twice() {
    let pdf = || {
        let compilation = compile(
            &sources(&divider(VOUT, "V"), "33k"),
            &CompileOptions::default(),
        );
        compilation
            .notebook
            .expect("pages")
            .pdf("DN-0001")
            .expect("a pdf")
    };
    assert_eq!(pdf(), pdf());
}

#[test]
fn compute_checks_units_and_gives_the_block_unit() {
    let input = |name: &str, text: &str| ComputeInput {
        names: vec![name.to_string()],
        source: format!("{name} value"),
        value: Ok(signex_expr::parse_quantity(text).expect("a quantity")),
    };
    let inputs = [
        input("V", "3.3V"),
        input("I", "10mA"),
        input("R", "4.7kΩ"),
        input("R_bare", "4k7"),
    ];
    let ohms = compute_result("V / I", Some("Ω"), &inputs).expect("a result");
    assert!((ohms.value - 330.0).abs() < 1e-9, "{ohms:?}");
    assert_eq!(ohms.reads, ["V value", "I value"]);
    let millivolts = compute_result("= I * R", Some("mV"), &inputs).expect("a result");
    assert!((millivolts.value - 47_000.0).abs() < 1e-6, "{millivolts:?}");
    // A part value with no unit is a plain number: 10 mA x 4700 is 47 A.
    let error = compute_result("I * R_bare", Some("mV"), &inputs).expect_err("amperes");
    assert_eq!(error, "gives 47A, not a value in mV");
    let error = compute_result("V + I", Some("V"), &inputs).expect_err("V + A");
    assert!(error.contains("unit mismatch"), "{error}");
    let error = compute_result("V", None, &inputs).expect_err("no unit:");
    assert!(error.contains("the block has no unit:"), "{error}");
}

#[test]
fn a_computed_block_without_an_id_is_an_error() {
    let notebook = divider(VOUT, "V").replace("  id: \"CALC-1.1\",\n", "");
    let compilation = compile(&sources(&notebook, "33k"), &CompileOptions::default());
    assert_eq!(
        compilation.diagnostics[0].message,
        "the Calculation on line 4: compute: needs an id: to print its result"
    );
    let text = text_of(&compilation);
    assert!(text.contains("needs an id"), "{text}");
}
