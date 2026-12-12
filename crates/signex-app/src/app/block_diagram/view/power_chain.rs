//! The Power tree as one chain (#3184, mockup row 171): source → rail →
//! loads, and each converter drawn once after its first input rail with its
//! voltages, its output budget and its in / out / loss line, followed by the
//! rails it feeds. The order is `signex_net::power_tree::power_chains`; this
//! module only draws it. Also the words of a rail's problems (#3183).

use iced::widget::{Column, Row, column};
use iced::{Alignment, Element, Widget as _};
use signex_i18n::{Localized, UserText, ids, t};
use signex_net::power_tree::{
    Converter, ConverterBranch, PowerProblem, PowerRail, PowerTree, RailChain, sources_beside,
};

use super::power_tree::{
    Items, amps, arrow, loads, note, part_card, part_name, percent, rail_card, sources, strong,
    with_limit_use,
};
use super::{Look, SP};
use crate::app::block_diagram::TabEvent;
use crate::app::block_diagram::state::PowerTreeRead;

/// A rail of the chain: the sources drawn beside it (for a rail under a
/// converter, the ones other than converters, such as a connector that
/// also feeds it), its card, then its loads and its converters' branches.
/// Every card is `width` px wide.
pub(super) fn chain_row<'a>(
    look: Look<'a>,
    read: &'a PowerTreeRead,
    chain: &RailChain,
    picked: Option<&str>,
    width: f32,
) -> Element<'a, TabEvent> {
    let rail = &read.tree.rails[chain.rail];
    let is_picked = picked == Some(rail.net.as_str());
    let mut line: Row<Element<'a, TabEvent>> = Row::new().spacing(SP.m).align_y(Alignment::Center);
    if let Some(list) = sources(look, read, rail, width) {
        line = line.push(list.boxed()).push(arrow(look));
    }
    line = line.push(rail_card(look, rail, is_picked, width));
    if chain.loads.is_empty() && chain.converters.is_empty() {
        return line.boxed();
    }
    let mut after: Items<'a> = loads(look, read, rail, &chain.loads, width);
    for branch in &chain.converters {
        after = after.push(converter_branch(look, read, branch, picked, width));
    }
    line.push(arrow(look)).push(after.boxed()).boxed()
}

/// How many card columns [`chain_row`] draws `chain` across: its sources
/// (or the line that it has none), its rail, then the widest of its loads
/// and its converters' branches. An arrow sits between two columns.
pub(super) fn chain_columns(tree: &PowerTree, chain: &RailChain) -> usize {
    let rail = &tree.rails[chain.rail];
    let beside = rail.sources.is_empty() || sources_beside(tree, rail).next().is_some();
    let branches = chain.converters.iter().map(|branch| {
        let outputs = branch.outputs.iter().map(|o| chain_columns(tree, o));
        1 + outputs.max().unwrap_or(0)
    });
    let after = branches.fold(usize::from(!chain.loads.is_empty()), usize::max);
    usize::from(beside) + 1 + after
}

/// A converter's card, then the rails it feeds.
fn converter_branch<'a>(
    look: Look<'a>,
    read: &'a PowerTreeRead,
    branch: &ConverterBranch,
    picked: Option<&str>,
    width: f32,
) -> Element<'a, TabEvent> {
    let mut line: Row<Element<'a, TabEvent>> = Row::new()
        .push(converter_card(look, read, branch.converter, width))
        .spacing(SP.m)
        .align_y(Alignment::Center);
    if !branch.outputs.is_empty() {
        let mut outputs: Items<'a> = Column::new().spacing(SP.s);
        for output in &branch.outputs {
            outputs = outputs.push(chain_row(look, read, output, picked, width));
        }
        line = line.push(arrow(look)).push(outputs.boxed());
    }
    line.boxed()
}

