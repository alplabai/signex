//! Exit check (8) of ADR-0008 SS-0b, the golden table (D7, "Tests"): every
//! point of admission's closed fact space (`fact_space_tests.rs`), the
//! `Service` rows included, decides as the first line of
//! `testdata/admission.golden.tsv` that matches it, and every line decides
//! some point. A cell is `*` (any value), one value, values joined by `|`,
//! or a prefix ending in `*`. A diff is a change of who may do what, not a
//! snapshot to refresh: edit the table only with the decision that names it.

use super::fact_space_tests::{Point, space};
use signex_commands::admission::{Decision, ServiceRow};
use signex_commands::permission::PermissionVerdict;

const GOLDEN: &str = include_str!("testdata/admission.golden.tsv");
const HEADER: &str = "# who\tpolicy\tread\trow\tsw\tholds\tflag\ttrusting\tmode\tallowance\tanswered\towed\tverdict\trule";

struct Line {
    number: usize,
    cells: Vec<String>,
    outcome: String,
}

impl Line {
    fn matches(&self, point: &[String; 12]) -> bool {
        self.cells
            .iter()
            .zip(point)
            .all(|(cell, value)| fits(cell, value))
    }
}

fn fits(cell: &str, value: &str) -> bool {
    cell.split('|')
        .any(|choice| match choice.strip_suffix('*') {
            Some(prefix) => value.starts_with(prefix),
            None => choice == value,
        })
}

fn outcome(decision: Decision) -> String {
    let verdict = match decision.verdict {
        PermissionVerdict::Allow => "allow",
        PermissionVerdict::Ask => "ask",
        PermissionVerdict::Refuse => "deny",
    };
    format!("{verdict}\t{}", decision.rule)
}

fn table() -> Vec<Line> {
    assert_eq!(
        GOLDEN.lines().next(),
        Some(HEADER),
        "the golden header moved"
    );
    GOLDEN
        .lines()
        .enumerate()
        .filter(|(_, text)| !text.starts_with('#') && !text.trim().is_empty())
        .map(|(at, text)| {
            let mut cells: Vec<String> = text.split('\t').map(str::to_string).collect();
            assert_eq!(cells.len(), 14, "line {}: {text}", at + 1);
            let rule = cells.pop().unwrap_or_default();
            let verdict = cells.pop().unwrap_or_default();
            Line {
                number: at + 1,
                cells,
                outcome: format!("{verdict}\t{rule}"),
            }
        })
        .collect()
}

#[test]
fn every_point_of_the_fact_space_decides_as_its_golden_line() {
    let table = table();
    let mut reached = vec![0_usize; table.len()];
    let mut wrong = Vec::new();
    let points: Vec<Point> = space();
    for point in &points {
        let cells = point.cells();
        let got = outcome(point.decide());
        match table.iter().position(|line| line.matches(&cells)) {
            None => wrong.push(format!("{}  ->  {got}  (no line)", cells.join(" "))),
            Some(at) => {
                reached[at] += 1;
                if table[at].outcome != got {
                    wrong.push(format!(
                        "{}  ->  {got}, line {} says {}",
                        cells.join(" "),
                        table[at].number,
                        table[at].outcome
                    ));
                }
            }
        }
    }
    let shown: Vec<_> = wrong.iter().take(12).collect();
    assert!(
        wrong.is_empty(),
        "{} of {} points differ from the golden table (who may do what changed):\n{shown:#?}",
        wrong.len(),
        points.len()
    );
    let dead: Vec<usize> = (table.iter().zip(&reached))
        .filter(|(_, n)| **n == 0)
        .map(|(line, _)| line.number)
        .collect();
    assert!(dead.is_empty(), "golden lines no point reaches: {dead:?}");
}

/// D7: "The golden table lists these rows explicitly": one `allow
/// service-row` line names each row of `ServiceRow::ALL` by its name, and no
/// such line names anything else, so a new row, or a renamed one, fails here
/// until the table lists it.
#[test]
fn the_golden_table_lists_each_service_row_by_name() {
    let listed: Vec<String> = (table().into_iter())
        .filter(|line| line.outcome == "allow\tservice-row")
        .map(|line| line.cells[3].clone())
        .collect();
    let rows: Vec<String> = (ServiceRow::ALL.into_iter())
        .map(|row| format!("service:{}", row.name()))
        .collect();
    assert_eq!(listed, rows, "the Service rows the golden table lists");
}

#[test]
fn a_cell_is_any_one_or_several_values_or_a_prefix() {
    assert!(fits("*", "agent"));
    assert!(fits("agent", "agent"));
    assert!(!fits("agent", "person"));
    assert!(fits("read|network-read", "network-read"));
    assert!(!fits("read|network-read", "edit"));
    assert!(fits("service:*", "service:renew-lease"));
    assert!(!fits("service:*", "save"));
}
