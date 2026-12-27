//! #4306: a folder an export writes into is listed under the export's own
//! grant first, and refused with nothing written when it is a library's
//! own folder, a library no project lists and the app has not opened.

use std::path::Path;

use signex_io::{
    ArtifactOutcome, ArtifactSink, ArtifactWrite, EffectScope, Failure, FolderListOutcome,
    PickedFolderOutcome, PickedFolderWrite, ProbeOutcome, Reply, StoreKey,
};

use super::command::CommandArgs;
use super::folder_export::{FolderFile, FolderTarget};
use super::picked_file_tests::window_app;
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::{app_workspace, bind_projects};
use crate::io_ports::FolderPick;
use crate::keymap::AppCommandId;

fn made(name: &str) -> FolderFile {
    FolderFile {
        name: name.to_string(),
        bytes: b"new".to_vec(),
    }
}

/// `folder` as a person's pick and as a command's folder outside every
/// open project.
fn both_targets(app: &Signex, folder: &Path) -> [FolderTarget; 2] {
    [
        app.admit_picked_folder(FolderPick::for_test(folder)),
        FolderTarget::outside_projects(folder),
    ]
}

/// A library's own folder, `Strobe/` holding `Strobe.snxlib`, below `dir`.
fn library_folder(dir: &Path) -> std::path::PathBuf {
    let folder = dir.join("Strobe");
    std::fs::create_dir_all(&folder).expect("the library folder");
    std::fs::write(folder.join("Strobe.snxlib"), b"library").expect("the library");
    folder
}

/// `why` is #4287's refusal of a place of the library `library`, not the
/// refusal of a folder that could not be listed.
fn refused_as_library(why: &str, library: &str) {
    let isolate = |c: &char| matches!(u32::from(*c), 0x2068 | 0x2069);
    let plain: String = why.chars().filter(|c| !isolate(c)).collect();
    let said = format!("is a place of the library {library} (");
    assert!(plain.contains(&said), "{why}");
    assert!(!why.contains("could not be checked"), "{why}");
}

/// A folder holding `Strobe.snxlib` is refused for a pick and for the
/// Outside command route, and no file lands.
#[test]
fn a_library_folder_is_refused_with_nothing_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = library_folder(dir.path());
    let app = window_app();
    for (at, target) in both_targets(&app, &folder).into_iter().enumerate() {
        let refused = target.write(vec![made("b.gbr")]).expect_err("refused");

        assert_eq!(refused.landed, 0, "target {at}");
        refused_as_library(&refused.why, "Strobe");
        assert!(
            !folder.join("b.gbr").exists(),
            "target {at}: nothing written"
        );
    }
}

/// A command's path that names the library's folder through `..`
/// (`Strobe/symbols/..`) is judged with the `..` taken out, so it is
/// refused as the folder itself is.
#[test]
fn a_library_folder_named_through_dot_dot_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let folder = library_folder(dir.path());
    std::fs::create_dir(folder.join("symbols")).expect("a kind folder");
    let named = folder.join("symbols").join("..");

    let target = FolderTarget::outside_projects(&named);
    let refused = target.write(vec![made("b.gbr")]).expect_err("refused");

    assert_eq!(refused.landed, 0);
    refused_as_library(&refused.why, "Strobe");
    assert!(!folder.join("b.gbr").exists(), "nothing written");
}

/// Only a library's own folder is refused, as #4287 refuses a known one: a
/// folder holding a library's file under another name (`out/Foo.snxlib`)
/// takes the export.
#[test]
fn a_folder_holding_a_library_file_of_another_name_takes_the_export() {
    let app = window_app();
    for at in 0..2 {
        let dir = tempfile::tempdir().expect("tempdir");
        let out = dir.path().join("out");
        std::fs::create_dir(&out).expect("the folder");
        std::fs::write(out.join("Foo.snxlib"), b"library").expect("a library file");
        let target = both_targets(&app, &out).into_iter().nth(at);

        let written = target.expect("a target").write(vec![made("b.gbr")]);

        assert_eq!(written, Ok(()), "target {at}");
        assert!(out.join("b.gbr").is_file(), "target {at}");
    }
}

