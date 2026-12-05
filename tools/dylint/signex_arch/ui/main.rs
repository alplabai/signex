// The call shapes a name-based census cannot tell apart. ui/catalogue.txt
// names `resolve`, `new` and `run`; the config lists the `std::fs::` paths.
// Every call of a listed name or path is a fact, whatever fn it resolves to:
// which callee is IO is the census's decision, made on the callee and impl
// paths and places in the fact.

pub mod confine {
    pub fn resolve(p: &str) -> String {
        std::fs::canonicalize(p)
            .map(|_| String::new())
            .unwrap_or_default()
    }
}
pub mod other {
    pub fn resolve(p: &str) -> String {
        p.to_owned()
    }
    pub fn unlisted(p: &str) -> String {
        p.to_owned()
    }
}

pub struct IoThing;
impl IoThing {
    pub fn new() -> Self {
        IoThing
    }
}
pub struct PureThing;
impl PureThing {
    pub fn new() -> Self {
        PureThing
    }
}

pub trait Runner {
    fn run(&self) -> u8;
}
impl Runner for IoThing {
    fn run(&self) -> u8 {
        0
    }
}
impl Runner for PureThing {
    fn run(&self) -> u8 {
        1
    }
}

fn generic<R: Runner>(r: &R) -> u8 {
    r.run()
}
fn dynamic(r: &dyn Runner) -> u8 {
    r.run()
}

macro_rules! twice {
    ($e:expr) => {
        ($e, $e)
    };
}

pub fn uses() -> u8 {
    use confine::resolve;
    let _ = resolve("a");
    let _ = confine::resolve("b");
    let _ = other::resolve("c");
    let _ = other::unlisted("d");
    let _: Vec<String> = vec!["e"].into_iter().map(confine::resolve).collect();
    let io = IoThing::new();
    let pure = PureThing::new();
    let _ = io.run();
    let _ = pure.run();
    let _ = <IoThing as Runner>::run(&io);
    let _ = twice!(confine::resolve("f"));
    let _ = format!("{}", confine::resolve("g"));
    generic(&io) + dynamic(&io)
}

fn main() {
    uses();
    let _ = via_w(&W(0u8));
}

// A concrete receiver whose type carries a parameter: resolved to the impl,
// not a port call.
pub struct W<T>(T);
impl<T> Runner for W<T> {
    fn run(&self) -> u8 {
        0
    }
}
fn via_w<T>(w: &W<T>) -> u8 {
    w.run()
}
