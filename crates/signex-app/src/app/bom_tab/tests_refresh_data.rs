//! What the price refresh tests share: a fake distributor (no network), a
//! library on disk with a few rows, and rows to put in an open library.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use signex_io_native::{DistributorHost, NativeDistributors};
use signex_library::adapters::local_git::LibraryInitOptions;
use signex_library::component::{ComponentRow, DatasheetRef, PlmReserved};
use signex_library::distributor::{
    DistributorAdapter, DistributorError, DistributorPart, PriceBreak, PricingSnapshot,
};
use signex_library::identity::{ComponentClass, InternalPn};
use signex_library::library_file::{FORMAT_TOKEN, LibrarySection, SnxlibManifest};
use signex_library::lifecycle::LifecycleState;
use signex_library::manifest::{LibraryMode, UsersConfig, WorkflowConfig};
use signex_library::manufacturer::{DistributorListing, ManufacturerPart};
use signex_library::param::ParamMap;
use signex_library::ports::Secret;
use signex_library::primitive::PrimitiveRef;
use signex_library::{ClientResult, DistributorSource, LibraryError, LocalGitAdapter};
use uuid::Uuid;

use crate::app::Signex;
use crate::configure::native::native_ports;

/// The native distributor service with `client` in place of the real clients:
/// it opens and writes real libraries and asks nobody.
pub(crate) fn install_client(
    app: &mut Signex,
    client: impl Fn(&str) -> ClientResult + Send + Sync + 'static,
) {
    let service = NativeDistributors::new(Box::new(FakeHost(client)));
    app.configure_ports(native_ports().with_distributors(Box::new(service)))
        .expect("the native set has every required port");
}

struct FakeHost<F>(F);

impl<F: Fn(&str) -> ClientResult + Send + Sync> DistributorHost for FakeHost<F> {
    fn open(&self, path: &Path) -> Result<LocalGitAdapter, LibraryError> {
        LocalGitAdapter::open(path)
    }

    fn client(&self, listing: &str, _: &[DistributorSource]) -> ClientResult {
        (self.0)(listing)
    }

    fn test_key(&self, _: DistributorSource, _: &Secret) -> Result<(), String> {
        Err("no key is tested here".into())
    }

    fn sign_in(&self, _: DistributorSource, _: Arc<AtomicBool>) -> Result<Option<String>, String> {
        Err("nobody signs in here".into())
    }
}

/// A distributor that answers from a table: a part named in `down` fails
/// with a network error, any other is priced at `price` with `stock`.
pub(crate) struct FakeDistributor {
    pub price: f64,
    pub stock: u32,
    pub down: Vec<&'static str>,
}

impl FakeDistributor {
    pub fn up(price: f64, stock: u32) -> Self {
        Self {
            price,
            stock,
            down: Vec::new(),
        }
    }

    /// The lookup a refresh makes: this one client for any distributor name.
    pub fn client(self) -> impl Fn(&str) -> ClientResult + Send + Sync + 'static {
        let shared: Arc<dyn DistributorAdapter> = Arc::new(self);
        move |_| Ok(Arc::clone(&shared))
    }
}

impl DistributorAdapter for FakeDistributor {
    fn name(&self) -> &'static str {
        "Mouser"
    }
    fn source(&self) -> DistributorSource {
        DistributorSource::Mouser
    }
    fn lookup_by_url(&self, _: &url::Url) -> Result<Option<DistributorPart>, DistributorError> {
        Ok(None)
    }
    fn lookup_by_mpn(&self, _: &str) -> Result<Vec<DistributorPart>, DistributorError> {
        Ok(Vec::new())
    }
    fn supports_pricing(&self) -> bool {
        true
    }
    fn refresh_pricing(&self, part: &DistributorPart) -> Result<PricingSnapshot, DistributorError> {
        if self.down.iter().any(|mpn| *mpn == part.mpn) {
            return Err(DistributorError::Network("timed out".into()));
        }
        Ok(PricingSnapshot {
            captured_at: chrono::Utc::now(),
            currency: "EUR".into(),
            stock: Some(self.stock),
            part_number: None,
            lifecycle: None,
            by_distributor: BTreeMap::from([(
                "Mouser".to_string(),
                vec![PriceBreak {
                    qty: 1,
                    unit_price: self.price,
                }],
            )]),
        })
    }
}

/// A row of `mpn`, listed at Mouser under `sku`.
pub(crate) fn row(mpn: &str, library: Uuid, sku: &str) -> ComponentRow {
    let now = chrono::Utc::now();
    ComponentRow {
        alternate_symbols: Vec::new(),
        row_id: Uuid::now_v7(),
        internal_pn: InternalPn::new(mpn),
        class: ComponentClass::new("resistor"),
        datasheet: DatasheetRef::default(),
        datasheet_label: String::new(),
        description: String::new(),
        more_datasheets: Vec::new(),
        state: LifecycleState::Draft,
        symbol_ref: PrimitiveRef::new(library, Uuid::now_v7()),
        footprint_ref: None,
        alternate_footprints: Vec::new(),
        sim_ref: None,
        pin_map_overrides: Vec::new(),
        primary_mpn: ManufacturerPart::draft("Acme", mpn),
        alternates: Vec::new(),
        supply: vec![DistributorListing::new("Mouser", sku)],
        parameters: ParamMap::new(),
        plm: PlmReserved::default(),
        version: "0.0.1".into(),
        released: false,
        symbol_version: String::new(),
        footprint_version: String::new(),
        sim_version: String::new(),
        created: now,
        updated: now,
        content_hash: [0u8; 32],
        server_revision: None,
    }
}

/// A library on disk named `Parts` holding `rows` in table `R`; its file and
/// the adapter that wrote it. `dir` must outlive the use of both.
pub(crate) fn library_on_disk(
    dir: &Path,
    id: Uuid,
    rows: Vec<ComponentRow>,
) -> (PathBuf, LocalGitAdapter) {
    signex_library::git_identity::test_identity::install();
    let file = dir.join("Parts").join("Parts.snxlib");
    let adapter = LocalGitAdapter::init(
        &file,
        SnxlibManifest {
            format: FORMAT_TOKEN.into(),
            library_id: id,
            library: LibrarySection {
                name: "Parts".into(),
                description: None,
                ..Default::default()
            },
            mode: LibraryMode::default(),
            workflow: WorkflowConfig::default(),
            users: UsersConfig::default(),
            classes: Vec::new(),
        },
        LibraryInitOptions::default(),
    )
    .expect("a new library");
    for row in rows {
        signex_library::LibraryAdapter::insert_row(&adapter, "R", row, "seed").expect("a row");
    }
    (file, adapter)
}
