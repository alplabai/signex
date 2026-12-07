use std::sync::{Arc, Mutex};

use signex_io::{Lost, Reply};

use super::{Effect, EffectResult, InstalledPorts, perform};

/// The test-only optional port behind `Effect::Probe`.
pub(super) trait ProbePort {
    fn probe(&self, input: u32, reply: Reply<u32>);
}

/// Answers with its input doubled.
struct Doubling;

impl ProbePort for Doubling {
    fn probe(&self, input: u32, reply: Reply<u32>) {
        reply.send(input * 2);
    }
}

/// Drops the reply unsent, as an adapter that lost its work would.
struct Dropping;

impl ProbePort for Dropping {
    fn probe(&self, _input: u32, reply: Reply<u32>) {
        drop(reply);
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Seen {
    Unsupported,
    Probe(u32),
    Lost,
}

fn run(ports: &InstalledPorts, effect: Effect) -> Vec<Seen> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let reply = Reply::new(move |completion: Result<EffectResult, Lost>| {
        let seen = match completion {
            Ok(EffectResult::Unsupported(_)) => Seen::Unsupported,
            Ok(EffectResult::Probe(value)) => Seen::Probe(value),
            Err(Lost) => Seen::Lost,
        };
        sink.lock().expect("seen lock").push(seen);
    });
    perform(ports, effect, reply);
    seen.lock().expect("seen lock").clone()
}

#[test]
fn an_absent_optional_port_completes_unsupported_once() {
    let ports = InstalledPorts::default();
    assert_eq!(run(&ports, Effect::Probe(3)), [Seen::Unsupported]);
}

#[test]
fn an_installed_port_completes_with_its_answer_once() {
    let ports = InstalledPorts {
        probe: Some(Box::new(Doubling)),
    };
    assert_eq!(run(&ports, Effect::Probe(3)), [Seen::Probe(6)]);
}

#[test]
fn a_port_that_drops_its_reply_completes_lost_once() {
    let ports = InstalledPorts {
        probe: Some(Box::new(Dropping)),
    };
    assert_eq!(run(&ports, Effect::Probe(3)), [Seen::Lost]);
}
