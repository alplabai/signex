//! Where a subject's effects may reach (ADR-0006 N12, ADR-0008 D5, D7): one
//! rule per core instance, configurator input. There is no "unconfined"
//! value: the whole store is a root the configurator binds, and a reach is
//! picked by the subject the transport stamped, never by request content.
//!
//! `R` is the shell's root (a folder on the desktop and the CLI); the rule
//! only carries roots and never resolves one.
//!
//! When `Extension` joins `Who`, [`ConfineRule::reach`] stops compiling until
//! its reach is decided. ADR-0008 sets the frame for that decision:
//! "Delegation narrows" (the narrowest reach along the chain), and
//! "Extension work without an acting user writes no document and no person's
//! store; it may write its own `ext.<name>` kinds".

use super::subject::{Subject, Who};

/// One subject's reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfineReach<'a, R> {
    /// The whole store the configurator bound.
    WholeStore,
    /// The project root of the call, plus these roots (a headless run's own
    /// folder and its `--allow-path` folders); these alone when the call has
    /// no project.
    ProjectRoots(&'a [R]),
    /// Only the places of the `Service` rows (D7): the policy snapshot,
    /// recovery and set-aside copies, and reads for the external-change
    /// poll. Never a person's or an agent's reach. None of the current
    /// confine sites (design reads for checks: ERC, DRC, notebooks, ...) is
    /// one of those places, so they refuse everything; the sites that serve
    /// Service rows name their places when they move onto the confine.
    ServiceRows,
}

/// The person's arm; an agent always gets the project roots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PersonArm {
    WholeStore,
    ProjectRoots,
}

/// The confine rule a core instance holds. Built by the configurator; the
/// only change after construction, [`ConfineRule::narrow_to`], narrows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfineRule<R> {
    person: PersonArm,
    /// The roots an agent or headless run reaches besides the project root:
    /// a headless run's own folder and its `--allow-path` folders.
    roots: Vec<R>,
}

impl<R: PartialEq> ConfineRule<R> {
    /// The desktop: a person reaches the whole store, an agent the project
    /// root alone. Only the desktop configurator builds it (the ast-grep rule
    /// `confine-rule-desktop-only`).
    pub fn desktop() -> Self {
        Self {
            person: PersonArm::WholeStore,
            roots: Vec::new(),
        }
    }

    /// A headless run: every subject but the service reaches the project
    /// root plus `run_roots` (the run's own folder and `--allow-path`).
    pub fn project_only(run_roots: impl IntoIterator<Item = R>) -> Self {
        let mut roots: Vec<R> = Vec::new();
        for root in run_roots {
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
        Self {
            person: PersonArm::ProjectRoots,
            roots,
        }
    }

    /// The roots besides the project root, as the configurator bound them.
    pub fn roots(&self) -> &[R] {
        &self.roots
    }

    /// Narrow this rule to `other`: each arm keeps the narrower of the two,
    /// and only the roots both rules allow stay. It never widens.
    pub fn narrow_to(&mut self, other: &Self) {
        if other.person == PersonArm::ProjectRoots {
            self.person = PersonArm::ProjectRoots;
        }
        self.roots.retain(|root| other.roots.contains(root));
    }

    /// The reach of `subject`. Exhaustive over who a subject can be, with no
    /// wildcard, so a new kind of subject has no reach until one is decided.
    pub fn reach(&self, subject: &Subject) -> ConfineReach<'_, R> {
        match subject.who {
            Who::Person(_) => match self.person {
                PersonArm::WholeStore => ConfineReach::WholeStore,
                PersonArm::ProjectRoots => ConfineReach::ProjectRoots(&self.roots),
            },
            Who::Agent(_) => ConfineReach::ProjectRoots(&self.roots),
            Who::Service(_) => ConfineReach::ServiceRows,
        }
    }

    /// Whether no person or agent reaches past the project roots: what a
    /// headless run must hold before it runs a command.
    pub fn confines_every_subject_to_project(&self) -> bool {
        self.person == PersonArm::ProjectRoots
    }
}
