//! The library slice's ports (ADR-0006, port table, S-L), each "Required:
//! no": a host without one answers its effects with `Unsupported`.

use signex_io::{EffectScope, Reply, Unsupported};
use signex_library::ports::{
    ConverterRun, CredentialChange, CredentialVault, DistributorRequest, DistributorService,
    ForeignConverter, LibraryRequest, LibraryStore,
};

use super::{EffectResult, PortSet};

/// The library slice's ports a host installed.
#[derive(Default)]
pub(super) struct ToolPorts {
    libraries: Option<Box<dyn LibraryStore>>,
    distributors: Option<Box<dyn DistributorService>>,
    credentials: Option<Box<dyn CredentialVault>>,
    converter: Option<Box<dyn ForeignConverter>>,
}

impl PortSet {
    /// The optional `LibraryStore`.
    #[must_use]
    pub fn with_library_store(mut self, store: Box<dyn LibraryStore>) -> Self {
        self.tools.libraries = Some(store);
        self
    }

    /// The optional `DistributorService`.
    #[must_use]
    pub fn with_distributors(mut self, distributors: Box<dyn DistributorService>) -> Self {
        self.tools.distributors = Some(distributors);
        self
    }

    /// The optional `CredentialVault`.
    #[must_use]
    pub fn with_credential_vault(mut self, vault: Box<dyn CredentialVault>) -> Self {
        self.tools.credentials = Some(vault);
        self
    }

    /// The optional `ForeignConverter`.
    #[must_use]
    pub fn with_foreign_converter(mut self, converter: Box<dyn ForeignConverter>) -> Self {
        self.tools.converter = Some(converter);
        self
    }
}

impl ToolPorts {
    pub(super) fn use_library(
        &self,
        scope: &EffectScope,
        request: LibraryRequest,
        reply: Reply<EffectResult>,
    ) {
        match &self.libraries {
            Some(store) => store.run(scope, request, reply.map(EffectResult::LibraryAnswered)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        }
    }

    pub(super) fn ask_distributor(
        &self,
        scope: &EffectScope,
        request: DistributorRequest,
        reply: Reply<EffectResult>,
    ) {
        match &self.distributors {
            Some(distributors) => {
                distributors.run(scope, request, reply.map(EffectResult::DistributorAnswered));
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        }
    }

    pub(super) fn change_credential(
        &self,
        scope: &EffectScope,
        change: CredentialChange,
        reply: Reply<EffectResult>,
    ) {
        match &self.credentials {
            Some(vault) => vault.change(scope, change, reply.map(EffectResult::CredentialChanged)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        }
    }

    pub(super) fn run_converter(
        &self,
        scope: &EffectScope,
        run: ConverterRun,
        reply: Reply<EffectResult>,
    ) {
        match &self.converter {
            Some(converter) => {
                converter.convert(scope, run, reply.map(EffectResult::ConverterEnded));
            }
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        }
    }
}

#[cfg(test)]
mod tests;
