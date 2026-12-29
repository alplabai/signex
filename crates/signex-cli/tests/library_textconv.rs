//! End to end (#3109): a repository set up before `signex-textconv` names
//! `signex-cli library textconv` in its git settings, and its diff works.

#![allow(
    clippy::disallowed_methods,
    reason = "the test runs git on a repository set up for the CLI"
)]

use std::path::Path;
use std::process::Command;

use signex_library::import_snapshot::{FOOTPRINT_TEXTCONV_KEY, footprint_textconv_command};
use signex_library::{Footprint, FootprintFile};

/// `git <args>` in `root`, without the developer's own configuration.
fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", root.join("no-global-config"))
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf-8 diff")
}

fn footprint(len: usize) -> String {
    let mut file = FootprintFile::from_footprint(Footprint::empty("SOIC-8"));
    let uuid = file.footprints[0].uuid;
    file.attach_step_model(uuid, "SOIC-8.step", &vec![b'x'; len])
        .unwrap();
    file.to_toml_string().unwrap()
}

#[test]
fn a_repository_that_names_the_cli_verb_still_shows_its_diff() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let command = footprint_textconv_command(Path::new(env!("CARGO_BIN_EXE_signex-cli")));
    git(root, &["init", "-q"]);
    git(root, &["config", FOOTPRINT_TEXTCONV_KEY, &command]);
    std::fs::write(
        root.join(".gitattributes"),
        "* -text\n*.snxfpt diff=snxfpt\n",
    )
    .unwrap();
    std::fs::write(root.join("a.snxfpt"), footprint(100)).unwrap();
    git(root, &["add", "a.snxfpt"]);
    std::fs::write(root.join("a.snxfpt"), footprint(200)).unwrap();

    let shown = git(root, &["--no-pager", "diff"]);

    for line in [
        "-data = <deflate+base64, 100 bytes",
        "+data = <deflate+base64, 200 bytes",
    ] {
        assert!(shown.contains(line), "{shown}");
    }
}