/// A plain folder takes the export, whatever names it holds: a folder named
/// like a library's file is no library.
#[test]
fn a_plain_folder_takes_the_export() {
    let app = window_app();
    for at in 0..2 {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("notes.txt"), b"notes").expect("a file");
        std::fs::create_dir(dir.path().join("old.snxlib")).expect("a folder");
        let target = both_targets(&app, dir.path()).into_iter().nth(at);

        let written = target.expect("a target").write(vec![made("b.gbr")]);

        assert_eq!(written, Ok(()), "target {at}");
        assert!(dir.path().join("b.gbr").is_file(), "target {at}");
    }
}

/// A folder that is not there is made and takes the export: its listing
/// says `NotFound`, which no library is in.
#[test]
fn a_missing_folder_is_made_and_takes_the_export() {
    let app = window_app();
    for at in 0..2 {
        let dir = tempfile::tempdir().expect("tempdir");
        let out = dir.path().join("fab/out");
        let target = both_targets(&app, &out).into_iter().nth(at);

        let written = target.expect("a target").write(vec![made("b.gbr")]);

        assert_eq!(written, Ok(()), "target {at}");
        assert!(out.join("b.gbr").is_file(), "target {at}");
    }
}

/// A sink whose listing fails for another reason than a missing folder;
/// its writes would land nothing either.
struct UnlistableSink;

impl ArtifactSink for UnlistableSink {
    fn write(&self, _: &EffectScope, _: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        reply.send(Err(Failure::Io("not reached".into())));
    }

    fn write_picked(&self, _: &EffectScope, _: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        reply.send(Err(Failure::Io("not reached".into())));
    }

    fn write_picked_folder(
        &self,
        _: &EffectScope,
        _: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        reply.send(Ok(()));
    }

    fn write_folder_by_path(
        &self,
        _: &EffectScope,
        _: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        reply.send(Ok(()));
    }

    fn make_folder(&self, _: &EffectScope, _: StoreKey, reply: Reply<ArtifactOutcome>) {
        reply.send(Err(Failure::Io("not reached".into())));
    }

    fn probe(&self, _: &EffectScope, _: StoreKey, reply: Reply<ProbeOutcome>) {
        reply.send(Err(Failure::Io("not reached".into())));
    }

    fn list_folder(&self, _: &EffectScope, _: StoreKey, reply: Reply<FolderListOutcome>) {
        reply.send(Err(Failure::PermissionNeeded("denied".into())));
    }
}

/// A folder that could not be listed for another reason is refused before
/// any write is asked for: the sink's write would have said it landed.
#[test]
fn a_folder_that_cannot_be_listed_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = window_app();
    let ports =
        crate::configure::native::native_ports().with_artifact_sink(Box::new(UnlistableSink));
    app.configure_ports(ports).expect("every port is there");

    let target = app.admit_picked_folder(FolderPick::for_test(dir.path()));
    let refused = target.write(vec![made("b.gbr")]).expect_err("refused");

    assert_eq!(refused.landed, 0);
    assert!(
        refused.why.contains("could not be checked"),
        "{}",
        refused.why
    );
    assert!(refused.why.contains("denied"), "{}", refused.why);
}

/// The Project route: a library's own folder inside the open project, which
/// the project does not list, is refused with nothing written.
#[test]
fn a_project_folder_holding_an_unlisted_library_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    bind_projects(&mut app);
    let folder = library_folder(dir.path());
    assert_eq!(
        app.refuse_export_folder(&folder),
        Ok(()),
        "no list knows it"
    );
    let command = AppCommandId::new("fabrication_outputs").expect("a catalog id");
    let waiting = app.wait_for_command(&command, &CommandArgs::default());
    let target = app.admit_command_folder(&waiting, folder.clone(), None);
    assert!(matches!(target, FolderTarget::Project { .. }));

    let refused = target.write(vec![made("b.gbr")]).expect_err("refused");

    assert_eq!(refused.landed, 0);
    refused_as_library(&refused.why, "Strobe");
    assert!(!folder.join("b.gbr").exists(), "nothing written");
}

