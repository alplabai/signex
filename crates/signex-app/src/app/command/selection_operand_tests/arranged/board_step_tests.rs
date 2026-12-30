//! The arrangement commands on a board (#2326): undo and redo give the exact
//! board back, and a board that takes no edit refuses each of them.

use super::*;

const FLIP: (&str, &[u128]) = ("flip_selection", &[1]);

/// [`ON_A_BOARD`] and the flip, which a sheet has not.
fn on_a_board() -> impl Iterator<Item = (&'static str, &'static [u128])> {
    (ON_A_BOARD.iter().copied()).chain([FLIP])
}

fn open(dir: &Path, board: signex_types::pcb::PcbBoard) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("a.snxpcb");
    app.open_pcb_tab(path.clone(), "a".into(), board);
    (app, path)
}

/// `undo` or `redo` of the board at `path`, by name.
fn step(app: &mut Signex, name: &str, path: &Path) {
    let command = AppCommandId::new(name).expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[document.as_str()]).expect("operands parse");
    assert_eq!(app.run_operands(&command, &args).0, CommandOutcome::Ran);
}

#[test]
fn undo_then_redo_gives_the_same_board() {
    for (command, ids) in on_a_board() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = open(dir.path(), free_board());
        let before = live(&app, &path);
        answered(by_operands(&mut app, command, &path, ids));
        let edited = live(&app, &path);
        assert_ne!(edited, before, "{command}");
        assert_eq!(undo_len(&app, &path), 1, "{command}: one step");

        step(&mut app, "undo", &path);
        assert_eq!(live(&app, &path), before, "{command}: undone");
        assert_eq!(undo_len(&app, &path), 0, "{command}");

        step(&mut app, "redo", &path);
        assert_eq!(live(&app, &path), edited, "{command}: redone");
        assert_eq!(undo_len(&app, &path), 1, "{command}");
    }
}

#[test]
fn a_read_only_board_refuses_each_command() {
    for (command, ids) in on_a_board() {
        let dir = tempfile::tempdir().unwrap();
        let mut newer = free_board();
        newer.unknown.newer_minor_source = Some("snxpcb/9.9".into());
        let (mut app, path) = open(dir.path(), newer);
        let before = live(&app, &path);

        let why = refusal(by_operands(&mut app, command, &path, ids));

        assert!(why.contains("read-only"), "{command}: {why}");
        assert_eq!(live(&app, &path), before, "{command}");
        assert_eq!(undo_len(&app, &path), 0, "{command}");
    }
}

#[test]
fn a_held_board_refuses_each_command() {
    for (command, ids) in on_a_board() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = open(dir.path(), free_board());
        let (host, book) = holder_host();
        app.install_extensions(host);
        hold(&book, &path);
        let before = live(&app, &path);

        let why = refusal(by_operands(&mut app, command, &path, ids));

        assert!(why.contains(HELD_REASON), "{command}: {why}");
        assert_eq!(live(&app, &path), before, "{command}");
        assert_eq!(undo_len(&app, &path), 0, "{command}");
    }
}
