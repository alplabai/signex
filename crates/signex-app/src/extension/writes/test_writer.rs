//! A sample extension that writes documents, for the tests of #4043 and
//! #4045. It sends the asks in its [`Book`] when told to ([`Fire`], or
//! [`FireLater`] from a deferred task), passes a command's message to
//! itself ([`Hop`]) before it sends them, holds the documents its book
//! names with its lease hook, and records every reply it gets.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use iced::Task;
use signex_commands::capability::Capability;

use super::{BoardCommandsApplied, DocumentContentReplaced, DocumentOpened, DocumentSaved};
use crate::app::{Message, Signex};
use crate::extension::{
    CommandFlags, CommandMetadata, EditRequest, Extension, ExtensionHost, ExtensionId,
    ExtensionMsg, ExtensionPoints, LeaseRefused, Requester,
};
use crate::task_driver::TaskDriver;

/// The command a client let in for reads runs: its message reaches the
/// writes through two of the extension's own messages.
pub(crate) const FORWARD_READ: &str = "ext.writer.forward_read";
/// The same, for a client let in for edits.
pub(crate) const FORWARD_EDIT: &str = "ext.writer.forward_edit";

static FORWARD_READ_ROW: CommandMetadata = CommandMetadata {
    id: FORWARD_READ,
    category: "writer",
    flags: CommandFlags::RUNS_HEADLESS,
    capability: Some(Capability::Read),
    ..CommandMetadata::DEFAULT
};

static FORWARD_EDIT_ROW: CommandMetadata = CommandMetadata {
    id: FORWARD_EDIT,
    category: "writer",
    flags: CommandFlags::RUNS_HEADLESS,
    capability: Some(Capability::Edit),
    ..CommandMetadata::DEFAULT
};

/// The catalog message the lease hook refuses with ("Loading history…").
pub(crate) const HELD_REASON: signex_i18n::MessageId = signex_i18n::ids::PANELS_HISTORY_LOADING;

/// Send the asks in the book now.
#[derive(Debug)]
pub(crate) struct Fire;

/// Send the asks in the book from a deferred task.
#[derive(Debug)]
pub(crate) struct FireLater;

/// Pass the message on to itself `n - 1` more times, then send the asks.
#[derive(Debug)]
pub(crate) struct Hop(pub u32);

/// What the writer sends, holds and hears.
#[derive(Debug, Default)]
pub(crate) struct Book {
    /// The asks the next [`Fire`], [`FireLater`] or last [`Hop`] sends.
    pub asks: Vec<Message>,
    /// The documents the lease hook refuses.
    pub held: Vec<PathBuf>,
    pub applied: Vec<BoardCommandsApplied>,
    pub opened: Vec<DocumentOpened>,
    pub replaced: Vec<DocumentContentReplaced>,
    pub saved: Vec<DocumentSaved>,
    /// The requester each reply carried, in order.
    pub requesters: Vec<Requester>,
}

struct Writer {
    name: &'static str,
    book: Arc<Mutex<Book>>,
}

impl Extension for Writer {
    fn name(&self) -> &str {
        self.name
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        // The command ids start from the writer's name.
        if self.name != WRITER {
            return;
        }
        for row in [&FORWARD_READ_ROW, &FORWARD_EDIT_ROW] {
            points
                .commands
                .add(row, |_args| Ok(Hop(2)))
                .expect("the forwarding command");
        }
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        let mut book = self.book.lock().expect("the book");
        if message.payload::<Fire>().is_some() {
            return Task::batch(book.asks.drain(..).map(Task::done));
        }
        if message.payload::<FireLater>().is_some() {
            let asks: Vec<Message> = std::mem::take(&mut book.asks);
            return Task::perform(async {}, move |()| asks)
                .then(|asks| Task::batch(asks.into_iter().map(Task::done)));
        }
        if let Some(Hop(n)) = message.payload::<Hop>() {
            if *n > 1 {
                let next = ExtensionMsg::new(message.extension().clone(), Hop(n - 1));
                return Task::done(Message::Extension(next));
            }
            return Task::batch(book.asks.drain(..).map(Task::done));
        }
        record(&mut book, &message);
        Task::none()
    }

