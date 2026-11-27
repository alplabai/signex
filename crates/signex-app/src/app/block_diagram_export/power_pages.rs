//! The Power tree and Budget table pages of a block diagram PDF (mockup row
//! 171, "Export PDF…" Pages): the project's power tree, read by the run
//! behind `query_power_tree`, as rows. The Power tree page is an outline in
//! the order the Power tree view draws (`power_chains`, #3184): each top
//! rail with its sources and loads, and each converter once, under its first
//! input rail, with the rails it feeds indented under it. The Budget table
//! has one row per rail with its limit, load and headroom. A rail whose
//! loads do not all state their current never prints a plain total or
//! headroom: "at least" and "at most" (#3183). The words come in from the
//! catalog, worded when the export was planned; a word with a number in it
//! is a template filled here (`fill`).

use signex_net::power_tree::{
    Converter, ConverterBranch, PowerProblem, PowerRail, PowerTopology, RailChain, power_chains,
    sources_beside,
};
use signex_output::{BlockDiagramTable, BlockDiagramTableRow};

use crate::app::core::block_diagram_panes::PowerTreeRead;

/// The pages' words in the user's language.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PowerPageWords {
    pub power_heading: String,
    pub budget_heading: String,
    /// Item, role, voltage, current, limit, share.
    pub power_columns: Vec<String>,
    /// Rail, voltage, source, limit, load, headroom.
    pub budget_columns: Vec<String>,
    pub rail: String,
    pub source: String,
    pub converter: String,
    pub load: String,
    /// A capacitor on a rail that is no load.
    pub passive: String,
    /// A value not known.
    pub unknown: String,
    /// "at least {amount}", a lower bound.
    pub at_least: String,
    /// "at most {amount}", an upper bound.
    pub at_most: String,
    /// "{input} V → {output} V", a converter's voltages.
    pub conversion: String,
    /// "In {input} W · out {output} W · loss {loss} W", a converter's watts.
    pub watts: String,
    /// "Also fed from {rails}", a converter's other inputs.
    pub also_fed: String,
    /// What keeps a rail's budget from being told, one template a kind.
    pub problems: ProblemWords,
}

/// The templates of a rail's problems (`docs/POWER_TREE.md`, "Problems"),
/// filled with the problem's parts. `several_sources` is worded for a
/// count of two or more, the only counts it is said of.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProblemWords {
    pub no_voltage: String,
    pub no_source: String,
    /// `{count}`.
    pub several_sources: String,
    /// `{designator}`.
    pub unknown_load: String,
    /// `{designator}`, `{parameter}`, `{text}`.
    pub unread: String,
    /// `{designator}`.
    pub unknown_input: String,
}

impl ProblemWords {
    /// `problem` in words.
    fn line(&self, problem: &PowerProblem) -> String {
        match problem {
            PowerProblem::NoVoltage => self.no_voltage.clone(),
            PowerProblem::NoSource => self.no_source.clone(),
            PowerProblem::SeveralSources(count) => fill(
                &self.several_sources,
                &[("count", count.to_string().as_str())],
            ),
            PowerProblem::UnknownLoad { designator } => {
                fill(&self.unknown_load, &[("designator", designator.as_str())])
            }
            PowerProblem::UnreadParameter {
                designator,
                parameter,
                text,
            } => fill(
                &self.unread,
                &[
                    ("designator", designator.as_str()),
                    ("parameter", parameter.as_str()),
                    ("text", text.as_str()),
                ],
            ),
            PowerProblem::UnknownInput { designator } => {
                fill(&self.unknown_input, &[("designator", designator.as_str())])
            }
        }
    }
}

/// The marker a template holds where `name` goes: `{name}`.
pub fn marker(name: &str) -> String {
    format!("{{{name}}}")
}

/// `template` with each `(name, value)` put in its marker's place.
fn fill(template: &str, args: &[(&str, &str)]) -> String {
    args.iter()
        .fold(template.to_string(), |text, (name, value)| {
            text.replace(&marker(name), value)
        })
}

fn amps(value: Option<f64>, words: &PowerPageWords) -> String {
    value.map_or_else(|| words.unknown.clone(), |a| format!("{a:.2} A"))
}

