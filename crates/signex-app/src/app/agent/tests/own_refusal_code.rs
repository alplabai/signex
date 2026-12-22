//! #4132: a reply's `code` is the name its own request's run gave the
//! refusal. A request answered while another waits never lends its code to
//! the other's reply, and a request that waits again never takes another
//! request's waiting reply. The waiting request is a stub joining a route's
//! group (`joined_deferral.rs`).

use iced::futures::channel::oneshot::Receiver;
use serde_json::{Value, json};

use super::call_settled;
use super::joined_deferral::{routed, waiting_join};
use crate::app::command::CommandOutcome;

/// The reply sent on `answer`.
fn reply_of(answer: &mut Receiver<String>) -> Value {
    let line = answer
        .try_recv()
        .expect("the app did not drop the reply")
        .expect("the app answered");
    serde_json::from_str(&line).expect("a reply is JSON")
}

/// Request A waits on its reads. Request B is refused with a code and
/// answered. A's reads land and A is refused plainly: its reply carries no
/// code. Fails on the code before: the reply read the one shared slot,
/// which still held B's `join_unknown_group`.
#[test]
fn a_waiting_reply_does_not_carry_the_code_of_a_request_answered_meanwhile() {
    let (_dir, mut app, path, group, _) = routed();
    let (waiting, mut answer) = waiting_join(&mut app, &path, group);

    let document = path.display().to_string();
    let unknown = json!({
        "document": document, "start": "-5,-5", "end": "15,5", "join_group": 999_999
    });
    let other = call_settled(&mut app, "set_board_outline", unknown);
    assert_eq!(other["status"], "refused", "{other}");
    assert_eq!(other["code"], "join_unknown_group", "its own code: {other}");

    let _task = app.finish_waiting_command(waiting, &path, |_| {
        CommandOutcome::disabled("the stub refuses")
    });

    let reply = reply_of(&mut answer);
    assert_eq!(reply["status"], "refused", "{reply}");
    assert!(reply.get("code").is_none(), "no code of B's: {reply}");
}

/// A waiting request whose own run refuses with a name answers with it.
#[test]
fn a_waiting_reply_carries_the_code_its_own_run_gave() {
    let (_dir, mut app, path, group, _) = routed();
    let (waiting, mut answer) = waiting_join(&mut app, &path, group);

    let _task = app.finish_waiting_command(waiting, &path, |app| {
        app.document_state.note_refusal_code("stub_named");
        CommandOutcome::disabled("the stub refuses by name")
    });

    let reply = reply_of(&mut answer);
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(reply["code"], "stub_named", "{reply}");
    assert_eq!(
        app.document_state.refusal_code(),
        None,
        "the code went with the reply"
    );
}

/// A headless request answered at once takes its code only after it settled
/// its task. A waited run that lands in that settle answers with its own
/// code and leaves the held one in place. Fails before: `run_waiting`
/// cleared the slot, so the held `held_named` was lost.
#[test]
fn a_waited_run_leaves_the_code_a_settling_request_holds() {
    let (_dir, mut app, path, group, _) = routed();
    let (waiting, mut answer) = waiting_join(&mut app, &path, group);
    app.document_state.note_refusal_code("held_named");

    let _task = app.finish_waiting_command(waiting, &path, |app| {
        app.document_state.note_refusal_code("stub_named");
        CommandOutcome::disabled("the stub refuses by name")
    });

    let reply = reply_of(&mut answer);
    assert_eq!(reply["code"], "stub_named", "its own code: {reply}");
    assert_eq!(
        app.document_state.refusal_code(),
        Some("held_named"),
        "the settling request keeps its code"
    );
}

/// Guard for `move_waiting`: requests A and B wait; A's run waits again and
/// moves to its new ticket, and B keeps its own waiting reply, answered on
/// B's connection. It cannot go otherwise: every ticket comes from the one
/// counter (`agent_edits.tickets`), so the ticket a run waits on next is
/// new, and no request waits on it yet.
#[test]
fn a_request_that_waits_again_never_takes_another_requests_reply() {
    let (_dir, mut app, path, group, _) = routed();
    let (first, mut first_answer) = waiting_join(&mut app, &path, group);
    let (second, mut second_answer) = waiting_join(&mut app, &path, group);
    let (a, b) = (first.ticket, second.ticket);
    let (command, args) = (first.command.clone(), first.args.clone());

    let _task = app.finish_waiting_command(first, &path, move |app| {
        let again = app.wait_for_command(&command, &args);
        CommandOutcome::Deferred {
            ticket: again.ticket,
        }
    });

    assert_eq!(app.agent.waiting.len(), 2, "both still wait");
    assert!(!app.agent.waiting.contains_key(&a), "A moved");
    assert!(app.agent.waiting.contains_key(&b), "B keeps its ticket");
    let next = *(app.agent.waiting.keys().find(|ticket| **ticket != b)).expect("A's new ticket");
    assert!(next > b, "A's new ticket is a fresh one");
    assert_eq!(first_answer.try_recv(), Ok(None), "A is not answered yet");

    let _task = app.finish_waiting_command(second, &path, |_| {
        CommandOutcome::disabled("B's stub refuses")
    });

    let reply = reply_of(&mut second_answer);
    assert_eq!(reply["status"], "refused", "{reply}");
    assert_eq!(
        first_answer.try_recv(),
        Ok(None),
        "A still waits for its own"
    );
    assert!(
        app.agent.waiting.contains_key(&next),
        "A waits on its ticket"
    );
}
