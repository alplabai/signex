//! Shared config-root resolver for signex's on-disk preference files.
//!
//! Four files persist independently under the same OS-native config
//! directory: `prefs.json` ([`crate::fonts`]), `keyboard_shortcuts.toml`
//! (`crate::keymap::profile`), `distributors.toml`
//! (`crate::library::settings::persistence`), and `global_libraries.toml`
//! (`crate::panels::components_panel::global_prefs`). Each of those
//! modules used to compute `dirs::config_dir().join("signex")` itself;
//! this module hoists that one shared computation — and its test
//! redirect — so there is a single place that decides *where* signex's
//! config directory is. Each file keeps its own name, its own `None`
//! fallback, and its own error handling (issue #440).
//!
//! Resolves to:
//! - Windows: `%APPDATA%\signex\`
//! - macOS:   `~/Library/Application Support/signex/`
//! - Linux:   `$XDG_CONFIG_HOME/signex/` (or `~/.config/signex/`)
//!
//! `None` when the platform has no config directory to offer at all
//! (`dirs::config_dir()` returned `None` — rare: a stripped-down sandbox
//! or CI runner, a daemon with neither `$HOME` nor `$XDG_CONFIG_HOME`).
//! None of the four callers has a CWD fallback on `None` — each decides
//! its own behaviour; see their own doc comments.

use std::path::PathBuf;
use std::sync::Mutex;

/// True when the test/dev redirect gate is active for this build:
/// signex-app's own unit-test build (`cfg(test)`) or the
/// `__internal_tests` feature (activated for every crate that links
/// signex-app as a dev-dependency — see `Cargo.toml`). Written once here
/// so no call site re-derives the predicate. [`config_root`] uses it
/// directly; [`crate::fonts`] also uses it to decide whether its
/// one-shot legacy-prefs migration should run at all — that migration
/// must not touch the developer's real config directory during a test
/// run (issue #437).
pub(crate) fn is_test_redirect_active() -> bool {
    cfg!(test) || cfg!(feature = "__internal_tests")
}

/// Resolve the directory signex's per-user config files live under.
///
/// Under the test/dev redirect ([`is_test_redirect_active`]), returns one
/// shared per-process tempdir instead of the real OS config directory —
/// `<tmp>/signex-test-prefs-<pid>/` — so all four config files land under
/// the same throwaway root during a test run and none of them read or
/// write the developer's real config directory. Originally
/// `fonts::prefs_path`-only (#437), hoisted to cover all four resolvers
/// in #440.
///
/// The redirect root is cleared the first time this process resolves it,
/// so a folder left behind by an earlier process that had the same PID
/// cannot leak stale files into this run (#1820). Later calls in the same
/// process return the same root untouched, so tests in one process still
/// share it.
///
/// A [`set_config_root_override`] beats both: every config file then lives
/// under that root, in a test build too. In this crate's unit tests a
/// `scoped::TestConfigRoot` beats all three on its own thread (#4133).
pub fn config_root() -> Option<PathBuf> {
    #[cfg(test)]
    if let Some(root) = scoped::current() {
        return Some(root);
    }
    let mut state = lock_state();
    match &*state {
        RootState::Overridden(root) => return Some(root.clone()),
        RootState::Unread => *state = RootState::Read,
        RootState::Read => {}
    }
    drop(state);
    unoverridden_root()
}

/// The root a test run's override must leave alone: the per-process test
/// redirect. Test builds only, so production code cannot bypass an override.
/// Does not count as a config read.
#[cfg(any(test, feature = "__internal_tests"))]
pub fn default_config_root() -> Option<PathBuf> {
    unoverridden_root()
}

/// The user's own config root, whatever [`set_config_root_override`] says:
/// for the documented carve-outs from a headless run's throwaway root
/// (`docs/CLI.md`, "Security"), all read-only: the Python-cell answers a
/// run holding `run-cells` runs cells by
/// (`crate::headless::user_cell_trust_answers`, #2977); and, only for a run
/// given `--rules`, the rule profile it names (`crate::headless::read_run_rule_profile` through
/// `crate::rule_profiles::user_profiles_dir`, #3625). Does not count as a
/// config read. Nothing else may use it.
///
/// Under the test redirect it is the folder [`TEST_USER_CONFIG_ROOT_ENV`]
/// names, else the redirect root: a `signex-cli` binary built with the
/// redirect feature (any workspace test build) still never reaches the real
/// config, and its end-to-end test can stand a folder in for the user's.
pub fn user_config_root() -> Option<PathBuf> {
    if is_test_redirect_active() {
        return std::env::var_os(TEST_USER_CONFIG_ROOT_ENV)
            .map(PathBuf::from)
            .or_else(unoverridden_root);
    }
    unoverridden_root()
}

