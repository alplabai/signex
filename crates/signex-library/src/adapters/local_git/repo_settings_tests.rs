//! #2343, #3109: a library repository gets the line-ending guard and the
//! footprint diff driver at init and, for one an older build made, on open.
//! Each is written only when missing.

use super::repo_settings::{
    AUTOCRLF_KEY, prepare_existing_repo_with, prepare_new_repo_with, sets_conversion,
};
use super::*;
use crate::import_snapshot::{
    BYTES_AS_WRITTEN_ATTRIBUTE, FOOTPRINT_DIFF_ATTRIBUTE, FOOTPRINT_TEXTCONV_KEY,
    footprint_textconv_command, textconv_program_command,
};
use crate::library_file::{FORMAT_TOKEN, LibrarySection};
use crate::manifest::{LibraryMode, UsersConfig, WorkflowConfig};

const GIT: LibraryInitOptions = LibraryInitOptions {
    enable_git: true,
    use_lfs: false,
};

fn manifest() -> SnxlibManifest {
    SnxlibManifest {
        format: FORMAT_TOKEN.into(),
        library_id: uuid::Uuid::now_v7(),
        library: LibrarySection {
            name: "Lib".into(),
            description: None,
            ..Default::default()
        },
        mode: LibraryMode::default(),
        workflow: WorkflowConfig::default(),
        users: UsersConfig::default(),
        classes: Vec::new(),
    }
}

fn local_config(root: &Path) -> git2::Config {
    git2::Repository::open(root)
        .unwrap()
        .config()
        .unwrap()
        .open_level(git2::ConfigLevel::Local)
        .unwrap()
}

fn local_string(root: &Path, key: &str) -> Option<String> {
    local_config(root).get_string(key).ok()
}

fn head_blob(root: &Path, name: &str) -> Vec<u8> {
    let repo = git2::Repository::open(root).unwrap();
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let entry = tree.get_path(Path::new(name)).unwrap();
    repo.find_blob(entry.id()).unwrap().content().to_vec()
}

/// Paths `git status` reports as anything but clean.
fn changed_paths(root: &Path) -> Vec<String> {
    let repo = git2::Repository::open(root).unwrap();
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).include_ignored(false);
    let statuses = repo.statuses(Some(&mut options)).unwrap();
    statuses
        .iter()
        .filter(|entry| entry.status() != git2::Status::CURRENT)
        .filter_map(|entry| entry.path().ok().map(str::to_owned))
        .collect()
}

/// A repository an older build made: one commit of `Lib.snxlib`, no
/// `.gitattributes`, no Signex settings.
fn older_repo() -> tempfile::TempDir {
    crate::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Lib.snxlib"), "format = \"snxlib/2\"\n").unwrap();
    let repo = git2::Repository::init(dir.path()).unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("Lib.snxlib")).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let who = git2::Signature::now("Signex Test", "test@example.org").unwrap();
    repo.commit(Some("HEAD"), &who, &who, "older", &tree, &[])
        .unwrap();
    dir
}

fn set_local(root: &Path, key: &str, value: &str) {
    local_config(root).set_str(key, value).unwrap();
}

fn info_attributes(root: &Path) -> String {
    fs::read_to_string(root.join(".git").join("info").join("attributes")).unwrap_or_default()
}

#[test]
fn init_commits_the_guard_and_diff_lines_and_turns_autocrlf_off() {
    crate::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Lib");
    drop(LocalGitAdapter::init(root.join("Lib.snxlib"), manifest(), GIT).unwrap());

    let attributes = fs::read_to_string(root.join(GITATTRIBUTES_FILE)).unwrap();
    assert_eq!(
        attributes,
        format!("{BYTES_AS_WRITTEN_ATTRIBUTE}\n{FOOTPRINT_DIFF_ATTRIBUTE}\n")
    );
    assert_eq!(head_blob(&root, GITATTRIBUTES_FILE), attributes.as_bytes());
    assert_eq!(local_string(&root, AUTOCRLF_KEY).as_deref(), Some("false"));
    assert_eq!(changed_paths(&root), Vec::<String>::new());
}

#[test]
fn init_keeps_the_lines_an_attributes_file_already_has() {
    crate::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Lib");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join(GITATTRIBUTES_FILE), "*.pdf binary\r\n* -text\r\n").unwrap();
    drop(LocalGitAdapter::init(root.join("Lib.snxlib"), manifest(), GIT).unwrap());

    assert_eq!(
        fs::read_to_string(root.join(GITATTRIBUTES_FILE)).unwrap(),
        "*.pdf binary\r\n* -text\r\n*.snxfpt diff=snxfpt\r\n"
    );
    assert_eq!(changed_paths(&root), Vec::<String>::new());
}

#[test]
fn a_new_repo_gets_the_textconv_driver_only_when_it_names_none() {
    crate::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let repo = git2::Repository::init(dir.path()).unwrap();
    let cli = footprint_textconv_command(Path::new("signex-cli"));

    prepare_new_repo_with(&repo, dir.path(), None).unwrap();
    assert_eq!(local_string(dir.path(), FOOTPRINT_TEXTCONV_KEY), None);

    prepare_new_repo_with(&repo, dir.path(), Some(&cli)).unwrap();
    assert_eq!(
        local_string(dir.path(), FOOTPRINT_TEXTCONV_KEY).as_deref(),
        Some("'signex-cli' library textconv")
    );

    set_local(dir.path(), FOOTPRINT_TEXTCONV_KEY, "my-driver");
    set_local(dir.path(), AUTOCRLF_KEY, "true");
    prepare_new_repo_with(&repo, dir.path(), Some(&cli)).unwrap();
    assert_eq!(
        local_string(dir.path(), FOOTPRINT_TEXTCONV_KEY).as_deref(),
        Some("my-driver")
    );
    assert_eq!(
        local_string(dir.path(), AUTOCRLF_KEY).as_deref(),
        Some("true")
    );
}

