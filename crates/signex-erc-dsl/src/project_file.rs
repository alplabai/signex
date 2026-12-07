//! A project's own ERC rule file: which names it may be saved under, which
//! one is used, and how its text becomes rules.
//!
//! Run ERC and `signex-batch erc` both go through these. Neither reads here:
//! each side passes the read it is allowed to make.

use std::fmt::Display;
use std::path::{Path, PathBuf};

/// The names the project's rules may be saved under, first found wins.
pub const DSL_FILES: [&str; 2] = ["erc.dsl", "signex.erc.dsl"];

/// The first of [`DSL_FILES`] in `dir` that `probe` answers for, with that
/// answer. `probe` is the caller's read: `None` for "not there, try the
/// next name", `Some` for a file that is, whatever came of reading it.
pub fn locate<T>(dir: &Path, mut probe: impl FnMut(&Path) -> Option<T>) -> Option<(PathBuf, T)> {
    DSL_FILES.iter().find_map(|name| {
        let path = dir.join(name);
        probe(&path).map(|found| (path, found))
    })
}

/// The rules `source` holds, compiled, or one line per error, each led by
/// `ERC DSL:` as both callers say them.
pub fn compile(source: &str) -> Result<Vec<signex_erc::engine::EvalFn>, Vec<String>> {
    crate::parse_validate_compile_to_eval_fns(source).map_err(|errors| {
        errors
            .into_iter()
            .map(|e| format!("ERC DSL: {e}"))
            .collect()
    })
}

/// The line for a rule file that could not be read.
pub fn read_failure(path: &Path, why: impl Display) -> String {
    format!("ERC DSL: failed to read {}: {why}", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_name_the_probe_answers_for_wins() {
        let mut asked = Vec::new();
        let found = locate(Path::new("/p"), |path| {
            asked.push(path.to_path_buf());
            path.ends_with("signex.erc.dsl").then_some(7)
        });
        assert_eq!(found, Some((Path::new("/p").join("signex.erc.dsl"), 7)));
        assert_eq!(asked.len(), 2);
        let first = locate(Path::new("/p"), |_| Some(1));
        assert_eq!(first, Some((Path::new("/p").join("erc.dsl"), 1)));
        assert_eq!(locate::<u8>(Path::new("/p"), |_| None), None);
    }

    #[test]
    fn a_bad_rule_file_is_one_prefixed_line_per_error() {
        let lines = match compile("this is not a rule") {
            Ok(_) => panic!("garbage must not compile"),
            Err(lines) => lines,
        };
        assert!(!lines.is_empty());
        assert!(lines.iter().all(|l| l.starts_with("ERC DSL: ")));
    }

    #[test]
    fn a_read_failure_names_the_file_and_the_reason() {
        let path = Path::new("/p").join("erc.dsl");
        assert_eq!(
            read_failure(&path, "denied"),
            format!("ERC DSL: failed to read {}: denied", path.display())
        );
    }
}
