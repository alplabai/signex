//! [`CommandArgs`] - what a caller knows about an invocation beyond the
//! command id (#278, #1727).
//!
//! A command id behaves the same on every surface: the context menu, the
//! palette, a keystroke, a menu bar row and, later, a CLI or an agent run
//! the same id with the same effect. The arguments have two parts, and they
//! must stay apart so a CLI operand can never change what a GUI surface does:
//!
//! - [`InvocationContext`]: what a GUI surface knows about where it was
//!   invoked (the right-click point, the project a tree row stands on). Only
//!   GUI surfaces fill it.
//! - [`Operands`]: typed values a command acts on (a point to place at, a
//!   text, a library id). Only a CLI or an agent fills them; no GUI caller
//!   sets one.
//!
//! Both are plain `Clone + Debug` data a CLI could build from text: no UI
//! handles, no window ids.

use super::OperandValue;

/// Where a GUI surface invoked the command from. [`Self::default`] is what a
/// keystroke or the command palette sends.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct InvocationContext {
    /// Document point, in mm, of the right-click that opened the menu.
    /// `find_similar_objects` seeds from the object there.
    pub origin: Option<(f64, f64)>,
    /// Id of the project the invocation stands on, as `ProjectId` prints it.
    /// `open_project_options` opens that project's tab; without one it acts
    /// on the active document's project.
    pub project: Option<String>,
    /// The person's own surface runs it through the GUI translator
    /// (`command::translator`), its operands filled from what is in view: a
    /// handler does not read again what the view holds and leaves the
    /// Messages line to that surface. A deferred re-run carries it with the
    /// arguments (#2717).
    pub from_view: bool,
}

/// Values a command acts on, parsed and checked against the catalog's
/// operand descriptor
/// ([`Signex::parse_operands`](crate::app::Signex::parse_operands)); only the
/// `command` module can read or set them. GUI modules cannot construct a
/// non-empty one, so a context-menu row that carries the click point in
/// [`InvocationContext::origin`] can never trigger an operand form of the
/// same command.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Operands {
    pub(super) values: crate::app::core::operand_value::OperandValues,
    /// Each operand as the text it was given, which the agent journal keeps
    /// so a replay sends exactly what was sent (#2253).
    pub(super) texts: std::collections::BTreeMap<String, String>,
}

#[cfg(test)]
impl Operands {
    /// No operand was given: what every GUI surface dispatches with.
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The context and operands of one command invocation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CommandArgs {
    pub(crate) context: InvocationContext,
    /// Private to the `command` module: a GUI surface cannot set it, nor
    /// write a `CommandArgs { .. }` literal.
    pub(super) operands: Operands,
    /// Its caller said to replace a file, before a branch switch changed the
    /// files ([`Self::without_replacing`]).
    pub(super) agreed_before_switch: bool,
}

/// The operands that tell a command to replace the file at its target.
const REPLACING: [&str; 2] = ["overwrite", "update"];

impl CommandArgs {
    /// The same operands without the word to replace a file: a branch switch
    /// may have put another one there than its caller agreed to (#4445).
    pub(crate) fn without_replacing(&self) -> Self {
        let mut args = self.clone();
        for name in REPLACING {
            if let Some(OperandValue::Bool(replaces)) = args.operands.values.get_mut(name) {
                args.agreed_before_switch |= std::mem::take(replaces);
            }
        }
        args
    }

    /// Whether its caller's word to replace a file no longer counts.
    pub(crate) fn agreed_before_switch(&self) -> bool {
        self.agreed_before_switch
    }

    /// No context, no operands: a keystroke, the command palette or a
    /// headless run of a command that takes no operand.
    pub fn none() -> Self {
        Self::default()
    }

    /// A GUI surface's invocation: its context, and never an operand.
    pub(crate) fn in_context(context: InvocationContext) -> Self {
        Self {
            context,
            ..Self::default()
        }
    }

    /// The same invocation without the operand `name`, which the parser
    /// would have refused to leave out.
    #[cfg(test)]
    pub(crate) fn without_operand(mut self, name: &str) -> Self {
        self.operands.values.remove(name);
        self.operands.texts.remove(name);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every constructor a GUI surface uses (keymap, palette, menu bar and
    /// context menu all go through these two) leaves the operands empty.
    #[test]
    fn gui_constructors_never_set_an_operand() {
        let context = InvocationContext {
            origin: Some((1.0, 2.0)),
            project: Some("p1".to_string()),
            from_view: false,
        };
        assert!(CommandArgs::none().operands.is_empty());
        assert!(CommandArgs::in_context(context).operands.is_empty());
    }

    /// Tripwire behind the type-level guard above (`operands` is private to
    /// `command`): no GUI dispatch site names the operands: the keymap (stroke, chord and
    /// the UI keymap message), the palette and the context menu build their
    /// args only with `CommandArgs::none()` or `CommandArgs::in_context(..)`,
    /// so an operand a CLI adds later cannot fire from a click or a key.
    #[test]
    fn gui_dispatch_sites_never_name_the_operands() {
        let sites = [
            ("keymap stroke", include_str!("../dispatch/keymap.rs")),
            ("chord", include_str!("../dispatch/chord.rs")),
            ("ui keymap message", include_str!("../dispatch/ui.rs")),
            (
                "command palette",
                include_str!("../dispatch/command_palette.rs"),
            ),
            ("context menu", include_str!("../dispatch/overlay.rs")),
        ];
        for (name, source) in sites {
            for forbidden in ["operands", "Operands", "CommandArgs {"] {
                assert!(
                    !source.contains(forbidden),
                    "{name} dispatch names `{forbidden}`: a GUI surface must not set an operand"
                );
            }
        }
    }
}
