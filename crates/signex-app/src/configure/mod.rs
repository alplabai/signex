//! The configurator surface (ADR-0006 H6 and "Where the adapters live"): a
//! host's entry point builds the driven ports here and hands them to
//! [`crate::launch::run_configured`] or [`crate::app::Signex::configure_ports`].
//! Only [`native`] names an adapter crate; the GUI and CLI adapter code
//! never do. A port set carries ports only: admission, the confine rule
//! and the scopes it stamps are the core's, and no configurator, Pro's
//! included, can set, widen or mint them.
//!
//! [`Admitted`] is named here so a binary built on this crate can see that
//! it cannot make one:
//!
//! ```
//! fn takes(_: &signex_app::configure::Admitted) {}
//! ```
//!
//! ```compile_fail,E0624
//! use signex_commands::capability::Capability;
//! let scope: signex_io::EffectScope = todo!();
//! let _ = signex_app::configure::Admitted::stamp(scope, Capability::Save);
//! ```
//!
//! ```compile_fail,E0451
//! use signex_commands::capability::Capability;
//! let scope: signex_io::EffectScope = todo!();
//! let _ = signex_app::configure::Admitted { scope, capability: Capability::Save };
//! ```
//!
//! Nor can it copy one, so a job handed a stamp holds the only one and a
//! performer that consumes it cannot be opened twice from it:
//!
//! ```compile_fail,E0277
//! fn copy(stamp: &signex_app::configure::Admitted) -> signex_app::configure::Admitted {
//!     Clone::clone(stamp)
//! }
//! ```

pub mod native;

pub use crate::app::core::ports::admission::Admitted;
pub use crate::app::core::ports::effect::{MissingPort, PortSet, RequiredPort};
