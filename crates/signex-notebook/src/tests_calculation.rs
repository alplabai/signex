//! #3098, mockup row 198: a Calculation's inputs table with the values read
//! from the design, the footer naming what it is recomputed from, the
//! out-of-date mark, and equations numbered per section.

use crate::{
    BlockId, CalculationInput, CompileOptions, CompiledNotebook, InputSource, NotebookSources,
    PACKAGE_IMPORT, Record, compile, scan,
};

/// A divider calculation in section 2 reading two resistors (the second
/// computed with another value than the design holds), a reference
/// parameter and a measurement.
const NOTEBOOK: &str = r#"#show: report.with(doc: "DN-0001")
= Intro
Text.
= Output voltage
#calculation(
  id: "CALC-2.1",
  title: [Output voltage],
  target: (3.30, 2%),
  result: 3.33,
  unit: "V",
  inputs: (
    ($R_1$, [Upper divider], (part: "R3")),
    ($R_2$, [Lower divider], (part: "R4", was: "31.6k")),
    ($V_"ref"$, [Reference], (part: "U1", param: "Vref")),
    ($I$, [Load], "MEAS-2.1"),
  ),
)[
  $ V_"out" = V_"ref" (1 + R_1 / R_2) $
]
#measurement(id: "MEAS-2.1", target: net("VOUT"), value: 2.0, unit: "A", limit: (max: 3))
= Ripple
$ V_"pp" = I / (8 f C) $
"#;

fn notebook() -> NotebookSources {
    let mut sources =
        NotebookSources::new("design.snxnbk", format!("{PACKAGE_IMPORT}\n{NOTEBOOK}"));
    sources.set_design_values([("R3", "100k"), ("R4", "33k")].into_iter().collect());
    sources
}

fn compiled(sources: &NotebookSources, options: &CompileOptions) -> CompiledNotebook {
    let compilation = compile(sources, options);
    assert!(
        compilation.diagnostics.is_empty(),
        "{:?}",
        compilation.diagnostics
    );
    compilation.notebook.expect("pages")
}

fn part(designator: &str, param: Option<&str>) -> InputSource {
    InputSource::Part {
        designator: designator.into(),
        param: param.map(str::to_string),
    }
}

#[test]
fn the_record_reads_each_input_and_cites_the_blocks() {
    let (found, problems) = scan(NOTEBOOK);
    assert!(problems.is_empty(), "{problems:?}");
    let Record::Calculation(record) = &found[0].record else {
        panic!("a calculation");
    };
    let measurement = BlockId::parse("MEAS-2.1").expect("an id");
    assert_eq!(
        record.input_rows,
        [
            CalculationInput {
                name: Some("R_1".into()),
                quantity: Some("Upper divider".into()),
                source: part("R3", None),
                was: None,
            },
            CalculationInput {
                name: Some("R_2".into()),
                quantity: Some("Lower divider".into()),
                source: part("R4", None),
                was: Some("31.6k".into()),
            },
            CalculationInput {
                name: Some("V_ref".into()),
                quantity: Some("Reference".into()),
                source: part("U1", Some("Vref")),
                was: None,
            },
            CalculationInput {
                name: Some("I".into()),
                quantity: Some("Load".into()),
                source: InputSource::Block {
                    id: measurement.clone(),
                },
                was: None,
            },
        ]
    );
    assert_eq!(record.inputs, [measurement], "the block it cites");
    let names: Vec<String> = record.input_rows.iter().map(|i| i.source.name()).collect();
    assert_eq!(names, ["R3 value", "R4 value", "U1 Vref", "MEAS-2.1"]);
}

#[test]
fn the_earlier_list_of_block_ids_still_reads() {
    let (found, problems) =
        scan("#calculation(id: \"CALC-001\", inputs: (\"MEAS-011\", \"REQ-004\"))[x]\n");
    assert!(problems.is_empty(), "{problems:?}");
    let Record::Calculation(record) = &found[0].record else {
        panic!("a calculation");
    };
    assert_eq!(record.inputs, [BlockId::parse("MEAS-011").expect("an id")]);
    assert_eq!(
        record.input_rows[1].source,
        InputSource::Requirement {
            id: "REQ-004".into()
        }
    );
}

#[test]
fn the_inputs_table_prints_the_design_values_and_what_it_is_recomputed_from() {
    let options = CompileOptions {
        computed_at: Some("14:02".into()),
        ..CompileOptions::default()
    };
    let text = compiled(&notebook(), &options).text();
    for printed in [
        "Symbol",
        "Quantity",
        "Value",
        "Source",
        "Upper divider",
        "100k",
        "33k (was 31.6k)",
        "missing",
        "2.0",
        "R3 value",
        "U1 Vref",
        "Recomputed when",
        "changes",
        "computed 14:02",
        "OUT OF DATE",
    ] {
        assert!(text.contains(printed), "{printed}: {text}");
    }
}

#[test]
fn the_pdf_compile_prints_no_time() {
    let text = compiled(&notebook(), &CompileOptions::default()).text();
    assert!(text.contains("Recomputed when"), "{text}");
    assert!(!text.contains("computed 14"), "{text}");
}

#[test]
fn a_calculation_whose_inputs_are_as_computed_is_not_out_of_date() {
    let mut sources = notebook();
    sources.set_design_values([("R3", "100k"), ("R4", "31.6 k")].into_iter().collect());
    let text = compiled(&sources, &CompileOptions::default()).text();
    assert!(!text.contains("OUT OF DATE"), "{text}");
    assert!(!text.contains("(was"), "{text}");
}

#[test]
fn equations_are_numbered_within_their_section() {
    let text = compiled(&notebook(), &CompileOptions::default()).text();
    assert!(text.contains("(2.1)"), "{text}");
    assert!(
        text.contains("(3.1)"),
        "numbering restarts in section 3: {text}"
    );
    assert!(!text.contains("(2.2)"), "{text}");
}
