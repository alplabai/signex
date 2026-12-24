//! #4045: the requester a message carries, and how the host stamps it.

use super::{PermissionClass, Requester, effective, stamped};
use crate::app::Message;
use crate::extension::{ExtensionId, ExtensionMsg};

const READ: Requester = Requester::CommandClient {
    admitted: PermissionClass::Read,
};
const EDIT: Requester = Requester::CommandClient {
    admitted: PermissionClass::Edit,
};

#[test]
fn the_person_may_do_anything_and_a_client_only_what_it_was_let_in_for() {
    use PermissionClass as C;
    for class in [C::Read, C::Edit, C::DiskWrite] {
        assert!(Requester::Person.allows(class));
    }
    assert!(EDIT.allows(C::Read) && EDIT.allows(C::Edit));
    assert!(!EDIT.allows(C::DiskWrite));
    assert!(READ.allows(C::Read) && !READ.allows(C::Edit));
}

#[test]
fn the_stricter_requester_is_the_client_that_allows_less() {
    assert_eq!(Requester::Person.stricter(EDIT), EDIT);
    assert_eq!(EDIT.stricter(Requester::Person), EDIT);
    assert_eq!(EDIT.stricter(READ), READ);
    assert_eq!(
        Requester::Person.stricter(Requester::Person),
        Requester::Person
    );
}

#[test]
fn a_message_inside_a_clients_run_is_that_clients_unless_it_carries_one() {
    assert_eq!(effective(Requester::Person, false), Requester::Person);
    assert_eq!(effective(Requester::Person, true), READ);
    assert_eq!(effective(EDIT, true), EDIT);
    assert_eq!(effective(EDIT, false), EDIT);
}

#[test]
fn stamping_never_loosens_an_extension_message_and_leaves_others_alone() {
    let id = ExtensionId::new("stamped").expect("a valid name");
    let claim = ExtensionMsg::new(id.clone(), 1_u32);
    let Message::Extension(out) = stamped(Message::Extension(claim), EDIT) else {
        panic!("an extension message stays one");
    };
    assert_eq!(out.requester(), EDIT, "the person's claim takes the client");
    let Message::Extension(out) = stamped(Message::Extension(out), Requester::Person) else {
        panic!("an extension message stays one");
    };
    assert_eq!(
        out.requester(),
        EDIT,
        "stamping as the person keeps the client"
    );
    let read = ExtensionMsg::new(id, 2_u32).with_requester(READ);
    let Message::Extension(out) = stamped(Message::Extension(read), EDIT) else {
        panic!("an extension message stays one");
    };
    assert_eq!(out.requester(), READ, "never looser than it was");
    assert!(matches!(
        stamped(Message::noop(), EDIT),
        Message::Ui(crate::app::UiMsg::Noop)
    ));
}

/// Review of #4045: a dock message carries an extension message to the same
/// writes, also one scoped to a window, so it is stamped too.
#[test]
fn an_extension_message_wrapped_in_a_dock_message_is_stamped_too() {
    use crate::dock::DockMessage;
    let id = ExtensionId::new("stamped").expect("a valid name");
    let docked = Message::Dock(DockMessage::Extension(ExtensionMsg::new(id.clone(), 1_u32)));
    let Message::Dock(DockMessage::Extension(out)) = stamped(docked, READ) else {
        panic!("a docked extension message stays one");
    };
    assert_eq!(out.requester(), READ);
    let window = iced::window::Id::unique();
    let inner = DockMessage::Extension(ExtensionMsg::new(id, 2_u32));
    let scoped = DockMessage::ScopedToWindow(window, Box::new(inner));
    let Message::Dock(DockMessage::ScopedToWindow(at, inner)) =
        stamped(Message::Dock(scoped), READ)
    else {
        panic!("a scoped dock message stays one");
    };
    assert_eq!(at, window);
    let DockMessage::Extension(out) = *inner else {
        panic!("the scoped message is still the extension's");
    };
    assert_eq!(out.requester(), READ);
}

