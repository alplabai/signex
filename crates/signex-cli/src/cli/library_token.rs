//! `signex-cli library token set <url> <name>` and `... remove <url> <name>`
//! (#3425): store or delete a library-server token in the OS keychain, under
//! the account a `auth = "@signex-keychain:<name>"` library reads (see
//! `docs/CLI.md`, "Library server tokens"). The token comes from standard
//! input only, so it never reaches shell history or `ps`, and it is never
//! printed, logged or put in an error.

use std::io::{self, IsTerminal, Read, Write};

use signex_library::adapters::database::keychain_account;
use signex_library::distributors::keyring::{delete_library_token, write_library_token};

/// A token is a short string; a longer stream is not one.
const MAX_TOKEN_BYTES: u64 = 16 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenAction {
    Set,
    Remove,
}

#[derive(Debug, PartialEq, Eq)]
pub struct LibraryTokenOptions {
    pub action: TokenAction,
    /// The keychain account: the server origin and the entry name.
    pub account: String,
}

/// Where tokens are kept: the OS keychain, or a fake in tests.
pub trait TokenStore {
    fn write(&self, account: &str, token: &str) -> Result<(), String>;
    fn delete(&self, account: &str) -> Result<(), String>;
}

/// The OS keychain, under the service `read_library_token` reads.
pub struct OsKeychain;

impl TokenStore for OsKeychain {
    fn write(&self, account: &str, token: &str) -> Result<(), String> {
        write_library_token(account, token).map_err(|e| e.to_string())
    }

    fn delete(&self, account: &str) -> Result<(), String> {
        delete_library_token(account).map_err(|e| e.to_string())
    }
}

/// Parse the words after `library token`: `set|remove <url> <name>`. An
/// extra word is refused without being echoed, since it may be a token typed
/// on the command line by mistake.
pub fn parse(mut args: impl Iterator<Item = String>) -> Result<LibraryTokenOptions, String> {
    let action = match args.next().as_deref() {
        Some("set") => TokenAction::Set,
        Some("remove") => TokenAction::Remove,
        Some(_) => return Err("unknown `library token` verb; the verbs are set, remove".into()),
        None => return Err("`library token` needs a verb: set, remove".into()),
    };
    let url = args.next().ok_or("`library token` needs the server url")?;
    let name = args.next().ok_or("`library token` needs the entry name")?;
    if args.next().is_some() {
        return Err(
            "unexpected extra argument: the token is read from standard input, \
             never from the command line"
                .into(),
        );
    }
    Ok(LibraryTokenOptions {
        action,
        account: account_for(&url, &name)?,
    })
}

/// The keychain account for a server url and an entry name. Only an origin
/// plus an optional path is a library url; the origin is normalised by the
/// same function the reader uses, so the default port is folded and the path
/// is ignored. Errors do not echo the url (it may carry credentials).
fn account_for(url: &str, name: &str) -> Result<String, String> {
    if name.trim().is_empty() {
        return Err("the entry name is empty".into());
    }
    if name.chars().any(char::is_control) {
        return Err("the entry name has a control character".into());
    }
    let parsed = url::Url::parse(url).map_err(|_| "the library url is not a valid url")?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("the library url must be http or https".into());
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("the library url must not carry a user name or password".into());
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err("the library url must be an origin and an optional path only".into());
    }
    keychain_account(url, name).map_err(|_| "the library url has no server origin".to_string())
}

/// Read the token: all of `input`, up to one trailing line end removed.
fn read_token(input: &mut impl Read) -> Result<String, String> {
    let mut raw = Vec::new();
    input
        .take(MAX_TOKEN_BYTES + 1)
        .read_to_end(&mut raw)
        .map_err(|e| format!("reading the token from standard input: {}", e.kind()))?;
    if raw.len() as u64 > MAX_TOKEN_BYTES {
        return Err(format!("the token is longer than {MAX_TOKEN_BYTES} bytes"));
    }
    let mut token =
        String::from_utf8(raw).map_err(|_| "the token on standard input is not UTF-8")?;
    if token.ends_with('\n') {
        token.pop();
        if token.ends_with('\r') {
            token.pop();
        }
    }
    if token.contains(['\n', '\r']) {
        return Err("the token on standard input spans more than one line".into());
    }
    if token.trim().is_empty() {
        return Err("the token on standard input is empty".into());
    }
    Ok(token)
}

