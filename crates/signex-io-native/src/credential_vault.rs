//! `NativeVault`: the `CredentialVault` port over a keychain. The
//! configurator hands in the person's, with its own refusals; a test hands in
//! a stand-in, so no test touches the real one.

use signex_io::{EffectScope, Reply};
use signex_library::distributors::digikey::DigiKeyAuth;
use signex_library::distributors::keyring::{
    KeyringError, KeyringStore, delete_library_token, write_library_token,
};
use signex_library::ports::{CredentialChange, CredentialName, CredentialOutcome, CredentialVault};

/// Where credentials are kept.
pub trait Keychain: Send + Sync {
    /// Keep `secret` under `name`, in place of an earlier one.
    ///
    /// # Errors
    ///
    /// Why it is not kept, in words for the person and without the secret.
    fn keep(&self, name: &CredentialName, secret: &str) -> Result<(), String>;

    /// Forget what is kept under `name`; nothing kept is no error.
    ///
    /// # Errors
    ///
    /// Why it is still kept.
    fn forget(&self, name: &CredentialName) -> Result<(), String>;
}

/// The keychain of the operating system.
#[derive(Debug, Clone, Copy, Default)]
pub struct OsKeychain;

impl Keychain for OsKeychain {
    fn keep(&self, name: &CredentialName, secret: &str) -> Result<(), String> {
        let kept = match name {
            CredentialName::LibraryToken { account } => write_library_token(account, secret),
            CredentialName::MouserKey => mouser_key().and_then(|entry| entry.set_secret(secret)),
            CredentialName::DigiKeySignIn => {
                digikey_sign_in().and_then(|entry| entry.set_secret(secret))
            }
        };
        kept.map_err(|error| error.to_string())
    }

    fn forget(&self, name: &CredentialName) -> Result<(), String> {
        let forgotten = match name {
            CredentialName::LibraryToken { account } => delete_library_token(account),
            CredentialName::MouserKey => mouser_key().and_then(|entry| entry.delete()),
            CredentialName::DigiKeySignIn => {
                let forgotten = DigiKeyAuth::remove_stored_refresh_token();
                return forgotten.map_err(|error| error.to_string());
            }
        };
        forgotten.map_err(|error| error.to_string())
    }
}

/// The entry `MouserAdapter::from_keyring` reads.
fn mouser_key() -> Result<KeyringStore, KeyringError> {
    KeyringStore::for_provider("mouser", "default")
}

/// The entry `DigiKeyAuth` keeps its refresh token in.
fn digikey_sign_in() -> Result<KeyringStore, KeyringError> {
    KeyringStore::for_provider("digikey", "refresh")
}

pub struct NativeVault {
    keychain: Box<dyn Keychain>,
}

impl NativeVault {
    pub fn new(keychain: Box<dyn Keychain>) -> Self {
        Self { keychain }
    }
}

impl CredentialVault for NativeVault {
    fn change(
        &self,
        _scope: &EffectScope,
        change: CredentialChange,
        reply: Reply<CredentialOutcome>,
    ) {
        reply.send(match change {
            CredentialChange::Keep { name, secret } => self.keychain.keep(&name, secret.expose()),
            CredentialChange::Forget(name) => self.keychain.forget(&name),
        });
    }
}
