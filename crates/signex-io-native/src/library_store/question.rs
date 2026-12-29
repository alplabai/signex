//! The questions of a `LibraryRequest::Read` or `ReadOnce`, asked of an open
//! library.

use signex_library::ports::{LibraryAnswer, LibraryQuestion, LibraryReply};
use signex_library::{LibraryAdapter, LibraryError};

pub(super) fn answers(
    library: &dyn LibraryAdapter,
    questions: &[LibraryQuestion],
) -> LibraryAnswer {
    LibraryAnswer::Read(questions.iter().map(|asked| ask(library, asked)).collect())
}

fn ask(
    library: &dyn LibraryAdapter,
    question: &LibraryQuestion,
) -> Result<LibraryReply, LibraryError> {
    Ok(match question {
        LibraryQuestion::Tables => LibraryReply::Tables(library.list_tables()?),
        LibraryQuestion::Table(table) => LibraryReply::Table(library.read_table(table)?),
        LibraryQuestion::Row(at) => {
            LibraryReply::Row(Box::new(library.read_row(&at.table, at.row)?))
        }
        LibraryQuestion::Rows => LibraryReply::Rows(library.iter_rows()?),
        LibraryQuestion::Pricing(table) => LibraryReply::Pricing(library.table_pricing(table)?),
        LibraryQuestion::AlternateSupply(table) => {
            LibraryReply::AlternateSupply(library.table_alternate_supply(table)?)
        }
        LibraryQuestion::Symbol(uuid) => LibraryReply::Symbol(Box::new(library.get_symbol(*uuid)?)),
        LibraryQuestion::Footprint(uuid) => {
            LibraryReply::Footprint(Box::new(library.get_footprint(*uuid)?))
        }
        LibraryQuestion::Sim(uuid) => LibraryReply::Sim(Box::new(library.get_sim(*uuid)?)),
        // The listing first: it is what finds the files it cannot read.
        LibraryQuestion::Symbols => LibraryReply::Symbols {
            found: library.list_symbols()?,
            partial: library.symbol_listing_is_partial(),
        },
        LibraryQuestion::Footprints => LibraryReply::Footprints(library.list_footprints()?),
        LibraryQuestion::Sims => LibraryReply::Sims(library.list_sims()?),
        LibraryQuestion::Classes => LibraryReply::Classes(library.library_classes()),
        LibraryQuestion::Uncommitted => LibraryReply::Uncommitted(library.uncommitted_changes()),
    })
}
