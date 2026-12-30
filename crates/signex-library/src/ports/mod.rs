//! The library slice's driven ports (ADR-0006, port table, S-L). Each takes a
//! request that is data only and answers through its `Reply`; only `perform`
//! calls them, and their implementations live in the `signex-io-*` crates.
//! Mounted libraries, server sessions and edit locks stay inside the adapter,
//! addressed by the library's `StoreKey` (its `.snxlib` file).

mod conversion;
mod credentials;
mod distributors;
mod library;
mod questions;

#[cfg(any(test, feature = "test-support"))]
pub mod conformance;
#[cfg(any(test, feature = "test-support"))]
pub mod fakes;

pub use conversion::{
    ConversionEnd, ConverterFailure, ConverterLine, ConverterRun, ForeignConverter,
};
pub use credentials::{
    CredentialChange, CredentialName, CredentialOutcome, CredentialVault, Secret,
};
pub use distributors::{
    DistributorAnswer, DistributorOutcome, DistributorRequest, DistributorService, RowsToRefresh,
};
pub use library::{
    HeldRow, LibraryAnswer, LibraryChange, LibraryOutcome, LibraryQuestion, LibraryReply,
    LibraryRequest, LibraryStore, LibraryWritten, LockAnswer, LockAsk, MountAccess, MountedLibrary,
    RowAt,
};
pub use questions::answers;