/// #2343: a file the clean filter changes is committed as the blob the index
/// records, so `git status` is clean straight after the first commit. The
/// repository's info attributes outrank the `* -text` guard, so the filter
/// runs here.
#[test]
fn the_first_commit_records_the_filtered_blob_the_index_has() {
    crate::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Lib.snxlib");
    fs::write(&file, "format = \"snxlib/2\"\r\nname = \"x\"\r\n").unwrap();
    let repo = git2::Repository::init(dir.path()).unwrap();
    let info = repo.path().join("info");
    fs::create_dir_all(&info).unwrap();
    fs::write(info.join("attributes"), "* text\n").unwrap();
    drop(repo);

    LocalGitAdapter::complete_init(&file, GIT).unwrap();

    assert_eq!(
        head_blob(dir.path(), "Lib.snxlib"),
        b"format = \"snxlib/2\"\nname = \"x\"\n"
    );
    assert_eq!(changed_paths(dir.path()), Vec::<String>::new());
}

#[test]
fn an_older_repo_gets_the_lines_in_its_info_attributes_on_open() {
    let dir = older_repo();
    set_local(dir.path(), AUTOCRLF_KEY, "false");

    let first = footprint_textconv_command(Path::new("first-cli"));
    prepare_existing_repo_with(dir.path(), Some(&first)).unwrap();
    let second = textconv_program_command(Path::new("signex-textconv"));
    prepare_existing_repo_with(dir.path(), Some(&second)).unwrap();

    assert_eq!(
        info_attributes(dir.path()),
        format!("{BYTES_AS_WRITTEN_ATTRIBUTE}\n{FOOTPRINT_DIFF_ATTRIBUTE}\n")
    );
    assert!(
        !dir.path().join(GITATTRIBUTES_FILE).exists(),
        "nothing tracked"
    );
    assert_eq!(
        local_string(dir.path(), FOOTPRINT_TEXTCONV_KEY).as_deref(),
        Some("'first-cli' library textconv"),
        "the first driver stays"
    );
    assert_eq!(changed_paths(dir.path()), Vec::<String>::new());
}

/// Turning conversion off under a checkout it shaped would show every
/// converted file as changed, so the guard waits; the diff driver does not.
#[test]
fn an_older_repo_that_converts_line_endings_gets_only_the_diff_line() {
    let dir = older_repo();
    set_local(dir.path(), AUTOCRLF_KEY, "input");

    prepare_existing_repo_with(dir.path(), None).unwrap();

    assert_eq!(
        info_attributes(dir.path()),
        format!("{FOOTPRINT_DIFF_ATTRIBUTE}\n")
    );
    assert_eq!(
        local_string(dir.path(), AUTOCRLF_KEY).as_deref(),
        Some("input")
    );
    assert_eq!(local_string(dir.path(), FOOTPRINT_TEXTCONV_KEY), None);

    let attributed = older_repo();
    set_local(attributed.path(), AUTOCRLF_KEY, "false");
    fs::write(
        attributed.path().join(GITATTRIBUTES_FILE),
        "*.snxsym text eol=crlf\n",
    )
    .unwrap();
    prepare_existing_repo_with(attributed.path(), None).unwrap();
    assert_eq!(
        info_attributes(attributed.path()),
        format!("{FOOTPRINT_DIFF_ATTRIBUTE}\n")
    );
}

#[test]
fn an_older_repo_whose_attributes_carry_the_lines_gets_no_info_file() {
    let dir = older_repo();
    set_local(dir.path(), AUTOCRLF_KEY, "false");
    let tracked = format!("{BYTES_AS_WRITTEN_ATTRIBUTE}\n{FOOTPRINT_DIFF_ATTRIBUTE}\n");
    fs::write(dir.path().join(GITATTRIBUTES_FILE), &tracked).unwrap();

    prepare_existing_repo_with(dir.path(), None).unwrap();

    assert_eq!(info_attributes(dir.path()), "");
    assert_eq!(
        fs::read_to_string(dir.path().join(GITATTRIBUTES_FILE)).unwrap(),
        tracked
    );
}

#[test]
fn opening_a_library_adds_the_settings() {
    let dir = older_repo();
    set_local(dir.path(), AUTOCRLF_KEY, "false");
    let library = LibraryFile {
        layout: Default::default(),
        manifest: manifest(),
        tables: Default::default(),
    };
    fs::write(dir.path().join("Lib.snxlib"), library.write().unwrap()).unwrap();

    drop(LocalGitAdapter::open(dir.path().join("Lib.snxlib")).unwrap());

    let info = info_attributes(dir.path());
    assert!(
        info.lines().any(|l| l == FOOTPRINT_DIFF_ATTRIBUTE),
        "{info}"
    );
    assert!(
        info.lines().any(|l| l == BYTES_AS_WRITTEN_ATTRIBUTE),
        "{info}"
    );
}

#[test]
fn only_a_set_text_eol_or_crlf_attribute_converts() {
    assert!(sets_conversion("* text=auto\n"));
    assert!(sets_conversion("*.snxsym eol=lf\n"));
    assert!(sets_conversion("*.txt crlf\n"));
    assert!(sets_conversion("*.a -diff text\n"));
    assert!(!sets_conversion("* -text\n*.pdf binary\n!x\n"));
    assert!(!sets_conversion(
        "*.step filter=lfs diff=lfs merge=lfs -text\n"
    ));
    assert!(!sets_conversion("# * text\n*.x !text -crlf\n"));
    assert!(!sets_conversion("text\n"), "a pattern alone sets nothing");
}