/// The person's own data folder, for what this computer keeps beside every
/// project: the Python runtime (Q61) and the personal records. A test build
/// uses its config root, a headless run's throwaway one included.
pub(crate) fn data_root() -> Option<PathBuf> {
    if is_test_redirect_active() {
        return config_root();
    }
    os_data_root()
}

/// The person's own data folder, whatever [`set_config_root_override`]
/// says: for one read-only carve-out from a headless run's throwaway root
/// (`docs/CLI.md`, "Security"), the record of the one project the run opened
/// (`crate::configure::native::person_records_port`, #4205). Nothing else
/// may use it. Under the test redirect it is [`user_config_root`].
pub(crate) fn user_data_root() -> Option<PathBuf> {
    if is_test_redirect_active() {
        return user_config_root();
    }
    os_data_root()
}

fn os_data_root() -> Option<PathBuf> {
    dirs::data_local_dir().map(|dir| dir.join("signex"))
}

/// The variable a test build reads for [`user_config_root`]; ignored
/// outside the test redirect.
pub const TEST_USER_CONFIG_ROOT_ENV: &str = "SIGNEX_TEST_USER_CONFIG_ROOT";

/// The test redirect in a test build, the OS config directory otherwise.
fn unoverridden_root() -> Option<PathBuf> {
    #[cfg(any(test, feature = "__internal_tests"))]
    if is_test_redirect_active() {
        return Some(test_redirect_root().clone());
    }
    dirs::config_dir().map(|dir| config_root_for_dir(&dir))
}

/// Whether the process has read a config path yet, or runs under a headless
/// override (#1926). One lock, so a first read and an override cannot race:
/// an override set after a read would leave earlier readers (the cached
/// prefs path) pointing at the real root.
enum RootState {
    Unread,
    Read,
    Overridden(PathBuf),
}

static STATE: Mutex<RootState> = Mutex::new(RootState::Unread);

fn lock_state() -> std::sync::MutexGuard<'static, RootState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Why [`set_config_root_override`] refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigRootOverrideError {
    /// The root must not depend on the working directory.
    NotAbsolute(PathBuf),
    /// A config file was already resolved against the default root.
    AfterFirstRead,
    /// The process already has an override.
    AlreadySet(PathBuf),
}

impl std::fmt::Display for ConfigRootOverrideError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAbsolute(root) => {
                write!(f, "config root override {} is not absolute", root.display())
            }
            Self::AfterFirstRead => {
                f.write_str("config root override set after a config file was already read")
            }
            Self::AlreadySet(root) => {
                write!(f, "config root already overridden to {}", root.display())
            }
        }
    }
}

impl std::error::Error for ConfigRootOverrideError {}

/// Point every config file of this process (prefs, recovery folder, recent
/// projects, keyboard shortcuts, `global_libraries.toml`,
/// `distributors.toml`, rule profiles, window geometry) at `root`, for a
/// headless run that must not touch the user's real config. Call it once,
/// first thing in `main`: it is refused once any config path has been
/// resolved. Under an override the legacy-prefs and
/// paste-designators migrations do not run and the OS keyring is not used
/// (see [`is_override_active`]). The folder is not created here.
pub fn set_config_root_override(root: PathBuf) -> Result<(), ConfigRootOverrideError> {
    if !root.is_absolute() {
        return Err(ConfigRootOverrideError::NotAbsolute(root));
    }
    let mut state = lock_state();
    match &*state {
        RootState::Unread => {
            *state = RootState::Overridden(root);
            Ok(())
        }
        RootState::Read => Err(ConfigRootOverrideError::AfterFirstRead),
        RootState::Overridden(set) => Err(ConfigRootOverrideError::AlreadySet(set.clone())),
    }
}

/// What a credential lookup answers under an override: the OS keyring is the
/// user's real store, so a headless run neither reads nor writes it.
pub const KEYRING_UNUSED_UNDER_OVERRIDE: &str =
    "not configured: the OS keyring is not used under an isolated config root";

/// Whether this process runs under [`set_config_root_override`]. Anything
/// that would reach user state outside the config root (the OS keyring) or
/// rewrite the user's files (a migration) checks this and stays off.
pub fn is_override_active() -> bool {
    matches!(*lock_state(), RootState::Overridden(_))
}

