//! The message ids of the Signex catalog and the values that carry them.
//!
//! UI-free: no Fluent, ICU or locale dependency, so a domain crate or the
//! application core can report a [`MessageId`] with its arguments without
//! rendering it (epic #2326, decision of 2026-11-15). `signex-i18n`
//! renders them and re-exports everything here under the same paths.

mod translatable;
mod types;

pub use translatable::{MessageRenderer, Translatable};
pub use types::{Arg, ArgValue, EXTENSION_MESSAGE_PREFIX, LocalNumber, MessageId, UserText};

/// Every message id, defined together with a list of them so a new id cannot
/// be left out of the consistency tests. This is the only non-test place
/// `MessageId::new` is called (it is crate-private).
/// `define_ids! { LIST; … }` defines one area's ids in an `area_ids` file;
/// `ids` re-exports them.
macro_rules! define_ids {
    ($list:ident; $($name:ident = $id:literal;)+) => {
        $(pub const $name: crate::MessageId = crate::MessageId::new($id);)+

        /// Every id above.
        #[cfg(any(test, feature = "test-support"))]
        pub(crate) const $list: &[crate::MessageId] = &[$($name),+];
    };
    (pub mod $module:ident { $($name:ident = $id:literal;)+ }) => {
        /// The message ids; each lives in `signex-i18n`'s `locales/en-US/`.
        pub mod $module {
            use crate::MessageId;

            $(pub const $name: MessageId = MessageId::new($id);)+

            /// Every id above.
            #[cfg(any(test, feature = "test-support"))]
            pub(crate) const ALL: &[MessageId] = &[$($name),+];
        }
    };
    ($($name:ident = $id:literal;)+) => {
        /// The message ids; each lives in `signex-i18n`'s `locales/en-US/`.
        pub mod ids {
            use crate::MessageId;

            pub use crate::area_ids::*;

            $(pub const $name: MessageId = MessageId::new($id);)+

            /// Every id above.
            #[cfg(any(test, feature = "test-support"))]
            pub(crate) const ALL: &[MessageId] = &[$($name),+];
        }
    };
}

mod area_ids;

define_ids! {
    DIALOG_NEW_PROJECT_NEXT = "dialog-new-project-next";
    DIALOG_NEW_PROJECT_BACK = "dialog-new-project-back";
    DIALOG_NEW_PROJECT_SKIP = "dialog-new-project-skip";
    DIALOG_NEW_PROJECT_STEP_OF = "dialog-new-project-step-of";
    LANGUAGE_SYSTEM_DEFAULT = "language-system-default";
    MENU_FILE = "menu-file";
}

include!("command_ids.rs");
include!("menu_ids.rs");
include!("shortcut_ids.rs");
include!("key_ids.rs");

/// Every defined id, across the id modules, for the catalog consistency
/// tests in `signex-i18n`.
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub fn all_ids() -> Vec<MessageId> {
    ids::ALL
        .iter()
        .chain(command_ids::ALL)
        .chain(menu_ids::ALL)
        .chain(shortcut_ids::ALL)
        .chain(key_ids::ALL)
        .copied()
        .chain(area_ids::area_lists())
        .collect()
}

#[cfg(test)]
mod extension_id_tests {
    use super::*;

    /// #2495: the `ext-` namespace is the extensions' own, so an extension's
    /// `.ftl` file can never shadow a built-in message.
    #[test]
    fn no_built_in_message_id_is_in_the_extension_namespace() {
        for id in all_ids() {
            assert!(!id.is_extension(), "{}", id.as_str());
        }
    }

    #[test]
    fn an_extension_message_id_is_ext_then_an_identifier() {
        for id in ["ext-example-notes-title", "ext-a1-b_c"] {
            let made = MessageId::extension(id).expect("an extension id");
            assert_eq!(made.as_str(), id);
            assert!(made.is_extension());
        }
        for id in ["", "ext-", "menu-file", "ext-Example", "ext-a.b", "ext a"] {
            assert!(MessageId::extension(id).is_none(), "{id:?}");
        }
    }
}