fn volts(rail: &PowerRail, words: &PowerPageWords) -> String {
    rail.voltage
        .map_or_else(|| words.unknown.clone(), |v| format!("{:.2} V", v.volts))
}

fn percent(share: Option<f64>, words: &PowerPageWords) -> String {
    share.map_or_else(|| words.unknown.clone(), |s| format!("{:.0} %", s * 100.0))
}

/// A rail's whole draw, or "at least" what is known of it.
fn rail_total(rail: &PowerRail, words: &PowerPageWords) -> String {
    let total = amps(Some(rail.total_a), words);
    if rail.is_complete {
        total
    } else {
        fill(&words.at_least, &[("amount", &total)])
    }
}

/// What is left of a rail's limit as a share of it, or "at most" that.
fn rail_headroom(rail: &PowerRail, words: &PowerPageWords) -> String {
    let share = rail
        .limit_a()
        .filter(|limit| *limit > 0.0)
        .and_then(|limit| rail.headroom_a().map(|left| left / limit));
    let shown = percent(share, words);
    if rail.is_complete || share.is_none() {
        shown
    } else {
        fill(&words.at_most, &[("amount", &shown)])
    }
}

fn part_name(topology: &PowerTopology, at: usize) -> String {
    topology.parts.get(at).map_or_else(String::new, |part| {
        format!("{} {}", part.designator, part.value)
            .trim()
            .to_string()
    })
}

fn row(cells: Vec<String>, indent: u8, strong: bool) -> BlockDiagramTableRow {
    BlockDiagramTableRow {
        cells,
        indent,
        strong,
        spans: false,
    }
}

/// The Power tree page: the chains, each rail with its sources, loads,
/// capacitors and converters.
pub fn power_tree_table(read: &PowerTreeRead, words: &PowerPageWords) -> BlockDiagramTable {
    let mut outline = Outline {
        read,
        words,
        rows: Vec::new(),
    };
    for chain in power_chains(&read.tree) {
        outline.rail(&chain, 0);
    }
    BlockDiagramTable {
        heading: words.power_heading.clone(),
        columns: words.power_columns.clone(),
        rows: outline.rows,
    }
}

struct Outline<'a> {
    read: &'a PowerTreeRead,
    words: &'a PowerPageWords,
    rows: Vec<BlockDiagramTableRow>,
}

impl Outline<'_> {
    /// A row of `cells` (the rest left empty) at `indent`.
    fn push(&mut self, cells: Vec<String>, indent: u8, strong: bool) {
        self.rows.push(row(cells, indent, strong));
    }

    /// A line of words across the row at `indent` (a problem, a
    /// converter's watts), kept out of the column widths.
    fn line(&mut self, words: String, indent: u8) {
        self.rows.push(BlockDiagramTableRow {
            spans: true,
            ..row(vec![words], indent, false)
        });
    }

    /// The rail of `chain` at `indent`, its problems, then what hangs off
    /// it. Its sources are those drawn beside it (`sources_beside`), so a
    /// converter is printed once, as a branch under its input.
    fn rail(&mut self, chain: &RailChain, indent: u8) {
        let (read, words) = (self.read, self.words);
        let rail = &read.tree.rails[chain.rail];
        let cells = vec![
            rail.net.clone(),
            words.rail.clone(),
            volts(rail, words),
            rail_total(rail, words),
            amps(rail.limit_a(), words),
        ];
        self.push(cells, indent, true);
        let inner = indent.saturating_add(1);
        for problem in &rail.problems {
            self.line(words.problems.line(problem), inner);
        }
        for source in sources_beside(&read.tree, rail) {
            let role = if source.is_converter {
                &words.converter
            } else {
                &words.source
            };
            let cells = vec![
                part_name(&read.topology, source.part),
                role.clone(),
                String::new(),
                String::new(),
                amps(source.limit_a, words),
            ];
            self.push(cells, inner, false);
        }
        for load in chain.loads.iter().filter_map(|&at| rail.loads.get(at)) {
            // A share of a draw not all known would overstate the load.
            let share = load
                .current_a
                .filter(|_| rail.is_complete && rail.total_a > 0.0)
                .map(|current| current / rail.total_a);
            let cells = vec![
                part_name(&read.topology, load.part),
                words.load.clone(),
                String::new(),
                amps(load.current_a, words),
                String::new(),
                percent(share, words),
            ];
            self.push(cells, inner, false);
        }
        for &part in &rail.passive {
            let cells = vec![part_name(&read.topology, part), words.passive.clone()];
            self.push(cells, inner, false);
        }
        for branch in &chain.converters {
            self.converter(branch, rail, inner);
        }
    }

    /// A converter under its first input rail `input`, at `indent`: its
    /// voltages, what it draws, its output limit, its watts and its other
    /// inputs, then the rails it feeds.
    fn converter(&mut self, branch: &ConverterBranch, input: &PowerRail, indent: u8) {
        let (read, words) = (self.read, self.words);
        let converter = &read.tree.converters[branch.converter];
        let output = converter
            .outputs
            .first()
            .and_then(|net| read.tree.rail(net));
        let drawn = input
            .loads
            .iter()
            .find(|load| load.part == converter.part)
            .and_then(|load| load.current_a);
        let limit = output
            .and_then(|rail| rail.sources.iter().find(|s| s.part == converter.part))
            .and_then(|source| source.limit_a);
        let cells = vec![
            part_name(&read.topology, converter.part),
            words.converter.clone(),
            conversion(input, output, words),
            amps(drawn, words),
            amps(limit, words),
        ];
        self.push(cells, indent, false);
        let detail = indent.saturating_add(1);
        for line in [
            converter_watts(converter, words),
            also_fed(converter, words),
        ]
        .into_iter()
        .flatten()
        {
            self.line(line, detail);
        }
        for output in &branch.outputs {
            self.rail(output, detail);
        }
    }
}