/// The converter at `place` (mockup row 171): its part, "Converter · η
/// 88 %", "12.00 V → 3.30 V", what it draws from its input, its first
/// output's draw against its limit, and "In 2.40 W · out 2.11 W · loss
/// 0.29 W" when that is known. A converter with several inputs names the
/// others.
fn converter_card<'a>(
    look: Look<'a>,
    read: &'a PowerTreeRead,
    place: usize,
    width: f32,
) -> Element<'a, TabEvent> {
    let tree = &read.tree;
    let converter = &tree.converters[place];
    let input = converter.inputs.first().and_then(|net| tree.rail(net));
    let output = converter.outputs.first().and_then(|net| tree.rail(net));
    let kind = match converter.efficiency {
        Some(efficiency) => t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_CONVERTER_EFFICIENCY,
            "percent" => percent(efficiency)),
        None => look.t(ids::BLOCK_DIAGRAM_POWER_CONVERTER),
    };
    let name = UserText::new(part_name(&read.topology, converter.part));
    let mut body: Items<'a> = column![strong(look, name), note(look, kind)];
    if let Some(line) = conversion(look, input, output) {
        body = body.push(note(look, line));
    }
    if let Some(input) = input {
        body = body.push(note(look, input_draw(look, input, converter.part)));
    }
    if let Some((rail, limit)) = output_limit(output, converter) {
        body = with_limit_use(look, body, rail, limit);
    }
    for line in [converter_watts(look, converter), also_fed(look, converter)]
        .into_iter()
        .flatten()
    {
        body = body.push(note(look, line));
    }
    part_card(look, body, converter.part, width)
}

/// "12.00 V → 3.30 V", when both rails' voltages are known.
fn conversion(
    look: Look<'_>,
    input: Option<&PowerRail>,
    output: Option<&PowerRail>,
) -> Option<Localized> {
    let from = input?.voltage?;
    let to = output?.voltage?;
    Some(t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_CONVERSION,
        "input" => format!("{:.2}", from.volts), "output" => format!("{:.2}", to.volts)))
}

/// The converter's first output rail and its limit there, when it has one.
fn output_limit<'a>(
    output: Option<&'a PowerRail>,
    converter: &Converter,
) -> Option<(&'a PowerRail, f64)> {
    let rail = output?;
    let source = rail.sources.iter().find(|s| s.part == converter.part)?;
    Some((rail, source.limit_a.filter(|limit| *limit > 0.0)?))
}

/// "In 2.40 W · out 2.11 W · loss 0.29 W", when all three are known.
fn converter_watts(look: Look<'_>, converter: &Converter) -> Option<Localized> {
    let input_w = converter.input_w?;
    let output_w = converter.output_w?;
    let loss_w = converter.loss_w()?;
    Some(t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_CONVERTER_WATTS,
        "input" => watts(input_w), "output" => watts(output_w), "loss" => watts(loss_w)))
}

/// "Also fed from VB_5V", the converter's inputs after its first.
fn also_fed(look: Look<'_>, converter: &Converter) -> Option<Localized> {
    let others: Vec<&str> = converter
        .inputs
        .iter()
        .skip(1)
        .map(String::as_str)
        .collect();
    (!others.is_empty()).then(
        || t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_CONVERTER_ALSO_FED, "rails" => others.join(", ")),
    )
}

/// What converter `part` draws from `input`: "Draws 0.20 A from VIN_12V",
/// or that it is not known.
fn input_draw(look: Look<'_>, input: &PowerRail, part: usize) -> Localized {
    let drawn = input
        .loads
        .iter()
        .find(|load| load.part == part)
        .and_then(|load| load.current_a);
    match drawn {
        Some(current) => t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_CONVERTER_DRAWS,
            "amps" => amps(current), "rail" => input.net.as_str()),
        None => look.t(ids::BLOCK_DIAGRAM_POWER_UNKNOWN_DRAW),
    }
}

/// Watts with two decimals, the mockup's "2.40 W".
fn watts(value: f64) -> String {
    format!("{value:.2}")
}

/// What keeps a rail's budget from being told, in words (`docs/POWER_TREE.md`,
/// "Problems").
pub(super) fn problem_line(look: Look<'_>, problem: &PowerProblem) -> Localized {
    match problem {
        PowerProblem::NoVoltage => look.t(ids::BLOCK_DIAGRAM_POWER_PROBLEM_NO_VOLTAGE),
        PowerProblem::NoSource => look.t(ids::BLOCK_DIAGRAM_POWER_PROBLEM_NO_SOURCE),
        PowerProblem::SeveralSources(count) => {
            t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_PROBLEM_SEVERAL_SOURCES, "count" => *count)
        }
        PowerProblem::UnknownLoad { designator } => {
            t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_PROBLEM_UNKNOWN_LOAD,
                "designator" => designator.as_str())
        }
        PowerProblem::UnreadParameter {
            designator,
            parameter,
            text,
        } => t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_PROBLEM_UNREAD,
            "designator" => designator.as_str(),
            "parameter" => parameter.as_str(),
            "text" => text.as_str()),
        PowerProblem::UnknownInput { designator } => {
            t!(look.i18n, ids::BLOCK_DIAGRAM_POWER_PROBLEM_UNKNOWN_INPUT,
                "designator" => designator.as_str())
        }
    }
}