/// The exemption `is_library_place` keeps: an open project's own folder
/// `Amp/` holding an unlisted `Amp.snxlib` is the project's folder, so an
/// export into it still lands.
#[test]
fn an_open_projects_folder_holding_its_named_library_takes_the_export() {
    let dir = tempfile::tempdir().expect("tempdir");
    let amp = dir.path().join("Amp");
    std::fs::create_dir_all(&amp).expect("the project folder");
    let mut app = app_workspace(&amp.to_string_lossy(), &[]);
    bind_projects(&mut app);
    std::fs::write(amp.join("Amp.snxlib"), b"library").expect("the library");
    let command = AppCommandId::new("fabrication_outputs").expect("a catalog id");
    let waiting = app.wait_for_command(&command, &CommandArgs::default());
    let target = app.admit_command_folder(&waiting, amp.clone(), None);
    assert!(matches!(target, FolderTarget::Project { .. }));

    assert_eq!(target.write(vec![made("b.gbr")]), Ok(()));
    assert!(amp.join("b.gbr").is_file());
}

/// A sink that writes like the native one but keeps the port's default
/// listing, which lists nothing.
struct ListsNothing(signex_io_native::NativeArtifactSink);

impl ArtifactSink for ListsNothing {
    fn write(&self, scope: &EffectScope, write: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        self.0.write(scope, write, reply);
    }

    fn write_picked(
        &self,
        scope: &EffectScope,
        write: ArtifactWrite,
        reply: Reply<ArtifactOutcome>,
    ) {
        self.0.write_picked(scope, write, reply);
    }

    fn write_picked_folder(
        &self,
        scope: &EffectScope,
        write: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        self.0.write_picked_folder(scope, write, reply);
    }

    fn write_folder_by_path(
        &self,
        scope: &EffectScope,
        write: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        self.0.write_folder_by_path(scope, write, reply);
    }

    fn make_folder(&self, scope: &EffectScope, folder: StoreKey, reply: Reply<ArtifactOutcome>) {
        self.0.make_folder(scope, folder, reply);
    }

    fn probe(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ProbeOutcome>) {
        self.0.probe(scope, key, reply);
    }
}

/// #4344: a store that does not list folders (the port's default) refuses
/// the export, with nothing written, for a pick and for a command's folder.
#[test]
fn a_store_that_does_not_list_folders_refuses_the_export() {
    for at in 0..2 {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut app = window_app();
        let sink = ListsNothing(signex_io_native::NativeArtifactSink::new(Default::default()));
        let ports = crate::configure::native::native_ports().with_artifact_sink(Box::new(sink));
        app.configure_ports(ports).expect("every port is there");
        let target = match at {
            0 => app.admit_picked_folder(FolderPick::for_test(dir.path())),
            _ => {
                let command = AppCommandId::new("fabrication_outputs").expect("a catalog id");
                let waiting = app.wait_for_command(&command, &CommandArgs::default());
                app.admit_command_folder(&waiting, dir.path().to_path_buf(), None)
            }
        };

        let refused = target.write(vec![made("b.gbr")]).expect_err("refused");

        assert_eq!(refused.landed, 0, "target {at}");
        assert!(
            refused.why.contains("could not be checked"),
            "{}",
            refused.why
        );
        assert!(
            refused.why.contains("does not list folders"),
            "{}",
            refused.why
        );
        assert!(!dir.path().join("b.gbr").exists(), "target {at}");
    }
}

