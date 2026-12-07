use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use super::{Lost, Reply};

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
