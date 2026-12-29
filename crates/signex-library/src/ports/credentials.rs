//! `CredentialVault`: keeps the person's keys and tokens. It gives none back:
//! the adapters that sign a request read them on their own side of the port.

use std::fmt;

use signex_io::{EffectScope, Reply};

/// The person's stored credentials.
pub trait CredentialVault: Send + Sync {
    fn change(
        &self,
        scope: &EffectScope,
        change: CredentialChange,
        reply: Reply<CredentialOutcome>,
    );
}

/// `Err` is why the vault did not do it, in words for the person. It never
/// holds the secret.
pub type CredentialOutcome = Result<(), String>;

#[derive(Debug)]
pub enum CredentialChange {
    /// Keep `secret`, in place of an earlier one.
    Keep {
        name: CredentialName,
        secret: Secret,
    },
    /// Forget it. One that is not kept is no error.
    Forget(CredentialName),
}

/// Which credential. A closed list, so no caller names a keychain entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CredentialName {
    MouserKey,
    DigiKeySignIn,
    /// A library server's token, under the account that binds it to that
    /// server's origin (`adapters::database::keychain_account`).
    LibraryToken {
        account: String,
    },
}

/// A secret on its way to the vault. `Debug` never shows it.
pub struct Secret(String);

impl Secret {
    pub fn new(secret: String) -> Self {
        Self(secret)
    }

    /// The secret itself, for the adapter that stores or sends it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_prints_no_secret() {
        let change = CredentialChange::Keep {
            name: CredentialName::MouserKey,
            secret: Secret::new("hunter2".into()),
        };

        let printed = format!("{change:?}");

        assert!(printed.contains("MouserKey"), "{printed}");
        assert!(!printed.contains("hunter2"), "{printed}");
    }
}
