//! What an extension's query must be to install: its input declared, a
//! headless read off the network, and an id of its own. One refusal refuses
//! the whole set.

use serde_json::{Value, json};
use signex_commands::capability::Capability;

use super::{
    CommandFlags, CommandMetadata, Extension, ExtensionHost, ExtensionPoints, InstallError,
    Operand, OperandKind, QueryInput, RegisterError, Translatable,
};
use crate::app::command::CommandArgs;

/// A query's row that takes nothing and breaks no rule.
const TAKES_NOTHING: CommandMetadata = CommandMetadata {
    id: "ext.sample.count",
    category: "query",
    flags: CommandFlags::RUNS_HEADLESS,
    ..CommandMetadata::DEFAULT
};
static COUNT: CommandMetadata = TAKES_NOTHING;
static ASK: CommandMetadata = CommandMetadata {
    id: "ext.sample.ask",
    operands: &[Operand {
        name: "name",
        kind: OperandKind::Text,
        required: true,
    }],
    ..TAKES_NOTHING
};

/// What a command of [`Offers`] sends.
#[derive(Debug)]
struct Ran;

/// An extension that offers these rows and leaves each refusal to install.
struct Offers {
    name: &'static str,
    commands: Vec<&'static CommandMetadata>,
    queries: Vec<(&'static CommandMetadata, QueryInput)>,
}

impl Extension for Offers {
    fn name(&self) -> &str {
        self.name
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        for &row in &self.commands {
            drop(points.commands.add(row, |_| Ok(Ran)));
        }
        for &(row, input) in &self.queries {
            drop(points.commands.add_query(row, input, answers));
        }
    }
}

fn answers(_: &CommandArgs) -> Result<Value, Translatable> {
    Ok(json!({}))
}

fn installed(set: Vec<Offers>) -> Result<ExtensionHost, InstallError> {
    let boxed = set
        .into_iter()
        .map(|one| Box::new(one) as Box<dyn Extension>);
    ExtensionHost::install(boxed.collect())
}

fn refused(extension: &str, error: RegisterError) -> InstallError {
    InstallError::Refused {
        extension: extension.into(),
        error,
    }
}

/// Why install refuses `sample` with the one query `row`, if it does.
fn refusal(row: &'static CommandMetadata, input: QueryInput) -> Option<InstallError> {
    installed(vec![Offers {
        name: "sample",
        commands: Vec::new(),
        queries: vec![(row, input)],
    }])
    .err()
}

/// "Undeclared" and "takes none" are two things, and each has its own reason.
#[test]
fn a_query_that_does_not_declare_its_input_is_refused_at_install() {
    let undeclared = refusal(&COUNT, QueryInput::RowOperands).expect("refused");
    let named = RegisterError::QueryInputUndeclared(COUNT.id.into());
    assert_eq!(undeclared, refused("sample", named));
    assert!(undeclared.to_string().contains(COUNT.id), "{undeclared}");

    let not_empty = RegisterError::QueryInputNotEmpty(ASK.id.into());
    assert_eq!(
        refusal(&ASK, QueryInput::Empty),
        Some(refused("sample", not_empty))
    );

    assert_eq!(refusal(&COUNT, QueryInput::Empty), None);
    assert_eq!(refusal(&ASK, QueryInput::RowOperands), None);
}

/// The handler of a query gets no document, required or not, so a row that
/// asks for one is refused.
#[test]
fn a_query_with_a_document_operand_is_refused_at_install() {
    static READS_A_DOCUMENT: CommandMetadata = CommandMetadata {
        id: "ext.sample.read",
        operands: &[Operand {
            name: "document",
            kind: OperandKind::Document,
            required: false,
        }],
        ..TAKES_NOTHING
    };
    let error = refusal(&READS_A_DOCUMENT, QueryInput::RowOperands).expect("refused");
    let named = RegisterError::QueryTakesDocument(READS_A_DOCUMENT.id.into());
    assert_eq!(error, refused("sample", named));
    assert!(
        error.to_string().contains("cannot read a document"),
        "{error}"
    );
}

/// Item ids are of the open project too, which the handler does not get.
#[test]
fn a_query_with_an_item_ids_operand_is_refused_at_install() {
    static READS_ITEMS: CommandMetadata = CommandMetadata {
        id: "ext.sample.read_items",
        operands: &[Operand {
            name: "ids",
            kind: OperandKind::Targets,
            required: false,
        }],
        ..TAKES_NOTHING
    };
    let error = refusal(&READS_ITEMS, QueryInput::RowOperands).expect("refused");
    let named = RegisterError::QueryTakesTargets(READS_ITEMS.id.into());
    assert_eq!(error, refused("sample", named));
    assert!(
        error.to_string().contains("cannot look items up"),
        "{error}"
    );
}

#[test]
fn a_query_that_is_not_a_headless_read_is_refused_at_install() {
    static IN_A_WINDOW: CommandMetadata = CommandMetadata {
        flags: CommandFlags::GUI_ONLY,
        ..TAKES_NOTHING
    };
    static FETCHES: CommandMetadata = CommandMetadata {
        needs_network: true,
        ..TAKES_NOTHING
    };
    static WRITES: CommandMetadata = CommandMetadata {
        flags: CommandFlags::MUTATES,
        ..TAKES_NOTHING
    };
    static EXPORTS: CommandMetadata = CommandMetadata {
        capability: Some(Capability::Export),
        ..TAKES_NOTHING
    };
    let id = || String::from(TAKES_NOTHING.id);
    for (row, error) in [
        (&IN_A_WINDOW, RegisterError::QueryNotHeadless(id())),
        (&FETCHES, RegisterError::QueryNeedsNetwork(id())),
        (&WRITES, RegisterError::QueryNotARead(id())),
        (&EXPORTS, RegisterError::QueryNotARead(id())),
    ] {
        assert_eq!(
            refusal(row, QueryInput::Empty),
            Some(refused("sample", error))
        );
    }
}

/// A command and a query share one set of ids, and neither replaces a
/// built-in one or takes another extension's.
#[test]
fn a_query_s_id_meets_the_rules_of_a_command_s() {
    static BUILT_IN: CommandMetadata = CommandMetadata {
        id: "list_documents",
        ..TAKES_NOTHING
    };
    static ANOTHERS: CommandMetadata = CommandMetadata {
        id: "ext.other.count",
        ..TAKES_NOTHING
    };
    let shadows = RegisterError::ShadowsBuiltIn(BUILT_IN.id.into());
    assert_eq!(
        refusal(&BUILT_IN, QueryInput::Empty),
        Some(refused("sample", shadows))
    );
    let not_owned = RegisterError::NotOwned(ANOTHERS.id.into());
    assert_eq!(
        refusal(&ANOTHERS, QueryInput::Empty),
        Some(refused("sample", not_owned))
    );
    let command_and_query = installed(vec![Offers {
        name: "sample",
        commands: vec![&COUNT],
        queries: vec![(&COUNT, QueryInput::Empty)],
    }]);
    let twice = RegisterError::Duplicate(COUNT.id.into());
    assert_eq!(command_and_query.err(), Some(refused("sample", twice)));
}

/// One refusal refuses every extension of the set: install hands out no host,
/// so there is nothing to give to an app.
#[test]
fn a_refused_query_installs_nothing_of_the_set() {
    static UNDECLARED: CommandMetadata = CommandMetadata {
        id: "ext.other.count",
        ..TAKES_NOTHING
    };
    let sample = Offers {
        name: "sample",
        commands: Vec::new(),
        queries: vec![(&COUNT, QueryInput::Empty)],
    };
    let other = Offers {
        name: "other",
        commands: Vec::new(),
        queries: vec![(&UNDECLARED, QueryInput::RowOperands)],
    };
    let error = RegisterError::QueryInputUndeclared(UNDECLARED.id.into());
    assert_eq!(
        installed(vec![sample, other]).err(),
        Some(refused("other", error))
    );
}
