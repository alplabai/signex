//! `DistributorClients`: the host of [`crate::NativeDistributors`] with the
//! real distributors behind it. Stored keys are read here, by the client that
//! signs a request with them, and go no further.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use signex_library::adapters::open::{LibraryKind, peek_library_mode};
use signex_library::distributors::digikey::{DIGIKEY_AUTH_URL, DIGIKEY_TOKEN_URL, DigiKeyAuth};
use signex_library::distributors::{DigiKeyAdapter, JlcpcbAdapter, LcscAdapter, MouserAdapter};
use signex_library::ports::Secret;
use signex_library::{
    ClientResult, ClientUnavailable, DistributorAdapter, DistributorSource, LibraryError,
    LocalGitAdapter, SharedTransport,
};

use crate::DistributorHost;
use crate::digikey_client::{ENV_CLIENT_ID, client_credentials};
use crate::digikey_sign_in::{Browse, CancelHandle, Outcome, run_blocking};
use crate::http_transport::ReqwestTransport;

/// Redirect URI handed to `DigiKeyAuth` for the refresh-token grant. The
/// grant never redirects; the value only has to be a valid URL.
const DIGIKEY_REFRESH_REDIRECT: &str = "http://localhost";

/// A part every Mouser key can look up.
const KNOWN_MPN: &str = "RC0805FR-0710KL";
const MOUSER_SEARCH_URL: &str = "https://api.mouser.com/api/v1/search/keyword";

/// Why this run leaves the person's keychain alone, if it does.
type KeychainClosed = fn() -> Option<&'static str>;

/// The distributors over the network, with the keys of the OS keychain.
pub struct DistributorClients {
    browse: Box<Browse>,
    keychain_closed: KeychainClosed,
}

impl DistributorClients {
    /// `browse` opens a web address for the person or says why it did not.
    /// `keychain_closed` is asked before each use of the keychain.
    pub fn new(
        browse: impl Fn(&str) -> Result<(), String> + Send + Sync + 'static,
        keychain_closed: KeychainClosed,
    ) -> Self {
        Self {
            browse: Box::new(browse),
            keychain_closed,
        }
    }
}

impl DistributorHost for DistributorClients {
    fn open(&self, path: &Path) -> Result<LocalGitAdapter, LibraryError> {
        // A file that does not parse is not refused here: the opener says why.
        if matches!(peek_library_mode(path), Ok(LibraryKind::Database)) {
            return Err(LibraryError::InvalidData(format!(
                "{} lives on a library server (mode = database) and cannot be used here, \
                 which needs the library's local files",
                path.display()
            )));
        }
        LocalGitAdapter::open(path)
    }

    /// `enabled` is the Distributor APIs list; a distributor that is not on
    /// it is off. Credentials come from the OS keyring (Mouser, DigiKey
    /// refresh token) and the environment (DigiKey client id and secret).
    fn client(&self, listing: &str, enabled: &[DistributorSource]) -> ClientResult {
        let source = priced_source(listing, enabled)?;
        let uses_keyring = matches!(
            source,
            DistributorSource::DigiKey | DistributorSource::Mouser
        );
        if uses_keyring && let Some(why) = (self.keychain_closed)() {
            let label = source.listing_name();
            return Err(ClientUnavailable::NotConfigured(format!("{label}: {why}")));
        }
        client_of(source, ReqwestTransport::shared())
    }

    fn test_key(&self, source: DistributorSource, key: &Secret) -> Result<(), String> {
        if source != DistributorSource::Mouser {
            return Err(format!("{} takes no API key", source.listing_name()));
        }
        let http = ReqwestTransport::shared();
        let mouser = MouserAdapter::with_api_key(MOUSER_SEARCH_URL, key.expose(), None, http);
        let found = mouser.lookup_by_mpn(KNOWN_MPN);
        found.map(|_| ()).map_err(|error| error.to_string())
    }

    fn sign_in(
        &self,
        source: DistributorSource,
        cancel: Arc<AtomicBool>,
    ) -> Result<Option<String>, String> {
        if source != DistributorSource::DigiKey {
            return Err(format!("{} has no sign-in", source.listing_name()));
        }
        let (client_id, client_secret) = client_credentials();
        let outcome = run_blocking(
            client_id,
            client_secret,
            DIGIKEY_AUTH_URL.to_owned(),
            DIGIKEY_TOKEN_URL.to_owned(),
            (self.keychain_closed)(),
            CancelHandle::from_flag(cancel),
            &*self.browse,
        );
        match outcome {
            Outcome::Connected { account_label } => Ok(Some(account_label)),
            Outcome::Cancelled => Ok(None),
            Outcome::Failed { reason } => Err(reason),
        }
    }
}

