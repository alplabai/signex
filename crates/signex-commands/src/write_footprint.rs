//! Which documents a run of a command may write (ADR-0008 D10): the class a
//! catalog row declares, and the whole project for a row that declares none.
//!
//! A row declares the class its command's code was read to have (the census of
//! slice SS-4). That a run has confirmed it is another count
//! (`write_footprint_confirmed.txt` of the app), so declared is not verified.
//! A row stays undeclared when its class is not settled, when it picks its
//! project itself, when it writes a file no class covers, and when it writes
//! no document.

use crate::catalog::CommandMetadata;

/// The documents a run of a command may write.
///
/// A class says how far a run writes, never what its caller may do. The
/// rights a command asks for are its capability
/// ([`crate::capability::capability_of`]), another field with another owner:
/// no right is derived from a class, and no class from a right. So no class
/// means "only reads", and a command may also write a file that is no
/// document, change a setting or act outside the app; no class says whether
/// it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteFootprint {
    /// The document the call names, or the one the shell fills in when the
    /// call names none.
    NamedDocument,
    /// The named document and the board linked to it. No command has to use
    /// it.
    NamedAndLinkedBoard,
    /// Every document of the named document's project.
    WholeProject,
}

impl WriteFootprint {
    /// The name a report and a journal line give it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::NamedDocument => "named",
            Self::NamedAndLinkedBoard => "named+board",
            Self::WholeProject => "project",
        }
    }
}

/// The class `command` is held to: the one its row declares, else the whole
/// project (ADR-0008 D10). An undeclared row, an installed extension's too,
/// is counted as the widest class and not as a verified one:
/// [`CommandMetadata::write_footprint`] stays `None` and says so.
pub fn footprint_of(command: &CommandMetadata) -> WriteFootprint {
    command
        .write_footprint
        .unwrap_or(WriteFootprint::WholeProject)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{Capability, capability_of, reaches_network, user_config_grant};
    use crate::catalog::{CommandFlags, all_metadata};

    const CLASSES: [WriteFootprint; 3] = [
        WriteFootprint::NamedDocument,
        WriteFootprint::NamedAndLinkedBoard,
        WriteFootprint::WholeProject,
    ];

    fn row(write_footprint: Option<WriteFootprint>) -> CommandMetadata {
        CommandMetadata {
            id: "probe_writes",
            category: "edit",
            write_footprint,
            ..CommandMetadata::DEFAULT
        }
    }

    #[test]
    fn a_row_that_declares_nothing_counts_as_the_whole_project() {
        assert_eq!(CommandMetadata::DEFAULT.write_footprint, None);
        assert_eq!(footprint_of(&row(None)), WriteFootprint::WholeProject);
    }

    #[test]
    fn an_extension_row_that_declares_nothing_counts_as_the_whole_project() {
        let said = CommandMetadata {
            id: "ext.example.say_hello",
            ..row(None)
        };
        assert_eq!(footprint_of(&said), WriteFootprint::WholeProject);
    }

    #[test]
    fn a_declared_class_is_the_one_read() {
        for class in CLASSES {
            assert_eq!(footprint_of(&row(Some(class))), class);
        }
    }

    #[test]
    fn each_class_has_its_own_name() {
        let names = CLASSES.map(WriteFootprint::name);
        assert_eq!(names, ["named", "named+board", "project"]);
    }

    /// No class says "writes no document", so a row that changes none may not
    /// borrow another one: it stays undeclared.
    #[test]
    fn only_a_row_that_changes_documents_declares_a_class() {
        let declared: Vec<_> = (all_metadata())
            .filter(|row| row.write_footprint.is_some())
            .collect();
        assert!(!declared.is_empty());
        let changes_none: Vec<_> = (declared.iter())
            .filter(|row| !row.flags.mutates_doc)
            .map(|row| row.id)
            .collect();
        assert_eq!(changes_none, Vec::<&str>::new());
    }

    /// The check holds a run to the document its call names, so a row with a
    /// class can name one.
    #[test]
    fn a_row_that_declares_a_class_can_name_its_document() {
        let unnamed: Vec<_> = (all_metadata())
            .filter(|row| row.write_footprint.is_some())
            .filter(|row| {
                !row.operands
                    .iter()
                    .any(|operand| operand.name == "document")
            })
            .map(|row| row.id)
            .collect();
        assert_eq!(unnamed, Vec::<&str>::new());
    }

    /// The check after a run takes the document in view when a call names
    /// none. A row that picks its project itself may act on another one, so
    /// it may not declare a class until the check finds the same project.
    #[test]
    fn a_row_that_picks_its_own_project_declares_no_class() {
        let declared: Vec<_> = (all_metadata())
            .filter(|row| row.picks_own_project && row.write_footprint.is_some())
            .map(|row| row.id)
            .collect();
        assert_eq!(declared, Vec::<&str>::new());
    }

    /// The class of a row changes none of the rights it asks for, whether
    /// they are named, derived from its flags, or unclassified.
    #[test]
    fn the_class_of_a_row_changes_no_right_it_asks_for() {
        let named = Capability::ALL.map(|capability| CommandMetadata {
            capability: Some(capability),
            ..row(None)
        });
        let derived = [
            CommandFlags::NONE,
            CommandFlags::MUTATES,
            CommandFlags::WRITES_USER_CONFIG,
        ]
        .map(|flags| CommandMetadata { flags, ..row(None) });
        let fetches = CommandMetadata {
            needs_network: true,
            ..row(None)
        };
        let rights = |row: &CommandMetadata| {
            (
                capability_of(row),
                reaches_network(row),
                user_config_grant(row),
            )
        };
        for plain in named.into_iter().chain(derived).chain([fetches]) {
            for class in CLASSES {
                let classed = CommandMetadata {
                    write_footprint: Some(class),
                    ..plain
                };
                assert_eq!(rights(&classed), rights(&plain), "{class:?} on {plain:?}");
            }
        }
    }

    /// Nor does a right give a class: a row that only reads and declares
    /// nothing counts as the whole project like any other.
    #[test]
    fn no_right_gives_a_row_a_class() {
        for capability in Capability::ALL {
            let asks = CommandMetadata {
                capability: Some(capability),
                ..row(None)
            };
            assert_eq!(footprint_of(&asks), WriteFootprint::WholeProject);
        }
    }
}
