//! The capabilities exchange: what a client may ask before its first command.

use serde::Serialize;

use super::PROTOCOL;

/// The id of the request that asks for the capabilities. It is no catalog
/// command: the socket answers it itself, and it changes nothing.
pub const HELLO: &str = "hello";

/// The `data` of the answer to [`HELLO`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hello<'a> {
    /// The protocol versions the app reads.
    pub protocols: &'a [&'a str],
    pub app_version: &'a str,
    /// The optional parts of the protocol the app has.
    pub features: &'a [&'a str],
}

impl<'a> Hello<'a> {
    /// The answer of an app of version `app_version`.
    pub const fn of(app_version: &'a str) -> Self {
        Self {
            protocols: &[PROTOCOL],
            app_version,
            features: &[],
        }
    }
}