/// #4344: a command's folder named through a link and `..` (`p/ln/..`,
/// `ln` a link to `libs/Y/symbols`) is judged as `libs/Y`, the folder the
/// write reaches, where the text says `p`: refused, nothing written.
#[cfg(unix)]
#[test]
fn a_folder_named_through_a_link_and_dot_dot_is_judged_where_it_lies() {
    let dir = tempfile::tempdir().expect("tempdir");
    let libs = dir.path().join("libs");
    std::fs::create_dir_all(libs.join("Y/symbols")).expect("a kind folder");
    std::fs::write(libs.join("Y/Y.snxlib"), b"library").expect("a library");
    std::fs::create_dir(dir.path().join("p")).expect("a folder");
    std::os::unix::fs::symlink(libs.join("Y/symbols"), dir.path().join("p/ln")).expect("a link");
    let named = dir.path().join("p/ln/..");

    let refused = (FolderTarget::outside_projects(&named))
        .write(vec![made("b.gbr")])
        .expect_err("refused");

    assert_eq!(refused.landed, 0);
    refused_as_library(&refused.why, "Y");
    assert!(!libs.join("Y/b.gbr").exists(), "nothing written");
}

/// #4344: a picked folder that is a link to a library's own folder is
/// judged where it leads, whatever the link is called.
#[cfg(unix)]
#[test]
fn a_picked_link_to_a_library_folder_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let library = library_folder(dir.path());
    let out = dir.path().join("out");
    std::os::unix::fs::symlink(&library, &out).expect("a link");

    let target = window_app().admit_picked_folder(FolderPick::for_test(&out));
    let refused = target.write(vec![made("b.gbr")]).expect_err("refused");

    refused_as_library(&refused.why, "Strobe");
    assert!(!library.join("b.gbr").exists(), "nothing written");
}

/// #4344: an open project's own folder, named through a link (`Alias` to
/// `Amp/`, holding `Amp.snxlib` and the project's own `.snxprj`), keeps
/// the project's exemption where it resolves: a pick of it takes the
/// export.
#[cfg(unix)]
#[test]
fn an_open_project_folder_named_through_a_link_keeps_its_exemption() {
    let dir = tempfile::tempdir().expect("tempdir");
    let amp = dir.path().join("Amp");
    std::fs::create_dir_all(&amp).expect("the project folder");
    std::fs::write(amp.join("Amp.snxlib"), b"library").expect("the library");
    let alias = dir.path().join("Alias");
    std::os::unix::fs::symlink(&amp, &alias).expect("a link");
    let app = app_workspace(&alias.to_string_lossy(), &[]);
    let project_file = app.document_state.projects[0]
        .path
        .file_name()
        .expect("a name");
    std::fs::write(amp.join(project_file), b"{}").expect("the project file");

    let target = app.admit_picked_folder(FolderPick::for_test(&alias));

    assert_eq!(target.write(vec![made("b.gbr")]), Ok(()));
    assert!(amp.join("b.gbr").is_file());
}

/// #4344 review: the named text alone never exempts. With project Amp open,
/// `Amp/ln/..`, `ln` a link to `libs/Y/symbols`, spells Amp's folder but
/// resolves to `libs/Y`, which holds no `.snxprj` of Amp: refused as Y.
#[cfg(unix)]
#[test]
fn a_project_folder_spelled_through_a_link_into_a_library_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let amp = dir.path().join("Amp");
    let libs = dir.path().join("libs");
    std::fs::create_dir_all(&amp).expect("the project folder");
    std::fs::create_dir_all(libs.join("Y/symbols")).expect("a kind folder");
    std::fs::write(libs.join("Y/Y.snxlib"), b"library").expect("a library");
    std::os::unix::fs::symlink(libs.join("Y/symbols"), amp.join("ln")).expect("a link");
    let mut app = app_workspace(&amp.to_string_lossy(), &[]);
    let project_file = app.document_state.projects[0]
        .path
        .file_name()
        .expect("a name");
    std::fs::write(amp.join(project_file), b"{}").expect("the project file");
    let named = amp.join("ln").join("..");
    let command = AppCommandId::new("fabrication_outputs").expect("a catalog id");
    let waiting = app.wait_for_command(&command, &CommandArgs::default());
    let target = app.admit_command_folder(&waiting, named, None);
    assert!(
        matches!(target, FolderTarget::Outside(_)),
        "`..` goes outside"
    );

    let refused = target.write(vec![made("b.gbr")]).expect_err("refused");

    refused_as_library(&refused.why, "Y");
    assert!(!libs.join("Y/b.gbr").exists(), "nothing written");
}

