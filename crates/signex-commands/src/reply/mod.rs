//! The typed replies (#2326): what a command answers with as `data`, as a
//! type whose JSON schema `describe` serves. The schema is derived from the
//! type, never written by hand. A command without one is on the shrink-only
//! list `scripts/untyped-replies.txt`. See `docs/CLI.md`, "Command schemas".

use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::Serialize;
use serde_json::Value;
use signex_types::check::CheckReport;

mod added_objects;
mod board_limit;
mod board_objects;
mod board_string;
mod describe;
mod documents;
mod input_schema;
mod job_gerber;
mod length_tuning;
mod mechanical_pairs;
mod rule_sets;
#[cfg(test)]
mod tests;

pub use added_objects::SheetObjectsReply;
pub use board_limit::{BoardCoordinateLimitReply, BoardLimitItem, BoardLimitOutside};
pub use board_objects::{
    BoardDimensionReply, BoardObjectReply, BoardOriginReply, BoardPourSliceReply,
};
pub use board_string::{BoardStringBox, BoardStringFace, BoardStringReply};
pub use describe::{DescribeReply, describe};
pub use documents::{DocumentList, DocumentProject, DocumentRow, ListedDocument, SaveRefused};
pub use job_gerber::{JobEditReply, JobGerberReply, JobGerberSettings};
pub use length_tuning::{LengthTuningReply, TunedNet, UntunedNet};
pub use mechanical_pairs::{MechanicalPairPart, MechanicalPairRow, MechanicalPairsReply};
pub use rule_sets::{RuleSetReply, RuleSetRow, RuleSetUseRow};

/// The answer of the commands [`Self::COMMANDS`] names.
pub trait CommandReply: Serialize + JsonSchema {
    const COMMANDS: &'static [&'static str];
}

impl CommandReply for BoardCoordinateLimitReply {
    const COMMANDS: &'static [&'static str] = &["project_set_board_coordinate_limit"];
}

impl CommandReply for BoardDimensionReply {
    const COMMANDS: &'static [&'static str] = &["add_board_dimension"];
}

impl CommandReply for BoardObjectReply {
    const COMMANDS: &'static [&'static str] =
        &["add_board_arc", "add_board_pad", "add_board_string"];
}

impl CommandReply for BoardOriginReply {
    const COMMANDS: &'static [&'static str] = &["move_board_origin"];
}

impl CommandReply for BoardPourSliceReply {
    const COMMANDS: &'static [&'static str] = &["slice_board_pours"];
}

impl CommandReply for BoardStringReply {
    const COMMANDS: &'static [&'static str] = &["set_board_string"];
}

impl CommandReply for CheckReport {
    const COMMANDS: &'static [&'static str] = &["check_drc", "check_erc", "check_requirements"];
}

impl CommandReply for DescribeReply {
    const COMMANDS: &'static [&'static str] = &["describe"];
}

impl CommandReply for DocumentList {
    const COMMANDS: &'static [&'static str] = &["list_documents"];
}

impl CommandReply for LengthTuningReply {
    const COMMANDS: &'static [&'static str] = &["tune_diff_pair", "tune_net_length"];
}

impl CommandReply for RuleSetReply {
    const COMMANDS: &'static [&'static str] = &["rules_set_unapply"];
}

impl CommandReply for MechanicalPairsReply {
    const COMMANDS: &'static [&'static str] = &["set_mechanical_pair"];
}

impl CommandReply for JobGerberReply {
    const COMMANDS: &'static [&'static str] = &["set_job_gerber_legend_clip"];
}

impl CommandReply for SheetObjectsReply {
    const COMMANDS: &'static [&'static str] = &[
        "add_bus_entry",
        "add_harness_connector",
        "add_harness_entry",
        "add_harness_wire",
        "add_sheet_drawing",
        "add_sheet_table",
        "split_wire",
    ];
}

/// A reply type: the commands it answers, and its schema.
type TypedReply = (&'static [&'static str], fn() -> Value);

const fn typed<T: CommandReply>() -> TypedReply {
    (T::COMMANDS, schema_of::<T>)
}

const TYPED: &[TypedReply] = &[
    typed::<BoardCoordinateLimitReply>(),
    typed::<BoardDimensionReply>(),
    typed::<BoardObjectReply>(),
    typed::<BoardOriginReply>(),
    typed::<BoardPourSliceReply>(),
    typed::<BoardStringReply>(),
    typed::<CheckReport>(),
    typed::<DescribeReply>(),
    typed::<DocumentList>(),
    typed::<LengthTuningReply>(),
    typed::<RuleSetReply>(),
    typed::<MechanicalPairsReply>(),
    typed::<JobGerberReply>(),
    typed::<SheetObjectsReply>(),
];

/// The schema of what `T` serialises to.
fn schema_of<T: JsonSchema>() -> Value {
    SchemaSettings::draft2020_12()
        .for_serialize()
        .into_generator()
        .into_root_schema_for::<T>()
        .to_value()
}

/// The JSON schema of the answer of command `id`; `None` while it has no
/// reply type.
pub fn output_schema(id: &str) -> Option<Value> {
    TYPED
        .iter()
        .find(|(commands, _)| commands.contains(&id))
        .map(|(_, schema)| schema())
}

/// The commands with a reply type.
pub fn typed_command_ids() -> impl Iterator<Item = &'static str> {
    TYPED
        .iter()
        .flat_map(|(commands, _)| commands.iter().copied())
}

/// `reply` as the `data` of a reply line. A converted handler answers
/// through this, so it cannot answer with a type no schema is served for.
pub fn reply_data<T: CommandReply>(reply: &T) -> Result<Value, String> {
    serde_json::to_value(reply).map_err(|error| format!("the answer could not be written: {error}"))
}