    fn document_lease(&self, request: &EditRequest<'_>) -> Result<(), LeaseRefused> {
        let book = self.book.lock().expect("the book");
        if book.held.iter().any(|held| held == request.document) {
            let reason = signex_i18n_ids::Translatable::new(HELD_REASON);
            return Err(LeaseRefused::new(reason));
        }
        Ok(())
    }
}

/// Note a reply in the book.
fn record(book: &mut Book, message: &ExtensionMsg) {
    let before = book.requesters.len();
    if let Some(reply) = message.payload::<BoardCommandsApplied>() {
        book.applied.push(reply.clone());
    }
    if let Some(reply) = message.payload::<DocumentOpened>() {
        book.opened.push(reply.clone());
    }
    if let Some(reply) = message.payload::<DocumentContentReplaced>() {
        book.replaced.push(reply.clone());
    }
    if let Some(reply) = message.payload::<DocumentSaved>() {
        book.saved.push(reply.clone());
    }
    let replies = book.applied.len() + book.opened.len() + book.replaced.len() + book.saved.len();
    if replies > before {
        book.requesters.push(message.requester());
    }
}

const WRITER: &str = "writer";
const OTHER: &str = "other";

/// The writer's id.
pub(crate) fn writer_id() -> ExtensionId {
    ExtensionId::new(WRITER).expect("a valid name")
}

/// The id of the second writer [`two_writers_app`] installs.
pub(crate) fn other_id() -> ExtensionId {
    ExtensionId::new(OTHER).expect("a valid name")
}

/// A writer named `name` and its book.
fn writer_named(name: &'static str) -> (Box<dyn Extension>, Arc<Mutex<Book>>) {
    let book = Arc::new(Mutex::new(Book::default()));
    let book_of = Arc::clone(&book);
    let writer: Box<dyn Extension> = Box::new(Writer { name, book });
    (writer, book_of)
}

/// A booted app with the writer installed, and its book.
pub(crate) fn writer_app() -> (Signex, Arc<Mutex<Book>>) {
    let (app, _boot) = Signex::new();
    writer_in(app)
}

/// `app` with the writer installed, and its book.
pub(crate) fn writer_in(app: Signex) -> (Signex, Arc<Mutex<Book>>) {
    let (writer, book) = writer_named(WRITER);
    let host = ExtensionHost::install(vec![writer]).expect("the writer installs");
    (app.with_extensions(host), book)
}

/// A booted app with the writer and a second writer ([`other_id`])
/// installed, and their books.
pub(crate) fn two_writers_app() -> (Signex, Arc<Mutex<Book>>, Arc<Mutex<Book>>) {
    let (writer, book) = writer_named(WRITER);
    let (other, other_book) = writer_named(OTHER);
    let host = ExtensionHost::install(vec![writer, other]).expect("both writers install");
    let (app, _boot) = Signex::new();
    (app.with_extensions(host), book, other_book)
}

/// Put `ask` in the book for the next send.
pub(crate) fn queue(book: &Arc<Mutex<Book>>, ask: Message) {
    book.lock().expect("the book").asks.push(ask);
}

/// Hold `path` with the lease hook from now on.
pub(crate) fn hold(book: &Arc<Mutex<Book>>, path: &Path) {
    book.lock().expect("the book").held.push(path.to_path_buf());
}

/// Tell the writer to send its asks, as `requester`'s request, with `how`
/// ([`Fire`] or [`FireLater`]), and run everything that follows.
pub(crate) fn send_as<T>(app: &mut Signex, requester: Requester, how: T)
where
    T: std::any::Any + std::fmt::Debug + Send + Sync,
{
    send_to(app, writer_id(), requester, how);
}

/// [`send_as`] to the installed writer `id`.
pub(crate) fn send_to<T>(app: &mut Signex, id: ExtensionId, requester: Requester, how: T)
where
    T: std::any::Any + std::fmt::Debug + Send + Sync,
{
    let message = ExtensionMsg::new(id, how).with_requester(requester);
    TaskDriver::new()
        .send(app, Message::Extension(message))
        .expect("the writes settle");
}

/// [`send_as`] for the person, now.
pub(crate) fn fire(app: &mut Signex) {
    send_as(app, Requester::Person, Fire);
}
