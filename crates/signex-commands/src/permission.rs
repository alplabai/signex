//! The agent channel's permission modes (#2274, decided by Caner on
//! 2026-11-27): what an agent may do without asking the person. The person
//! picks the mode, never the agent; the app enforces it where an agent's
//! request runs, and `signex-cli --mode` picks it for a run. A request is
//! classed by its command's capability (`crate::capability`). See
//! `docs/AGENT_SOCKET.md`, "Permission modes".

use std::fmt;

/// How much an agent may do without the person's yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum AgentPermissionMode {
    /// Read only: an agent reads and proposes; every edit and write is
    /// refused.
    Plan,
    /// Every edit and every write asks the person first. The default.
    #[default]
    Manual,
    /// Edits run; a write to disk asks the person first.
    AutoEdit,
    /// Edits and writes run (a write still stays inside the run's folders).
    FullAuto,
}

/// What a request does, as a mode decides on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermissionClass {
    /// A query or a selection: changes no document.
    Read,
    /// An edit of a document in memory, one undo step.
    Edit,
    /// A save, an export, a library write or a file removal.
    DiskWrite,
}

/// A mode's answer for one class of request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionVerdict {
    /// Runs without asking.
    Allow,
    /// Waits for the person's answer.
    Ask,
    /// Refused, with nothing changed.
    Refuse,
}

impl AgentPermissionMode {
    /// Every mode, from the most careful to the most trusting.
    pub const ALL: [Self; 4] = [Self::Plan, Self::Manual, Self::AutoEdit, Self::FullAuto];

    /// The mode's name in `prefs.json`, on the wire and in `--mode`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Manual => "manual",
            Self::AutoEdit => "auto-edit",
            Self::FullAuto => "full-auto",
        }
    }

    /// The mode named `name`, if it is one.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.name() == name.trim())
    }

    /// The stricter of two modes: an app's mode and a run's together give
    /// the one that allows less.
    #[must_use]
    pub fn stricter(self, other: Self) -> Self {
        self.min(other)
    }
}

impl fmt::Display for AgentPermissionMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What `mode` says to a request of `class`. Reads are always allowed.
pub const fn verdict(mode: AgentPermissionMode, class: PermissionClass) -> PermissionVerdict {
    use AgentPermissionMode as M;
    use PermissionClass as C;
    use PermissionVerdict as V;
    match (mode, class) {
        (_, C::Read) | (M::AutoEdit, C::Edit) | (M::FullAuto, _) => V::Allow,
        (M::Plan, _) => V::Refuse,
        (M::Manual, _) | (M::AutoEdit, C::DiskWrite) => V::Ask,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AgentPermissionMode as M;
    use PermissionClass as C;
    use PermissionVerdict as V;

    /// The table of #2274: Plan refuses edits and writes, Manual asks both,
    /// Auto-edit allows edits and asks writes, Full auto allows; a read is
    /// always allowed.
    #[test]
    fn each_mode_answers_each_class_as_the_table_says() {
        let table = [
            (M::Plan, [V::Allow, V::Refuse, V::Refuse]),
            (M::Manual, [V::Allow, V::Ask, V::Ask]),
            (M::AutoEdit, [V::Allow, V::Allow, V::Ask]),
            (M::FullAuto, [V::Allow, V::Allow, V::Allow]),
        ];
        for (mode, answers) in table {
            for (class, want) in [C::Read, C::Edit, C::DiskWrite].into_iter().zip(answers) {
                assert_eq!(verdict(mode, class), want, "{mode} / {class:?}");
            }
        }
    }

    /// Caner, 2026-11-27: the agent asks before each edit unless the person
    /// picks another mode.
    #[test]
    fn the_default_mode_is_manual() {
        assert_eq!(AgentPermissionMode::default(), M::Manual);
    }

    #[test]
    fn a_mode_round_trips_its_name_and_an_unknown_name_is_none() {
        for mode in AgentPermissionMode::ALL {
            assert_eq!(AgentPermissionMode::from_name(mode.name()), Some(mode));
        }
        assert_eq!(AgentPermissionMode::from_name("yolo"), None);
    }

    #[test]
    fn the_stricter_mode_allows_less() {
        assert_eq!(M::FullAuto.stricter(M::Manual), M::Manual);
        assert_eq!(M::Plan.stricter(M::FullAuto), M::Plan);
        assert_eq!(M::AutoEdit.stricter(M::AutoEdit), M::AutoEdit);
        for a in AgentPermissionMode::ALL {
            for b in AgentPermissionMode::ALL {
                let both = a.stricter(b);
                for class in [C::Read, C::Edit, C::DiskWrite] {
                    let allowed = |m| verdict(m, class) == V::Allow;
                    assert!(!allowed(both) || (allowed(a) && allowed(b)), "{a} {b}");
                }
            }
        }
    }
}