/// The distributor a listing names, when it has a client and is on.
fn priced_source(
    listing: &str,
    enabled: &[DistributorSource],
) -> Result<DistributorSource, ClientUnavailable> {
    let source = DistributorSource::from_listing_name(listing);
    if matches!(
        source,
        DistributorSource::Octopart | DistributorSource::Oemsecrets | DistributorSource::Other
    ) {
        return Err(no_client(listing));
    }
    if !enabled.contains(&source) {
        return Err(ClientUnavailable::NotConfigured(format!(
            "{} is not in the distributor order (Distributor APIs settings)",
            source.listing_name()
        )));
    }
    Ok(source)
}

fn no_client(listing: &str) -> ClientUnavailable {
    ClientUnavailable::NotConfigured(format!("no pricing client for distributor {listing:?}"))
}

fn client_of(source: DistributorSource, http: SharedTransport) -> ClientResult {
    match source {
        DistributorSource::DigiKey => {
            let (id, secret) = client_credentials();
            if id.is_empty() {
                return Err(ClientUnavailable::AuthMissing(format!(
                    "DigiKey client id missing; set {ENV_CLIENT_ID}"
                )));
            }
            let auth = DigiKeyAuth::new(id, secret, DIGIKEY_REFRESH_REDIRECT, http)
                .map_err(|e| ClientUnavailable::AuthMissing(format!("DigiKey: {e}")))?;
            Ok(Arc::new(DigiKeyAdapter::new(auth, None)))
        }
        DistributorSource::Mouser => MouserAdapter::from_keyring(None, http)
            .map(|a| Arc::new(a) as Arc<dyn DistributorAdapter>)
            .map_err(|e| ClientUnavailable::AuthMissing(format!("Mouser: {e}"))),
        DistributorSource::Lcsc => Ok(Arc::new(LcscAdapter::new(None, http))),
        DistributorSource::Jlcpcb => Ok(Arc::new(JlcpcbAdapter::new(None, http))),
        DistributorSource::Octopart | DistributorSource::Oemsecrets | DistributorSource::Other => {
            Err(no_client(source.listing_name()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The clients of a run that leaves the person's keychain alone.
    fn clients() -> DistributorClients {
        DistributorClients::new(
            |_| panic!("no test opens a browser"),
            || Some("the keyring is not used"),
        )
    }

    fn refusal(listing: &str, enabled: &[DistributorSource]) -> String {
        match clients().client(listing, enabled) {
            Err(ClientUnavailable::NotConfigured(why)) => why,
            Err(other) => panic!("{listing}: {other:?}"),
            Ok(_) => panic!("{listing}: expected a refusal"),
        }
    }

    #[test]
    fn unknown_and_disabled_distributors_are_not_configured() {
        let enabled = [DistributorSource::Lcsc];

        assert_eq!(
            refusal("Farnell", &enabled),
            "no pricing client for distributor \"Farnell\""
        );
        assert_eq!(
            refusal("Mouser", &enabled),
            "Mouser is not in the distributor order (Distributor APIs settings)"
        );
        assert!(
            clients().client("lcsc", &enabled).is_ok(),
            "enabled keyless client"
        );
        assert!(
            clients().client("L.C.S.C", &enabled).is_ok(),
            "name is normalised"
        );
    }

    #[test]
    fn a_closed_keychain_leaves_its_distributors_not_configured() {
        for source in [DistributorSource::Mouser, DistributorSource::DigiKey] {
            let label = source.listing_name();
            assert_eq!(
                refusal(label, &[source]),
                format!("{label}: the keyring is not used")
            );
        }
    }

    /// A distributor without that kind of account is refused by name, and
    /// nothing is sent or opened.
    #[test]
    fn a_distributor_without_that_account_is_refused_by_name() {
        let key = Secret::new("k".into());

        let tested = clients().test_key(DistributorSource::Lcsc, &key);
        let signed_in = clients().sign_in(DistributorSource::Mouser, Arc::default());

        assert_eq!(tested, Err("LCSC takes no API key".to_owned()));
        assert_eq!(signed_in, Err("Mouser has no sign-in".to_owned()));
    }
}
