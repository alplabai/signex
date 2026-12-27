use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use super::{Lost, Reply, answer_inline};

type Posts = Arc<Mutex<Vec<Result<u32, Lost>>>>;

fn recorded() -> (Reply<u32>, Posts) {
    let posts = Posts::default();
    let sink = Arc::clone(&posts);
    let reply = Reply::new(move |answer| sink.lock().expect("posts lock").push(answer));
    (reply, posts)
}

fn posted(posts: &Posts) -> Vec<Result<u32, Lost>> {
    posts.lock().expect("posts lock").clone()
}

#[test]
fn a_reply_dropped_unsent_posts_lost_once() {
    let (reply, posts) = recorded();
    drop(reply);
    assert_eq!(posted(&posts), [Err(Lost)]);
}

#[test]
fn a_closure_that_never_ran_posts_lost_once() {
    let (reply, posts) = recorded();
    let work = move || reply.send(1);
    drop(work);
    assert_eq!(posted(&posts), [Err(Lost)]);
}

#[test]
fn a_panic_posts_lost_once() {
    let (reply, posts) = recorded();
    let unwound = catch_unwind(AssertUnwindSafe(move || {
        let _in_flight = reply;
        panic!("the adapter panicked");
    }));
    assert!(unwound.is_err());
    assert_eq!(posted(&posts), [Err(Lost)]);
}

#[test]
fn a_sent_reply_posts_its_value_once_and_never_lost() {
    let (reply, posts) = recorded();
    reply.send(7);
    assert_eq!(posted(&posts), [Ok(7)]);
}

#[test]
fn a_reply_sent_on_another_thread_posts_its_value_once() {
    let (reply, posts) = recorded();
    std::thread::spawn(move || reply.send(5))
        .join()
        .expect("sender thread");
    assert_eq!(posted(&posts), [Ok(5)]);
}

#[test]
fn a_reply_dropped_on_another_thread_posts_lost_once() {
    let (reply, posts) = recorded();
    std::thread::spawn(move || drop(reply))
        .join()
        .expect("dropping thread");
    assert_eq!(posted(&posts), [Err(Lost)]);
}

#[test]
fn a_mapped_reply_posts_the_mapped_value_once() {
    let (reply, posts) = recorded();
    let mapped: Reply<&str> = reply.map(|text: &str| text.len() as u32);
    mapped.send("four");
    assert_eq!(posted(&posts), [Ok(4)]);
}

#[test]
fn a_mapped_reply_dropped_unsent_posts_lost_once() {
    let (reply, posts) = recorded();
    let mapped: Reply<u8> = reply.map(u32::from);
    drop(mapped);
    assert_eq!(posted(&posts), [Err(Lost)]);
}

type Calls = Arc<Mutex<u32>>;

/// A reply whose post counts its call, then panics.
fn panicking_post() -> (Reply<u32>, Calls) {
    let calls = Calls::default();
    let count = Arc::clone(&calls);
    let reply = Reply::new(move |_answer: Result<u32, Lost>| {
        *count.lock().expect("calls lock") += 1;
        panic!("the post panicked");
    });
    (reply, calls)
}

fn calls(calls: &Calls) -> u32 {
    *calls.lock().expect("calls lock")
}

/// A post that panics breaks its contract. Outside an unwind the panic
/// reaches whoever sent or dropped the reply, and the post ran once.
#[test]
fn a_panicking_post_propagates_from_send_and_drop_and_runs_once() {
    let (reply, sent_calls) = panicking_post();
    assert!(catch_unwind(AssertUnwindSafe(move || reply.send(1))).is_err());
    assert_eq!(calls(&sent_calls), 1);

    let (reply, dropped_calls) = panicking_post();
    assert!(catch_unwind(AssertUnwindSafe(move || drop(reply))).is_err());
    assert_eq!(calls(&dropped_calls), 1);
}

/// During an unwind a second panic would abort the process, so the reply
/// swallows the post's panic and the first panic keeps unwinding.
#[test]
fn a_panicking_post_during_an_unwind_does_not_abort() {
    let (reply, unwind_calls) = panicking_post();
    let unwound = catch_unwind(AssertUnwindSafe(move || {
        let _in_flight = reply;
        panic!("the adapter panicked");
    }));
    let payload = unwound.expect_err("the adapter's panic propagates");
    assert_eq!(
        payload.downcast_ref::<&str>(),
        Some(&"the adapter panicked")
    );
    assert_eq!(calls(&unwind_calls), 1);
}

/// The answer given before the call returns, `Lost` for a dropped or a kept
/// reply; a value that comes after that is dropped, not left held.
#[test]
fn an_inline_answer_is_the_ports_or_lost_and_a_late_one_is_dropped() {
    assert_eq!(answer_inline(|reply| reply.send(7)), Ok(7));
    assert_eq!(answer_inline::<u32>(drop), Err(Lost));

    let mut kept = None;
    let early = answer_inline::<Arc<()>>(|reply| kept = Some(reply));
    assert_eq!(early, Err(Lost));
    let late = Arc::new(());
    kept.expect("the reply was kept").send(Arc::clone(&late));
    assert_eq!(Arc::strong_count(&late), 1, "the late answer is still held");
}

#[test]
fn debug_shows_whether_the_reply_is_pending_without_the_closure() {
    let (reply, _posts) = recorded();
    assert_eq!(format!("{reply:?}"), "Reply { pending: true, .. }");
    reply.send(0);
}
