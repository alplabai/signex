//! Who a command comes from (#2253): the person at the window, or an agent on
//! the socket or in a headless run. The app holds it for the length of one
//! command and never threads it through a handler; see `docs/AGENT_EDITS.md`,
//! "Origin".

/// The source of the command being run now.
///
/// No `Default` (ADR-0006, "Call context and origin"): every caller names the
/// origin it stamps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Origin {
    /// A click, a key, a menu or the palette.
    Person,
    /// An agent: a request on the socket, or a headless run.
    Agent {
        /// The process that asked; `None` when the system did not say.
        pid: Option<u32>,
        /// The name the client's process gave on its first request
        /// (`"client"`, #3301), if any. A label for the journals and the
        /// person, never trusted: the class of the request comes from its
        /// transport, never from this (#3685).
        client: Option<String>,
    },
}

impl Origin {
    pub(crate) fn agent(pid: Option<u32>) -> Self {
        Self::Agent { pid, client: None }
    }

    pub(crate) fn is_agent(&self) -> bool {
        matches!(self, Self::Agent { .. })
    }

    /// "command client, pid 12" (and the client's name when known); `None`
    /// for the person.
    pub(crate) fn describe(&self) -> Option<String> {
        let Self::Agent { pid, client } = self else {
            return None;
        };
        let pid = pid.map_or_else(|| "pid unknown".to_string(), |pid| format!("pid {pid}"));
        Some(match client {
            Some(client) => format!("command client, {pid}, client {client}"),
            None => format!("command client, {pid}"),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::marker::PhantomData;

    use super::Origin;

    // `Probe::<T>::IS_DEFAULT` picks the inherent const when `T: Default`
    // holds and falls back to the trait's `false` otherwise.
    struct Probe<T>(PhantomData<T>);
    trait NotDefault {
        const IS_DEFAULT: bool = false;
    }
    impl<T> NotDefault for Probe<T> {}
    impl<T: Default> Probe<T> {
        const IS_DEFAULT: bool = true;
    }

    #[test]
    fn origin_has_no_default() {
        // u8 is the control: the probe must see a `Default` impl that exists.
        let is_default = [Probe::<u8>::IS_DEFAULT, Probe::<Origin>::IS_DEFAULT];
        assert_eq!(is_default, [true, false]);
    }
}
