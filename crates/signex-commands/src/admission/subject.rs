//! Who a request comes from (ADR-0008 D3), stamped by the driving adapter
//! from its transport, never from request content.

use std::sync::Arc;

use signex_io::{ActorId, OriginClass};

/// A request's subject: its origin class and its acting user. The
/// delegation chain and the connection id join with the first rule that
/// reads them (#3720).
///
/// Built only through its constructors:
///
/// ```compile_fail
/// use signex_commands::admission::Subject;
/// let _ = Subject { who: todo!() };
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub(super) who: Who,
}

/// Who a subject is; matched without a wildcard (`ConfineRule::reach`), so a
/// new case has no reach until one is decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Who {
    Person(ActorId),
    Agent(ActorId),
    Service(ServiceHandle),
}

impl Subject {
    /// Only a person transport stamps this: on the desktop, the window's
    /// own input.
    pub fn person(actor: ActorId) -> Self {
        Self {
            who: Who::Person(actor),
        }
    }

    /// An agent acting for `actor`, its delegating user.
    pub fn agent(actor: ActorId) -> Self {
        Self {
            who: Who::Agent(actor),
        }
    }

    pub fn service(handle: &ServiceHandle) -> Self {
        Self {
            who: Who::Service(handle.clone()),
        }
    }

    pub fn origin(&self) -> OriginClass {
        match self.who {
            Who::Person(_) => OriginClass::Person,
            Who::Agent(_) => OriginClass::Agent,
            Who::Service(_) => OriginClass::Service,
        }
    }

    /// `None` for `Service`, which acts for no member.
    pub fn actor(&self) -> Option<&ActorId> {
        match &self.who {
            Who::Person(actor) | Who::Agent(actor) => Some(actor),
            Who::Service(_) => None,
        }
    }
}

/// What a `Service` call presents. It has no public constructor: only a
/// [`ServiceCheck`] issues one, and a check accepts only its own.
///
/// ```compile_fail
/// use signex_commands::admission::ServiceHandle;
/// let _ = ServiceHandle { instance: std::sync::Arc::new(()) };
/// ```
#[derive(Debug, Clone)]
pub struct ServiceHandle {
    instance: Arc<()>,
}

impl PartialEq for ServiceHandle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.instance, &other.instance)
    }
}

impl Eq for ServiceHandle {}

/// The core's side of its service handle: the configurator gives the
/// handle only to the policy and timer adapters (D3).
#[derive(Debug, Default)]
pub struct ServiceCheck {
    instance: Arc<()>,
}

impl ServiceCheck {
    pub fn handle(&self) -> ServiceHandle {
        ServiceHandle {
            instance: Arc::clone(&self.instance),
        }
    }

    /// Whether `subject` is `Service` through a handle this check issued.
    pub fn accepts(&self, subject: &Subject) -> bool {
        matches!(&subject.who, Who::Service(handle) if Arc::ptr_eq(&handle.instance, &self.instance))
    }
}