/// "12.00 V → 3.30 V", or not known.
fn conversion(input: &PowerRail, output: Option<&PowerRail>, words: &PowerPageWords) -> String {
    match (input.voltage, output.and_then(|rail| rail.voltage)) {
        (Some(from), Some(to)) => {
            let from = format!("{:.2}", from.volts);
            let to = format!("{:.2}", to.volts);
            fill(
                &words.conversion,
                &[("input", from.as_str()), ("output", to.as_str())],
            )
        }
        _ => words.unknown.clone(),
    }
}

/// "In 2.40 W · out 2.11 W · loss 0.29 W", when all three are known.
fn converter_watts(converter: &Converter, words: &PowerPageWords) -> Option<String> {
    let watts = |w: f64| format!("{w:.2}");
    let input = watts(converter.input_w?);
    let output = watts(converter.output_w?);
    let loss = watts(converter.loss_w()?);
    Some(fill(
        &words.watts,
        &[
            ("input", input.as_str()),
            ("output", output.as_str()),
            ("loss", loss.as_str()),
        ],
    ))
}

/// "Also fed from VB_5V", the converter's inputs after its first.
fn also_fed(converter: &Converter, words: &PowerPageWords) -> Option<String> {
    let others: Vec<&str> = converter
        .inputs
        .iter()
        .skip(1)
        .map(String::as_str)
        .collect();
    let rails = others.join(", ");
    (!others.is_empty()).then(|| fill(&words.also_fed, &[("rails", rails.as_str())]))
}

/// The Budget table page: one row per rail.
pub fn budget_table(read: &PowerTreeRead, words: &PowerPageWords) -> BlockDiagramTable {
    let rows = read
        .tree
        .rails
        .iter()
        .map(|rail| {
            let source = match rail.sources.as_slice() {
                [one] => part_name(&read.topology, one.part),
                _ => words.unknown.clone(),
            };
            row(
                vec![
                    rail.net.clone(),
                    volts(rail, words),
                    source,
                    amps(rail.limit_a(), words),
                    rail_total(rail, words),
                    rail_headroom(rail, words),
                ],
                0,
                false,
            )
        })
        .collect();
    BlockDiagramTable {
        heading: words.budget_heading.clone(),
        columns: words.budget_columns.clone(),
        rows,
    }
}

#[cfg(test)]
#[path = "power_pages_tests.rs"]
mod tests;