/// The per-process test redirect root, emptied once per process on first
/// use (#1820).
#[cfg(any(test, feature = "__internal_tests"))]
fn test_redirect_root() -> &'static PathBuf {
    static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let root = std::env::temp_dir().join(format!("signex-test-prefs-{}", std::process::id()));
        clear_stale_root(&root);
        root
    })
}

/// Remove whatever an earlier process left at `root` — a folder of config
/// files, or even a plain file. Panics if it cannot: a test run on top of
/// stale prefs fails later and far less clearly.
#[cfg(any(test, feature = "__internal_tests"))]
fn clear_stale_root(root: &std::path::Path) {
    let removed = match std::fs::symlink_metadata(root) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(root),
        Ok(_) => std::fs::remove_file(root),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    };
    if let Err(err) = removed {
        panic!("clear stale test config root {}: {err}", root.display());
    }
}

/// Join the `signex` subdirectory onto an arbitrary base directory.
///
/// [`config_root`] uses this for the real OS config dir, and it's the
/// one place the two `config_path_for_dir` test helpers
/// (`keymap::profile`, `library::settings::persistence`) get the same
/// join from — before #440 hoisted this, production went through
/// `config_root()` while those two test helpers still hardcoded
/// `base.join("signex")` themselves, so a rename of the folder here
/// would have silently diverged production from the tests that are
/// supposed to prove it (#440 review).
pub fn config_root_for_dir(base: &std::path::Path) -> PathBuf {
    base.join("signex")
}

/// Per-test config roots (#1750). The per-process redirect above is one
/// directory shared by every test thread, so two tests that write the same
/// config file race on it. A test that needs a file of its own takes an
/// [`isolated::IsolatedConfigRoot`]: while it lives, the resolvers that
/// consult it (`crate::keymap::config_path` and
/// `components_panel::global_prefs::prefs_path`) answer with a
/// private directory on that thread. [`config_root`] itself is deliberately
/// not redirected: `fonts::prefs_path` caches its answer for the whole
/// process, and a per-thread root must never leak into that cache. Only the
/// calling thread is redirected, so this covers synchronous `update` paths,
/// not work a spawned `Task` does on another thread.
#[cfg(test)]
pub(crate) mod isolated {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    thread_local! {
        static ROOT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    }

    static NEXT: AtomicU64 = AtomicU64::new(0);

    pub(crate) fn current() -> Option<PathBuf> {
        ROOT.with(|root| root.borrow().clone())
    }

    pub(crate) struct IsolatedConfigRoot {
        root: PathBuf,
    }

    impl IsolatedConfigRoot {
        pub(crate) fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "signex-test-prefs-{}-isolated-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&root).expect("create isolated config root");
            ROOT.with(|slot| {
                let mut slot = slot.borrow_mut();
                assert!(slot.is_none(), "isolated config roots do not nest");
                *slot = Some(root.clone());
            });
            Self { root }
        }
    }

    impl Drop for IsolatedConfigRoot {
        fn drop(&mut self) {
            ROOT.with(|slot| *slot.borrow_mut() = None);
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }
}

