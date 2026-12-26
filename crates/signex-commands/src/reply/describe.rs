//! The answer of `describe`: how a command is called and what it answers.

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Value;

use super::input_schema::input_schema;
use super::output_schema;
use crate::agent::PROTOCOL;
use crate::catalog::CommandMetadata;

/// How one command is called and what it answers with.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct DescribeReply {
    /// The version of the agent wire the schemas are for.
    pub protocol: &'static str,
    /// The command described.
    pub id: &'static str,
    /// Whether the answer has a schema.
    pub typed: bool,
    /// The JSON schema of the command's operands (`args` on the wire).
    pub input_schema: Value,
    /// The JSON schema of the reply's `data`; `null` while the command has
    /// none.
    pub output_schema: Option<Value>,
}

/// `command` described.
pub fn describe(command: &CommandMetadata) -> DescribeReply {
    let output_schema = output_schema(command.id);
    DescribeReply {
        protocol: PROTOCOL,
        id: command.id,
        typed: output_schema.is_some(),
        input_schema: input_schema(command),
        output_schema,
    }
}