/// Run the command: one JSON line with the account (never the token).
pub fn run(
    options: &LibraryTokenOptions,
    input: &mut impl Read,
    out: &mut impl Write,
    store: &dyn TokenStore,
) -> Result<bool, String> {
    let account = &options.account;
    let verb = match options.action {
        TokenAction::Set => {
            let token = read_token(input)?;
            store
                .write(account, &token)
                .map_err(|e| format!("storing the token for `{account}`: {e}"))?;
            "library token set"
        }
        TokenAction::Remove => {
            store
                .delete(account)
                .map_err(|e| format!("removing the token for `{account}`: {e}"))?;
            "library token remove"
        }
    };
    let line = serde_json::json!({ "ok": true, "command": verb, "account": account });
    writeln!(out, "{line}").map_err(|e| format!("writing to standard output: {e}"))?;
    Ok(true)
}

/// Run against the process's standard input and the OS keychain. A terminal
/// would echo what is typed, so `set` refuses to read from one.
pub fn run_os(options: &LibraryTokenOptions, out: &mut impl Write) -> Result<bool, String> {
    let stdin = io::stdin();
    if options.action == TokenAction::Set && stdin.is_terminal() {
        return Err("standard input is a terminal, which would show the token; \
             pipe it in, for example `... | signex-cli library token set <url> <name>`"
            .into());
    }
    run(options, &mut stdin.lock(), out, &OsKeychain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_library::adapters::database::KeychainReadError;
    use std::cell::RefCell;
    use std::collections::HashMap;

    const SECRET: &str = "s3cr3t-token-value";

    #[derive(Default)]
    struct FakeStore {
        items: RefCell<HashMap<String, String>>,
        fail: bool,
    }

    impl FakeStore {
        /// The reader the adapter takes, over the fake.
        fn read(&self, account: &str) -> Result<String, KeychainReadError> {
            self.items
                .borrow()
                .get(account)
                .cloned()
                .ok_or(KeychainReadError::NotFound)
        }
    }

    impl TokenStore for FakeStore {
        fn write(&self, account: &str, token: &str) -> Result<(), String> {
            if self.fail {
                return Err("OS keychain unavailable (no daemon)".into());
            }
            self.items.borrow_mut().insert(account.into(), token.into());
            Ok(())
        }

        fn delete(&self, account: &str) -> Result<(), String> {
            self.items.borrow_mut().remove(account);
            Ok(())
        }
    }

    fn options(args: &[&str]) -> Result<LibraryTokenOptions, String> {
        parse(args.iter().map(ToString::to_string))
    }

    fn set(args: &[&str], stdin: &str, store: &FakeStore) -> (Result<bool, String>, String) {
        let options = options(args).unwrap();
        let mut out = Vec::new();
        let result = run(&options, &mut stdin.as_bytes(), &mut out, store);
        (result, String::from_utf8(out).unwrap())
    }

    #[test]
    fn set_stores_under_the_origin_and_name_and_reads_back() {
        let store = FakeStore::default();
        let (result, out) = set(
            &["set", "https://lib.example.com", "team"],
            &format!("{SECRET}\n"),
            &store,
        );
        assert!(result.unwrap());
        let account = keychain_account("https://lib.example.com", "team").unwrap();
        assert_eq!(store.read(&account).unwrap(), SECRET);
        let line: serde_json::Value = serde_json::from_str(out.trim_end()).unwrap();
        assert_eq!(line["ok"], true);
        assert_eq!(line["account"], account);
        assert!(!out.contains(SECRET), "{out}");
    }

    #[test]
    fn the_url_is_normalised_like_the_reader_does() {
        let a = options(&["set", "https://Lib.Example.com:443/api/v1", "team"]).unwrap();
        let b = options(&["set", "https://lib.example.com", "team"]).unwrap();
        assert_eq!(a.account, b.account);
        assert_eq!(a.account, "https://lib.example.com team");
        let other_port = options(&["set", "https://lib.example.com:8443", "team"]).unwrap();
        assert_ne!(a.account, other_port.account);
    }

    #[test]
    fn only_an_origin_and_a_path_is_a_library_url() {
        for url in [
            "ftp://lib.example.com",
            "https://user:pw@lib.example.com",
            "https://lib.example.com/?x=1",
            "https://lib.example.com/#frag",
            "not a url",
        ] {
            let err = options(&["set", url, "team"]).unwrap_err();
            assert!(!err.contains("pw"), "{err}");
        }
        assert!(options(&["set", "https://lib.example.com", ""]).is_err());
        assert!(options(&["set", "https://lib.example.com", "  "]).is_err());
    }

    #[test]
    fn an_empty_token_is_refused_and_stores_nothing() {
        for stdin in ["", "\n", "\r\n", "   \n"] {
            let store = FakeStore::default();
            let (result, out) = set(&["set", "https://lib.example.com", "team"], stdin, &store);
            assert!(result.unwrap_err().contains("empty"));
            assert!(out.is_empty());
            assert!(store.items.borrow().is_empty());
        }
    }

    #[test]
    fn only_the_trailing_line_end_is_trimmed() {
        let store = FakeStore::default();
        let args = ["set", "https://lib.example.com", "team"];
        let account = options(&args).unwrap().account;
        for (stdin, wanted) in [
            ("tok", "tok"),
            ("tok\n", "tok"),
            ("tok\r\n", "tok"),
            (" tok \n", " tok "),
        ] {
            assert!(set(&args, stdin, &store).0.unwrap());
            assert_eq!(store.read(&account).unwrap(), wanted);
        }
        let (result, _) = set(&args, "a\nb\n", &store);
        assert!(result.unwrap_err().contains("more than one line"));
        assert_eq!(store.read(&account).unwrap(), " tok ");
    }

    #[test]
    fn the_token_is_in_no_output_and_no_error() {
        let failing = FakeStore {
            fail: true,
            ..FakeStore::default()
        };
        let (result, out) = set(
            &["set", "https://lib.example.com", "team"],
            &format!("{SECRET}\n"),
            &failing,
        );
        let err = result.unwrap_err();
        assert!(
            !err.contains(SECRET) && !out.contains(SECRET),
            "{err} {out}"
        );

        // A token typed as an argument is refused and not echoed.
        let err = options(&["set", "https://lib.example.com", "team", SECRET]).unwrap_err();
        assert!(!err.contains(SECRET), "{err}");
        assert!(err.contains("standard input"), "{err}");

        // An over-long stream is refused without echoing it.
        let long = "x".repeat(MAX_TOKEN_BYTES as usize + 1);
        let (result, out) = set(
            &["set", "https://lib.example.com", "team"],
            &long,
            &FakeStore::default(),
        );
        assert!(!result.unwrap_err().contains(&long) && out.is_empty());
    }

    #[test]
    fn remove_deletes_the_entry_and_is_idempotent() {
        let store = FakeStore::default();
        let args = ["remove", "https://lib.example.com", "team"];
        let account = options(&args).unwrap().account;
        store
            .items
            .borrow_mut()
            .insert(account.clone(), SECRET.into());
        for _ in 0..2 {
            let (result, out) = set(&args, "", &store);
            assert!(result.unwrap());
            assert!(out.contains("library token remove") && !out.contains(SECRET));
        }
        assert_eq!(store.read(&account), Err(KeychainReadError::NotFound));
    }

    #[test]
    fn the_verbs_and_operands_are_checked() {
        for (args, wanted) in [
            (&[][..], "needs a verb"),
            (&["frob"], "unknown `library token` verb"),
            (&["set"], "needs the server url"),
            (&["set", "https://lib.example.com"], "needs the entry name"),
        ] {
            let err = options(args).unwrap_err();
            assert!(err.contains(wanted), "{args:?}: {err}");
        }
    }
}