/// Review of #4045: a row menu pick runs the message it carries, from the
/// ERC dialog and from the dock panel, so an extension message in it is
/// stamped too.
#[test]
fn an_extension_message_in_a_row_menu_pick_is_stamped_too() {
    use crate::app::ErcMsg;
    use crate::app::schematic_layout::{LayoutRulesMsg, PanelLayoutMsg};
    use crate::dock::DockMessage;
    use crate::panels::PanelMsg;
    let id = ExtensionId::new("stamped").expect("a valid name");
    let pick = |payload: u32| {
        let inner = Message::Extension(ExtensionMsg::new(id.clone(), payload));
        LayoutRulesMsg::RowMenuPicked(Box::new(inner))
    };
    let picked_requester = |layout: LayoutRulesMsg| {
        let LayoutRulesMsg::RowMenuPicked(inner) = layout else {
            panic!("a pick stays a pick");
        };
        let Message::Extension(out) = *inner else {
            panic!("the picked message is still the extension's");
        };
        out.requester()
    };
    let Message::Erc(ErcMsg::Layout(layout)) = stamped(Message::Erc(ErcMsg::Layout(pick(1))), READ)
    else {
        panic!("an ERC layout message stays one");
    };
    assert_eq!(picked_requester(layout), READ);
    let panel = DockMessage::Panel(PanelMsg::Layout(PanelLayoutMsg::RuleOpened(pick(2))));
    let Message::Dock(DockMessage::Panel(PanelMsg::Layout(PanelLayoutMsg::RuleOpened(layout)))) =
        stamped(Message::Dock(panel), READ)
    else {
        panic!("a panel layout message stays one");
    };
    assert_eq!(picked_requester(layout), READ);
}

/// The messages that carry another boxed message, and so may hide an
/// extension message from [`stamped`]. A new carrier fails this test until
/// `stamped` reaches into it and the list names it.
#[test]
fn every_message_that_carries_a_boxed_message_is_known() {
    const SPELLINGS: [&str; 5] = [
        "Box<Message>",
        "Box<crate::app::Message>",
        "Box<super::Message>",
        "Box<DockMessage>",
        "Box<crate::dock::DockMessage>",
    ];
    // (file under src/, the line's text): the dock's window scope, the row
    // menu pick and the end of a file's write are stamped; the two
    // `Consume` claims are not messages.
    let known = [
        (
            "app/handlers/document_files/file_store_save.rs",
            "pub(crate) then: Box<Message>,",
        ),
        (
            "dock/types.rs",
            "ScopedToWindow(iced::window::Id, Box<DockMessage>),",
        ),
        (
            "app/schematic_layout/state.rs",
            "RowMenuPicked(Box<crate::app::Message>),",
        ),
        ("app/dispatch/input.rs", "Consume(Box<Message>),"),
        ("app/new_project/preview.rs", "Consume(Box<Message>),"),
    ];
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    collect_carriers(&src, &src, &SPELLINGS, &mut found);
    found.sort();
    let mut known: Vec<(String, String)> = (known.iter())
        .map(|(file, line)| (file.to_string(), line.to_string()))
        .collect();
    known.sort();
    assert_eq!(found, known);
}

/// The production lines under `dir` that name one of `spellings`, as
/// (path relative to `src`, trimmed line); test files are skipped.
fn collect_carriers(
    src: &std::path::Path,
    dir: &std::path::Path,
    spellings: &[&str],
    found: &mut Vec<(String, String)>,
) {
    for entry in std::fs::read_dir(dir).expect("a source folder") {
        let path = entry.expect("an entry").path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.contains("test") {
            continue;
        }
        if path.is_dir() {
            collect_carriers(src, &path, spellings, found);
            continue;
        }
        if !name.ends_with(".rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a source file");
        let production = text.split("#[cfg(test)]").next().unwrap_or("");
        let relative = path.strip_prefix(src).expect("under src");
        let relative = relative.to_string_lossy().replace('\\', "/");
        for line in production.lines().map(str::trim) {
            if spellings.iter().any(|spelling| line.contains(spelling)) {
                found.push((relative.clone(), line.to_string()));
            }
        }
    }
}