/// A whole config root of one test thread (#4133). Unlike [`isolated`], it
/// redirects [`config_root`] itself, so every config file, the prefs file a
/// booted app reads included (`fonts::prefs_path` skips its cache for it),
/// lives in a fresh folder. Work handed to `io_ports::worker` carries it
/// along to the worker thread.
#[cfg(test)]
pub(crate) mod scoped {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};

    thread_local! {
        static ROOT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    }

    /// This thread's root, when a [`TestConfigRoot`] or a carried job set one.
    pub(crate) fn current() -> Option<PathBuf> {
        ROOT.with(|root| root.borrow().clone())
    }

    /// A fresh empty config root for this thread while it lives; the one
    /// before it is back after it drops, and its folder is removed.
    #[must_use = "the thread's config root goes back when the guard drops"]
    pub(crate) struct TestConfigRoot {
        dir: tempfile::TempDir,
        previous: Option<PathBuf>,
    }

    impl TestConfigRoot {
        /// Point this thread's config root at a new empty folder.
        pub(crate) fn fresh() -> Self {
            let dir = tempfile::Builder::new()
                .prefix("signex-test-scope-")
                .tempdir()
                .expect("a temp folder for the test's config root");
            let root = dir.path().to_path_buf();
            let previous = ROOT.with(|slot| slot.replace(Some(root)));
            Self { dir, previous }
        }

        /// The folder this thread's config files live in.
        pub(crate) fn path(&self) -> &Path {
            self.dir.path()
        }
    }

    impl Drop for TestConfigRoot {
        fn drop(&mut self) {
            let previous = self.previous.take();
            ROOT.with(|root| *root.borrow_mut() = previous);
        }
    }

    /// `job`, run on any thread with the root of the thread that made it.
    pub(crate) fn carry<T: 'static>(
        job: impl FnOnce() -> T + Send + 'static,
    ) -> impl FnOnce() -> T + Send + 'static {
        let carried = current();
        move || {
            // Pool threads are reused: the worker's own root comes back.
            struct Restore(Option<PathBuf>);
            impl Drop for Restore {
                fn drop(&mut self) {
                    let previous = self.0.take();
                    ROOT.with(|root| *root.borrow_mut() = previous);
                }
            }
            let _restore = Restore(ROOT.with(|root| root.replace(carried)));
            job()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_is_active_under_the_crates_own_test_build() {
        assert!(is_test_redirect_active());
    }

    #[test]
    fn resolves_to_the_shared_per_process_tempdir_under_test() {
        let root = config_root().expect("test redirect always resolves");
        assert!(root.starts_with(std::env::temp_dir()));
        assert!(
            root.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("signex-test-prefs-"))
        );
    }

    #[test]
    fn an_isolated_root_is_private_to_its_thread_and_gone_after_drop() {
        let shared = crate::keymap::config_path().unwrap();
        let isolated = isolated::IsolatedConfigRoot::new();
        let mine = crate::keymap::config_path().unwrap();
        assert_ne!(mine, shared);
        assert!(mine.parent().unwrap().exists());
        let seen_elsewhere = std::thread::spawn(|| crate::keymap::config_path().unwrap())
            .join()
            .unwrap();
        assert_eq!(seen_elsewhere, shared);
        assert_eq!(config_root().unwrap(), shared.parent().unwrap());
        drop(isolated);
        assert_eq!(crate::keymap::config_path().unwrap(), shared);
        assert!(!mine.parent().unwrap().exists());
    }

    /// #4133: a test config root redirects `config_root` and the prefs file
    /// on its thread and in a job carried from it, nowhere else; nested, the
    /// outer one is back after the inner one drops, and none after both.
    #[test]
    fn a_test_config_root_is_this_threads_and_its_carried_jobs_only() {
        let shared = config_root().unwrap();
        let outer = scoped::TestConfigRoot::fresh();
        assert_eq!(config_root().unwrap(), outer.path());
        assert_eq!(
            crate::fonts::prefs_file_path(),
            outer.path().join("prefs.json")
        );
        let elsewhere = std::thread::spawn(|| config_root().unwrap())
            .join()
            .unwrap();
        assert_eq!(elsewhere, shared);
        let carried = std::thread::spawn(scoped::carry(|| config_root().unwrap()))
            .join()
            .unwrap();
        assert_eq!(carried, outer.path());

        let inner = scoped::TestConfigRoot::fresh();
        assert_eq!(config_root().unwrap(), inner.path());
        let inner_path = inner.path().to_path_buf();
        drop(inner);
        assert!(!inner_path.exists());
        assert_eq!(config_root().unwrap(), outer.path());
        drop(outer);
        assert_eq!(config_root().unwrap(), shared);
    }

    /// #3969: the folders Signex keeps its settings and data under follow
    /// the XDG rules on Linux, as they did with `dirs` 5: an absolute
    /// `XDG_CONFIG_HOME` / `XDG_DATA_HOME`, else `~/.config` and
    /// `~/.local/share`. A move here would hide every user's settings.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_os_config_and_data_folders_follow_the_xdg_rules() {
        let home = PathBuf::from(std::env::var_os("HOME").expect("HOME is set"));
        let xdg = |var: &str, fallback: &str| {
            std::env::var_os(var)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
        };
        assert_eq!(dirs::home_dir(), Some(home.clone()));
        assert_eq!(dirs::config_dir(), Some(xdg("XDG_CONFIG_HOME", ".config")));
        assert_eq!(
            dirs::data_local_dir(),
            Some(xdg("XDG_DATA_HOME", ".local/share"))
        );
    }

    /// #3969: on macOS the same folders sit under `~/Library/Application
    /// Support`, as they did with `dirs` 5.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_os_config_and_data_folders_are_application_support_on_macos() {
        let home = PathBuf::from(std::env::var_os("HOME").expect("HOME is set"));
        let support = home.join("Library/Application Support");
        assert_eq!(dirs::home_dir(), Some(home.clone()));
        assert_eq!(dirs::config_dir(), Some(support.clone()));
        assert_eq!(dirs::data_local_dir(), Some(support));
    }
}
