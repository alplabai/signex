//! Which DigiKey client id and secret this computer connects with.
//!
//! A release build carries a built-in client_id only, baked at compile
//! time from `SIGNEX_BUILTIN_DIGIKEY_CLIENT_ID` (empty in a dev build). No
//! client_secret is ever in the binary: it comes only from the
//! environment's `SIGNEX_DIGIKEY_CLIENT_SECRET`, and without one the
//! exchange goes as a public PKCE client. The environment's
//! `SIGNEX_DIGIKEY_CLIENT_ID` (the user's own app registration) overrides
//! the built-in id ([`client_credentials`], mockup row 149).

/// Environment variable that holds the DigiKey OAuth client_id.
pub(crate) const ENV_CLIENT_ID: &str = "SIGNEX_DIGIKEY_CLIENT_ID";
/// Environment variable that holds the DigiKey OAuth client_secret.
pub(crate) const ENV_CLIENT_SECRET: &str = "SIGNEX_DIGIKEY_CLIENT_SECRET";

/// The built-in client_id of a release build: the build variable
/// `SIGNEX_BUILTIN_DIGIKEY_CLIENT_ID` at compile time, empty when unset.
const BUILTIN_CLIENT_ID: &str = match option_env!("SIGNEX_BUILTIN_DIGIKEY_CLIENT_ID") {
    Some(id) => id,
    None => "",
};

/// The DigiKey client_id and client_secret to connect with: the
/// environment's client id when set, else the built-in id of a release build
/// (mockup row 149); the secret is the environment's, or empty. Both empty
/// in a dev build started without the variables; the caller treats an empty
/// client_id as "not configured" and surfaces a clear failure.
pub(crate) fn client_credentials() -> (String, String) {
    resolve_credentials(
        std::env::var(ENV_CLIENT_ID).ok(),
        std::env::var(ENV_CLIENT_SECRET).ok(),
        BUILTIN_CLIENT_ID,
    )
}

/// The resolution order behind [`client_credentials`]: a set environment
/// client id overrides the built-in id; the secret is only ever the
/// environment's, since none is built in. A built-in id with no secret is
/// configured and connects as a public PKCE client.
fn resolve_credentials(
    env_id: Option<String>,
    env_secret: Option<String>,
    built_in_id: &str,
) -> (String, String) {
    let id = env_id
        .filter(|id| client_id_configured(id))
        .unwrap_or_else(|| built_in_id.to_owned());
    if !client_id_configured(&id) {
        return (String::new(), String::new());
    }
    (id, env_secret.unwrap_or_default())
}

/// Whether a client id is usable: the one test the flow and the settings
/// card share.
pub(crate) fn client_id_configured(client_id: &str) -> bool {
    !client_id.is_empty()
}

/// Whether a DigiKey client id is present, from the environment or built
/// in. Blocking-free but an environment read: call it when the settings are
/// made, never in a view.
pub fn digikey_client_configured() -> bool {
    client_id_configured(&client_credentials().0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(id: &str, secret: &str) -> (String, String) {
        (id.to_owned(), secret.to_owned())
    }

    /// Mockup row 149, Caner 2026-11-25: with no environment client id the
    /// built-in id is used, with the environment's secret or none at all.
    #[test]
    fn the_built_in_id_is_used_without_an_environment_client_id() {
        let built_in = "built-in-id";
        assert_eq!(
            resolve_credentials(None, None, built_in),
            pair("built-in-id", "")
        );
        assert_eq!(
            resolve_credentials(None, Some("env-secret".into()), built_in),
            pair("built-in-id", "env-secret")
        );
        assert_eq!(
            resolve_credentials(Some(String::new()), Some("env-secret".into()), built_in),
            pair("built-in-id", "env-secret"),
            "an empty environment id is no override; the secret is the environment's"
        );
    }

    /// Mockup row 149: the environment's client id overrides the built-in
    /// id and brings its own secret.
    #[test]
    fn an_environment_client_id_overrides_the_built_in_id() {
        let built_in = "built-in-id";
        assert_eq!(
            resolve_credentials(Some("env-id".into()), Some("env-secret".into()), built_in),
            pair("env-id", "env-secret")
        );
        assert_eq!(
            resolve_credentials(Some("env-id".into()), None, built_in),
            pair("env-id", ""),
        );
    }

    /// Mockup row 149: with neither an environment id nor a built-in one
    /// (a dev build), the id is empty: the card's error state.
    #[test]
    fn neither_an_environment_nor_a_built_in_id_is_not_configured() {
        // The card and the sign-in share this one test of the client id.
        let (id, secret) = resolve_credentials(None, Some("env-secret".into()), "");
        assert!(!client_id_configured(&id));
        assert_eq!(secret, "");
    }

    /// Caner 2026-11-25: no secret is built in, so a built-in id alone is
    /// configured and Connect goes as a public PKCE client.
    #[test]
    fn a_built_in_id_without_a_secret_is_configured_as_a_public_client() {
        let (id, secret) = resolve_credentials(None, None, "built-in-id");
        assert!(client_id_configured(&id), "{id}");
        assert_eq!(secret, "");
    }
}
