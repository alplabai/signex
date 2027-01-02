//! Where a draft is during a Save As, and after one that failed. `/w` is a
//! project with the edited symbol `s` and the edited footprint `f` open.

use std::path::{Path, PathBuf};

use signex_library::{Footprint, FootprintFile, Symbol, SymbolFile};

use super::CopyRolledBack;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::DocumentState;
use crate::app::{FootprintDocument, SymbolDocument, TabInfo, TabKind};
use crate::persist::SaveAsOrigin;

const SYMBOL: &str = "/w/s.snxsym";
const COPY: &str = "/w/t.snxsym";
const FOOTPRINT: &str = "/w/f.snxfpt";

fn p(path: &str) -> &Path {
    Path::new(path)
}

fn open_symbol(docs: &mut DocumentState, path: &str, title: &str) {
    let file = SymbolFile::from_symbol(Symbol::empty("s"));
    let editor = SymbolDocument::new(path.into(), file);
    docs.symbol_editors.insert(path.into(), editor);
    docs.tabs.push(TabInfo {
        title: title.into(),
        path: path.into(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.into()),
    });
    docs.mark_document_dirty(p(path));
    assert!(docs.is_document_dirty(p(path)));
}

fn scene() -> DocumentState {
    let mut docs = app_workspace("/w", &[]).document_state;
    open_symbol(&mut docs, SYMBOL, "My symbol");
    let file = FootprintFile::from_footprint(Footprint::empty("f"));
    let editor = FootprintDocument::new(FOOTPRINT.into(), file);
    docs.footprint_editors.insert(FOOTPRINT.into(), editor);
    docs.tabs.push(TabInfo {
        title: "f".into(),
        path: FOOTPRINT.into(),
        project_id: None,
        kind: TabKind::FootprintEditor(FOOTPRINT.into()),
    });
    docs.mark_document_dirty(p(FOOTPRINT));
    assert!(docs.is_document_dirty(p(FOOTPRINT)));
    docs
}

/// The title and the path of the only tab at `path`.
fn tab_at(docs: &DocumentState, path: &str) -> Option<String> {
    let mut at = docs.tabs.iter().filter(|tab| tab.path == p(path));
    let tab = at.next()?;
    assert!(at.next().is_none(), "one tab on {path}");
    let kind_path = match &tab.kind {
        TabKind::SymbolEditor(path) | TabKind::FootprintEditor(path) => path,
        kind => panic!("{kind:?}"),
    };
    assert_eq!(kind_path, &tab.path);
    Some(tab.title.clone())
}

fn origin(title: Option<&str>) -> SaveAsOrigin {
    SaveAsOrigin {
        from: SYMBOL.into(),
        title: title.map(str::to_owned),
    }
}

#[test]
fn a_draft_moves_with_its_tab_and_its_mark() {
    let mut docs = scene();
    let had = docs.retarget_primitive(p(SYMBOL), p(COPY), None);
    assert_eq!(had.expect("moves").as_deref(), Some("My symbol"));
    assert!(docs.symbol_editors.contains_key(p(COPY)));
    assert!(!docs.symbol_editors.contains_key(p(SYMBOL)));
    assert_eq!(tab_at(&docs, COPY).as_deref(), Some("t"));
    assert_eq!(tab_at(&docs, SYMBOL), None);
    assert!(docs.is_document_dirty(p(COPY)) && !docs.is_document_dirty(p(SYMBOL)));

    let copy = "/w/g.snxfpt";
    let had = docs.retarget_primitive(p(FOOTPRINT), p(copy), None);
    assert_eq!(had.expect("moves").as_deref(), Some("f"));
    assert!(docs.footprint_editors.contains_key(p(copy)));
    assert_eq!(tab_at(&docs, copy).as_deref(), Some("g"));
    assert!(docs.is_document_dirty(p(copy)));
}

#[test]
fn a_draft_never_moves_onto_an_open_one_or_from_a_closed_one() {
    let mut docs = scene();
    open_symbol(&mut docs, COPY, "t");
    for (from, to, why) in [
        (SYMBOL, COPY, "already open in another tab"),
        ("/w/closed.snxsym", "/w/u.snxsym", "was the tab closed?"),
    ] {
        let refused = docs.retarget_primitive(p(from), p(to), None);
        let said = refused.expect_err("refused").to_string();
        assert!(said.contains(why), "{said}");
        assert_eq!(tab_at(&docs, SYMBOL).as_deref(), Some("My symbol"));
        assert_eq!(tab_at(&docs, COPY).as_deref(), Some("t"));
        assert!(docs.is_document_dirty(p(SYMBOL)));
    }
}

/// The write failed: the draft is where it was, under the title it had, and
/// still unsaved.
#[test]
fn a_failed_copy_puts_the_draft_back() {
    let mut docs = scene();
    let title = (docs.retarget_primitive(p(SYMBOL), p(COPY), None)).expect("moves");
    let origin = origin(title.as_deref());

    let back = docs.roll_back_primitive_copy(p(COPY), origin, true, "disk full");
    assert_eq!(back.draft, Some(PathBuf::from(SYMBOL)));
    assert!(back.is_back);
    assert!(back.reason.contains("document left at"), "{}", back.reason);
    assert!(back.reason.ends_with("disk full"), "{}", back.reason);
    assert!(docs.symbol_editors.contains_key(p(SYMBOL)));
    assert!(!docs.symbol_editors.contains_key(p(COPY)));
    assert_eq!(tab_at(&docs, SYMBOL).as_deref(), Some("My symbol"));
    assert!(docs.is_document_dirty(p(SYMBOL)) && !docs.is_document_dirty(p(COPY)));
}

#[test]
fn a_draft_stays_at_the_copy_when_its_old_file_was_opened_again() {
    let mut docs = scene();
    (docs.retarget_primitive(p(SYMBOL), p(COPY), None)).expect("moves");
    open_symbol(&mut docs, SYMBOL, "Reopened");

    let stays = docs.roll_back_primitive_copy(p(COPY), origin(None), true, "disk full");
    assert_eq!(stays.draft, Some(PathBuf::from(COPY)));
    assert!(!stays.is_back);
    assert!(stays.reason.contains("stays unsaved"), "{}", stays.reason);
    assert!(docs.is_document_dirty(p(COPY)) && docs.is_document_dirty(p(SYMBOL)));
    assert_eq!(tab_at(&docs, SYMBOL).as_deref(), Some("Reopened"));
}

/// Another draft is at the copy's path now: it is not moved.
#[test]
fn a_draft_closed_meanwhile_is_not_put_back() {
    let mut docs = scene();
    open_symbol(&mut docs, COPY, "Another");
    let gone = docs.roll_back_primitive_copy(p(COPY), origin(None), false, "disk full");
    let CopyRolledBack {
        draft,
        reason,
        is_back,
    } = gone;
    assert_eq!((draft, is_back), (None, false));
    assert!(reason.contains("closed meanwhile"), "{reason}");
    assert_eq!(tab_at(&docs, COPY).as_deref(), Some("Another"));
}