/// #4344 review: a folder that is not there passes only when the folders
/// still to be made below its deepest part that is there hold no `..`.
/// `p/missing/../ln2/..`, `ln2` a link to `libs/Y/symbols`, is
/// not there now, but once the write made `p/missing` it would reach
/// `libs/Y`: refused, nothing made.
#[cfg(unix)]
#[test]
fn a_missing_folder_named_with_dot_dot_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let libs = dir.path().join("libs");
    std::fs::create_dir_all(libs.join("Y/symbols")).expect("a kind folder");
    std::fs::write(libs.join("Y/Y.snxlib"), b"library").expect("a library");
    let p = dir.path().join("p");
    std::fs::create_dir(&p).expect("a folder");
    std::os::unix::fs::symlink(libs.join("Y/symbols"), p.join("ln2")).expect("a link");
    let named = p.join("missing").join("..").join("ln2").join("..");

    let refused = (FolderTarget::outside_projects(&named))
        .write(vec![made("b.gbr")])
        .expect_err("refused");

    assert_eq!(refused.landed, 0);
    assert!(
        refused.why.contains("could not be checked"),
        "{}",
        refused.why
    );
    assert!(!p.join("missing").exists(), "nothing made");
    assert!(!libs.join("Y/b.gbr").exists(), "nothing written");
}

/// #4344: a new folder named past a folder that is there, `scripts/..`,
/// is written where the system resolves it: `scripts/../newdir` lands in
/// `newdir/` beside `scripts/`.
#[test]
fn a_new_folder_named_past_an_existing_dot_dot_is_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("scripts")).expect("a folder");
    let named = dir.path().join("scripts").join("..").join("newdir");

    let written = (FolderTarget::outside_projects(&named)).write(vec![made("b.gbr")]);

    assert_eq!(written, Ok(()));
    assert!(dir.path().join("newdir/b.gbr").is_file());
}

/// #4344: several new folders below the deepest part that is there, none
/// of them a `..` (`scripts/../out/a/b`), are made and written.
#[test]
fn several_new_folders_past_an_existing_part_are_written() {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir(dir.path().join("scripts")).expect("a folder");
    let named = dir.path().join("scripts/../out/a/b");

    let written = (FolderTarget::outside_projects(&named)).write(vec![made("b.gbr")]);

    assert_eq!(written, Ok(()));
    assert!(dir.path().join("out/a/b/b.gbr").is_file());
}

/// #4344: a `..` among the folders still to be made is refused even when
/// the part that is there was reached through a link. `p/ln2/../missing/..`,
/// `ln2` a link to `libs/Y/symbols`, would make `libs/Y/missing` and land
/// in `libs/Y`: refused, nothing made or written.
#[cfg(unix)]
#[test]
fn a_dot_dot_below_a_folder_still_to_be_made_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let libs = dir.path().join("libs");
    std::fs::create_dir_all(libs.join("Y/symbols")).expect("a kind folder");
    std::fs::write(libs.join("Y/Y.snxlib"), b"library").expect("a library");
    let p = dir.path().join("p");
    std::fs::create_dir(&p).expect("a folder");
    std::os::unix::fs::symlink(libs.join("Y/symbols"), p.join("ln2")).expect("a link");
    let named = p.join("ln2").join("..").join("missing").join("..");

    let refused = (FolderTarget::outside_projects(&named))
        .write(vec![made("b.gbr")])
        .expect_err("refused");

    assert_eq!(refused.landed, 0);
    assert!(
        refused.why.contains("could not be checked"),
        "{}",
        refused.why
    );
    assert!(!libs.join("Y/missing").exists(), "nothing made");
    assert!(!libs.join("Y/b.gbr").exists(), "nothing written");
}
