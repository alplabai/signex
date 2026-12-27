//! The port for holding a project (ADR-0006, port table: `ProjectLease`;
//! ADR-0008 D11). Any number of windows may have one project open, or one
//! headless run may hold it, never both. The port also names who has a
//! project, lists what a window has open, and keeps the files a client
//! attaches by: the channel's token and endpoint (`docs/AGENT_SOCKET.md`).
//!
//! Taken outside the core, by a shell or its configurator, so no `perform`
//! call and no scope: ADR-0006, "The effect contract (N10)", the
//! `ProjectLease` amendment. Completion-style, like every driven port; such a
//! caller takes the answer with [`answer_inline`](crate::answer_inline).

use std::fmt;

use crate::{Reply, StoreKey};

/// The number a hold carries, which only grows for a project where holds can
/// expire (ADR-0008 D11). An adapter whose hold cannot expire while its
/// process lives, as a lock of the operating system, gives a constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LeaseFence(pub u64);

/// A project held, for as long as the value lives: dropping it releases the
/// project.
pub trait ProjectHold: Send + Sync + fmt::Debug {
    fn fence(&self) -> LeaseFence;
}

/// Who has a project.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProjectHolder {
    /// Nobody, and nothing says otherwise.
    Free,
    /// Nobody: whatever listed the project is gone. The listing can be
    /// removed with [`ProjectLease::remove_stale`].
    Stale,
    /// A running app has it open and can be attached to.
    App(RunningApp),
    /// A live headless run holds it.
    HeadlessRun { pid: u32 },
    /// Someone has it and there is nothing to attach to: an app that does not
    /// listen, or a holder that has not listed the project yet (no `pid`).
    /// Not to be edited behind.
    NotListening { pid: Option<u32> },
}

/// A running app that listens for clients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningApp {
    pub pid: u32,
    /// The boot of the app, which names its endpoint and its token.
    pub boot_id: String,
    /// The version of the wire it says it speaks, if it says one.
    pub protocol: Option<String>,
}

/// What a window's claim came to.
#[derive(Debug)]
#[non_exhaustive]
pub enum ProjectClaim {
    /// Claimed until the hold is dropped.
    Held(Box<dyn ProjectHold>),
    /// The project's name does not resolve to a project now.
    Unresolved,
    /// A headless run holds it: its process, `None` while it has not listed
    /// the project, and where its listing is, for a person.
    HeldByRun { pid: Option<u32>, listing: String },
    /// The claim could not be made for another reason.
    Failed(String),
}

/// The projects a window has open, as other processes are to see them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenProjects {
    /// The number of this listing: one older than the last one written is
    /// dropped, since listings can reach the adapter out of order.
    pub seq: u64,
    pub boot_id: String,
    /// Where the app listens; `None` while it does not.
    pub endpoint: Option<String>,
    pub protocol: String,
    pub projects: Vec<StoreKey>,
}

/// The session token of a running app. It never prints.
#[derive(Clone, PartialEq, Eq)]
pub struct ChannelToken(String);

impl ChannelToken {
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ChannelToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChannelToken(..)")
    }
}

/// What a client connects to a running app with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelAccess {
    pub endpoint: String,
    pub token: ChannelToken,
}

/// Holding a project for writing, and finding who does. A reason given as
/// text is for a person.
pub trait ProjectLease: Send + Sync {
    /// Who has `project`.
    fn look_up(&self, project: StoreKey, reply: Reply<Result<ProjectHolder, String>>);

    /// Remove what is left of a holder of `project` that is gone. Does
    /// nothing when the project is not found [`ProjectHolder::Stale`] now.
    fn remove_stale(&self, project: StoreKey, reply: Reply<Result<(), String>>);

    /// Hold `project` for a headless run: refused while anyone has it.
    fn hold(&self, project: StoreKey, reply: Reply<Result<Box<dyn ProjectHold>, String>>);

    /// Claim `project` for a window: refused while a headless run holds it.
    /// Never waits for a holder.
    fn claim(&self, project: StoreKey, reply: Reply<ProjectClaim>);

    /// List `open` as what this process has open, in place of its earlier
    /// listing.
    fn list(&self, open: OpenProjects, reply: Reply<Result<(), String>>);

    /// Make ready for the app of `boot_id` to listen: its `token` is kept
    /// where only this user's clients read it, and the answer is the endpoint
    /// to listen at. A failure leaves nothing behind.
    fn open_channel(
        &self,
        boot_id: String,
        token: ChannelToken,
        reply: Reply<Result<String, String>>,
    );

    /// Make the endpoint of `boot_id`, which the app has just bound, this
    /// user's alone. Called before the app accepts a connection.
    fn protect_channel(&self, boot_id: String, reply: Reply<Result<(), String>>);

    /// The endpoint and the token of `app`, each checked to be this user's.
    fn channel_access(&self, app: RunningApp, reply: Reply<Result<ChannelAccess, String>>);

    /// Remove the token and the endpoint of `boot_id`, and with
    /// `and_listing` everything this process lists. Safe to repeat; the
    /// answer is what could not be removed.
    fn close_channel(&self, boot_id: String, and_listing: bool, reply: Reply<Vec<String>>);
}
